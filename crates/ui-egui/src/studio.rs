//! The PAULGA Studio link: what the desktop host's connection and the interface share, the
//! commands that open, close and switch it, and the tools Studio runs ([`tools`]).
//!
//! The host (`apps/vectorcraft`) owns the socket. It reads [`Link::snapshot`] to learn whether a
//! connection is wanted and which document is open, writes back how the connection is doing, and
//! hands each tool Studio asks for to the UI thread as a [`ToolRequest`], which [`serve`] runs.

pub mod exchange;
mod ids_file;
pub mod panel;
pub mod tools;

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::VectorcraftApp;

/// The name Studio knows this program by.
pub const PLATFORM: &str = "paulga-vector";
/// The name Studio shows for this program.
pub const DISPLAY_NAME: &str = "PAULGA Vector";
/// The panel's id (`window.panel`).
pub const PANEL: &str = "studio";

/// How the connection is doing, as the host last reported it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// The person switched the connection off.
    #[default]
    Off,
    /// No running Studio was found; the host keeps looking.
    Searching,
    /// A Studio was found and the sign-in is under way.
    Connecting,
    Connected,
    /// Studio refused the sign-in; the host waits for a new session or for Connect.
    Refused,
}

impl Phase {
    pub fn id(self) -> &'static str {
        match self {
            Phase::Off => "off",
            Phase::Searching => "searching",
            Phase::Connecting => "connecting",
            Phase::Connected => "connected",
            Phase::Refused => "refused",
        }
    }
    /// The state as the panel and the status command word it (English; translated when shown).
    pub fn label(self) -> &'static str {
        match self {
            Phase::Off => "Off",
            Phase::Searching => "Looking for PAULGA Studio",
            Phase::Connecting => "Connecting",
            Phase::Connected => "Connected",
            Phase::Refused => "PAULGA Studio refused the connection",
        }
    }
}

/// The open document as Studio is told about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub name: Option<String>,
    pub path: Option<String>,
    /// `<process>:<serial>`: names this run of the program and the document it shows. A request
    /// that carries another id was meant for a document that is no longer the open one.
    pub runtime_id: String,
    /// The person is in the middle of something ([`busy`]), so a tool that changes the document
    /// would be refused.
    pub busy: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// The person wants a connection (the panel's switch, `studio.connect`).
    pub wanted: bool,
    /// Bumped by Connect, so a host waiting after a refusal tries again at once.
    pub attempt: u64,
    pub phase: Phase,
    /// Why the connection is not up, in English.
    pub note: Option<String>,
    pub port: Option<u16>,
    pub studio_version: Option<String>,
    pub tools_run: u64,
    pub last_tool: Option<String>,
    pub document: Document,
}

/// What tells one open document from another: its id in this run, its title and its file.
type DocumentKey = (u64, String, Option<String>);

/// Shared by the host's connection thread and the interface.
pub struct Link {
    state: Mutex<State>,
    /// `<pid>-<start, ms since 1970>`: one run of this program.
    process: String,
    /// What the open document was last time, and the serial it got.
    identity: Mutex<(Option<DocumentKey>, u32)>,
    /// The state the person was last told about ([`frame`]).
    told: Mutex<Phase>,
}

impl Link {
    pub fn new(wanted: bool) -> Arc<Self> {
        let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let link = Link {
            state: Mutex::new(State { wanted, ..State::default() }),
            process: format!("{}-{started}", std::process::id()),
            identity: Mutex::new((None, 1)),
            told: Mutex::new(Phase::Off),
        };
        link.edit(|s| s.document.runtime_id = format!("{}:1", link.process));
        Arc::new(link)
    }

    pub fn snapshot(&self) -> State {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn edit(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// The host says how the connection is doing.
    pub fn report(&self, phase: Phase, note: Option<String>) {
        self.edit(|s| {
            s.phase = phase;
            s.note = note;
            if phase != Phase::Connected {
                s.port = None;
            }
        });
    }

    /// The host is signed in to the Studio listening on `port`.
    pub fn connected(&self, port: u16, studio_version: Option<String>) {
        self.edit(|s| {
            s.phase = Phase::Connected;
            s.note = None;
            s.port = Some(port);
            s.studio_version = studio_version;
        });
    }

    /// The host ran a tool for Studio.
    pub fn ran(&self, tool: &str) {
        self.edit(|s| {
            s.tools_run = s.tools_run.saturating_add(1);
            s.last_tool = Some(tool.to_string());
        });
    }

    pub fn set_wanted(&self, wanted: bool) {
        self.edit(|s| {
            s.wanted = wanted;
            s.attempt = s.attempt.wrapping_add(1);
            // What the panel shows at once; the host reports what it finds within a moment.
            if !wanted {
                s.phase = Phase::Off;
                s.note = None;
                s.port = None;
            } else if s.phase == Phase::Off || s.phase == Phase::Refused {
                s.phase = Phase::Searching;
                s.note = None;
            }
        });
    }

    /// Record the document the app shows now. A different document gets the next serial.
    fn publish(&self, key: Option<DocumentKey>, busy: bool) {
        let serial = {
            let mut identity = self.identity.lock().unwrap_or_else(PoisonError::into_inner);
            if identity.0 != key {
                identity.0 = key.clone();
                identity.1 = identity.1.wrapping_add(1).max(1);
            }
            identity.1
        };
        let document = Document {
            name: key.as_ref().map(|(_, title, _)| title.clone()),
            path: key.and_then(|(_, _, path)| path),
            runtime_id: format!("{}:{serial}", self.process),
            busy,
        };
        self.edit(|s| {
            if s.document != document {
                s.document = document;
            }
        });
    }
}

/// A request waits for the UI thread.
const QUEUED: u8 = 0;
/// The UI thread took it: it runs to its end.
const BEGUN: u8 = 1;
/// The host stopped waiting before the UI thread took it: it never runs.
const ABANDONED: u8 = 2;

/// A tool Studio asked for, on its way from the host's connection thread to the UI thread.
pub struct ToolRequest {
    /// What [`tools::call`] takes: `{name, parameters?, expectedRuntimeDocumentId?}`.
    pub params: Value,
    state: Arc<AtomicU8>,
    reply: SyncSender<Result<Value, String>>,
}

/// The host's end of a [`ToolRequest`].
pub struct Pending {
    state: Arc<AtomicU8>,
    reply: Receiver<Result<Value, String>>,
}

/// How a wait for a tool ended.
#[derive(Debug, PartialEq)]
pub enum Waited {
    Done(Result<Value, String>),
    /// The UI thread never took the request, and now never will.
    NotRun,
    /// The UI thread took it and has not finished: it may still change the document.
    MayHaveRun,
}

impl ToolRequest {
    pub fn new(params: Value) -> (Self, Pending) {
        let state = Arc::new(AtomicU8::new(QUEUED));
        let (tx, rx) = sync_channel(1);
        (ToolRequest { params, state: state.clone(), reply: tx }, Pending { state, reply: rx })
    }

    /// The UI thread takes the request. False when the host stopped waiting: it must not run.
    pub fn begin(&self) -> bool {
        self.state.compare_exchange(QUEUED, BEGUN, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// Answer the host. It may have stopped waiting; the answer is dropped then.
    pub fn finish(self, result: Result<Value, String>) {
        let _ = self.reply.try_send(result);
    }
}

impl Pending {
    /// Wait up to `time` for the answer. A request the UI thread has not taken by then is
    /// withdrawn, so "not run" is certain.
    pub fn wait(self, time: Duration) -> Waited {
        match self.reply.recv_timeout(time) {
            Ok(result) => Waited::Done(result),
            // The app dropped the request (it is closing).
            Err(RecvTimeoutError::Disconnected) if self.state.load(Ordering::SeqCst) == QUEUED => Waited::NotRun,
            Err(_) if self.state.compare_exchange(QUEUED, ABANDONED, Ordering::SeqCst, Ordering::SeqCst).is_ok() => Waited::NotRun,
            Err(_) => Waited::MayHaveRun,
        }
    }
}

/// Is the person in the middle of something a change from outside would cut into: a drag or a
/// previewing dialog, an edit a tool is still computing, a dialog or menu that takes the keys, or
/// a script that runs?
pub fn busy(app: &VectorcraftApp) -> Option<&'static str> {
    if app.session.script_running() {
        Some("a script is running")
    } else if app.session.in_interaction() || app.session.tool_editing() {
        Some("an edit is in progress")
    } else if app.any_dialog_open() {
        Some("a dialog or menu is open")
    } else {
        None
    }
}

/// Tell the link which document is open. Cheap; runs every frame and before each tool.
pub fn publish(app: &VectorcraftApp) {
    let Some(link) = &app.studio else { return };
    // A file outside the folders automation may read is not named, as `document.inspect` leaves it out.
    let readable = |path: &String| vectorcraft_engine::file_access::check_read(path).is_ok();
    let key = app.session.active().map(|d| (d.uid, d.title(), d.path.clone().filter(readable)));
    link.publish(key, busy(app).is_some());
}

/// Once a frame: publish the open document, and say in the status line when the connection comes
/// up, drops or is refused. It changes without the person doing anything, wherever they look.
pub fn frame(app: &mut VectorcraftApp) {
    publish(app);
    let Some(link) = app.studio.clone() else { return };
    let now = link.snapshot().phase;
    let before = std::mem::replace(&mut *link.told.lock().unwrap_or_else(PoisonError::into_inner), now);
    let message = match (before, now) {
        (a, b) if a == b => return,
        (_, Phase::Connected) => "Connected to PAULGA Studio",
        (_, Phase::Refused) => "PAULGA Studio refused the connection",
        (Phase::Connected, _) => "Disconnected from PAULGA Studio",
        _ => return,
    };
    app.status(message);
}

/// Once a frame: run the tools the host's connection queued, each to its end, and answer them.
pub fn serve(app: &mut VectorcraftApp) {
    let Some(requests) = app.studio_requests.take() else { return };
    for request in requests.try_iter() {
        if !request.begin() {
            continue;
        }
        // As a control request: held to the automation's folders (`--automation-read-root`), and
        // nothing asks the person or opens another app for it. A bug that panics costs this one
        // tool, not the requests behind it.
        let ran = app.with_control_origin(|app| tools::call(app, &request.params));
        let result = match ran {
            Ok(result) => result,
            Err(message) => {
                app.session.set_replaying(false);
                Err(format!("INTERNAL_ERROR: {message}"))
            }
        };
        request.finish(result);
    }
    app.studio_requests = Some(requests);
}

/// `studio.status`: the connection as the panel shows it.
pub fn status(app: &VectorcraftApp) -> Value {
    let Some(link) = &app.studio else {
        return json!({ "available": false, "state": Phase::Off.id(), "message": UNAVAILABLE });
    };
    publish(app);
    let s = link.snapshot();
    json!({
        "available": true,
        "wanted": s.wanted,
        "state": s.phase.id(),
        "message": s.note.clone().unwrap_or_else(|| s.phase.label().to_string()),
        "port": s.port,
        "studioVersion": s.studio_version,
        "toolsRun": s.tools_run,
        "lastTool": s.last_tool,
        "document": { "name": s.document.name, "path": s.document.path, "runtimeDocumentId": s.document.runtime_id },
        "panelOpen": crate::panel_docking::visible(app, PANEL),
    })
}

/// What a build without the connection says (the web build, and desktops Studio does not run on).
/// What the PAULGA Studio button does on the host: `Ok(true)` when Studio's window came forward or
/// Studio was started, `Ok(false)` when Studio is not installed on this computer.
pub type Opener = Box<dyn Fn() -> Result<bool, String>>;

/// The PAULGA Studio button: Studio's window comes forward, or Studio starts. Where Studio is not
/// installed, and on a host without that action, its website opens instead.
pub fn open(app: &mut VectorcraftApp) {
    match app.studio_open.as_ref().map(|open| open()) {
        Some(Ok(true)) => {}
        Some(Err(error)) => {
            log::warn!("{error}");
            app.status("PAULGA Studio could not be started");
        }
        Some(Ok(false)) | None => app.open_link("help.discord"),
    }
}

pub const UNAVAILABLE: &str = "The PAULGA Studio connection is part of the Windows desktop app.";

/// The `studio.*` and panel commands; `None` for any other id.
pub fn route(app: &mut VectorcraftApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    Some(match id {
        // Window › PAULGA Studio: close the panel when it is shown, else open it.
        "ui.toggle.studio" => app.run("window.panel", json!({ "panel": PANEL, "toggle": true })),
        // Open the panel; one that is shown stays.
        "ui.panel.studio" => crate::panel_docking::reveal_panel(app, PANEL),
        "studio.status" => Ok(status(app)),
        "studio.connect" | "studio.disconnect" => {
            let Some(link) = app.studio.clone() else { return Some(Err(UNAVAILABLE.into())) };
            let wanted = id == "studio.connect";
            link.set_wanted(wanted);
            // Saved with the preferences, so the choice holds after a restart.
            app.ui.studio_connect = wanted;
            Ok(status(app))
        }
        // The automation interface runs the same tools Studio does, with the same checks.
        "studio.tool" => tools::call(app, params),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectorcraft_engine::Session;

    fn app() -> VectorcraftApp {
        VectorcraftApp::new(Session::new(), Default::default())
    }

    fn new_document(app: &mut VectorcraftApp) {
        app.run("file.new", json!({ "width": 200, "height": 100 })).unwrap();
    }

    #[test]
    fn the_studio_button_opens_studio_and_its_website_only_where_studio_is_not_installed() {
        let mut app = app();
        open(&mut app);
        assert_eq!(app.pending_url.take().as_deref(), Some("https://studio.paulga.com"), "a host without the action");
        app = app.with_studio_opener(Box::new(|| Ok(false)));
        open(&mut app);
        assert_eq!(app.pending_url.take().as_deref(), Some("https://studio.paulga.com"), "Studio is not installed");
        app = app.with_studio_opener(Box::new(|| Ok(true)));
        app.status("");
        open(&mut app);
        assert!(app.pending_url.is_none() && app.ui.status.is_empty(), "Studio came forward: nothing else happens");
        app = app.with_studio_opener(Box::new(|| Err("access denied".into())));
        open(&mut app);
        assert!(app.pending_url.is_none());
        assert_eq!(app.ui.status, "PAULGA Studio could not be started");
    }

    #[test]
    fn a_build_without_the_connection_says_so_instead_of_pretending() {
        let mut app = app();
        assert_eq!(app.run("studio.status", json!({})).unwrap()["available"], false);
        assert!(app.run("studio.connect", json!({})).is_err());
    }

    #[test]
    fn connect_and_disconnect_reach_the_host_wake_it_and_are_what_is_saved() {
        let link = Link::new(true);
        let mut app = app().with_studio(link.clone());
        let before = link.snapshot().attempt;
        let off = app.run("studio.disconnect", json!({})).unwrap();
        assert_eq!(off["wanted"], false);
        assert!(!link.snapshot().wanted);
        assert!(!crate::from_app(&app).ui.studio_connect, "the switch is saved off");
        app.run("studio.connect", json!({})).unwrap();
        let s = link.snapshot();
        assert!(s.wanted);
        assert_ne!(s.attempt, before);
        assert!(crate::from_app(&app).ui.studio_connect);
    }

    #[test]
    fn another_document_gets_another_runtime_id_and_the_same_one_keeps_it() {
        let link = Link::new(true);
        let mut app = app().with_studio(link.clone());
        new_document(&mut app);
        publish(&app);
        let first = link.snapshot().document.runtime_id;
        publish(&app);
        assert_eq!(link.snapshot().document.runtime_id, first);
        new_document(&mut app);
        publish(&app);
        let second = link.snapshot().document;
        assert_ne!(second.runtime_id, first);
        assert!(second.name.is_some());
    }

    #[test]
    fn the_person_is_told_when_the_connection_comes_up_and_when_it_drops() {
        let link = Link::new(true);
        let mut app = app().with_studio(link.clone());
        let said = app.ui.status_sets;
        frame(&mut app);
        assert_eq!(app.ui.status_sets, said, "nothing to say while it only looks for Studio");
        link.connected(38380, None);
        frame(&mut app);
        let up = app.ui.status.clone();
        assert_ne!(app.ui.status_sets, said);
        link.report(Phase::Searching, None);
        frame(&mut app);
        let (down, said) = (app.ui.status.clone(), app.ui.status_sets);
        assert_ne!(up, down);
        frame(&mut app);
        assert_eq!(app.ui.status_sets, said, "said once");
    }

    #[test]
    fn the_panel_opens_and_closes_from_its_window_menu_command() {
        let mut app = app();
        new_document(&mut app);
        let shown = |app: &VectorcraftApp| crate::panel_docking::showing(&app.ui, PANEL);
        assert!(!shown(&app));
        app.run("ui.toggle.studio", json!({})).unwrap();
        assert!(shown(&app));
        app.run("ui.toggle.studio", json!({})).unwrap();
        assert!(!shown(&app));
        app.run("ui.panel.studio", json!({})).unwrap();
        app.run("ui.panel.studio", json!({})).unwrap();
        assert!(shown(&app), "opening twice keeps it open");
    }

    #[test]
    fn a_queued_tool_runs_once_and_one_the_host_gave_up_on_never_runs() {
        let (requests, queue) = sync_channel(4);
        let mut app = app().with_studio(Link::new(true)).with_studio_requests(queue);
        new_document(&mut app);
        let draw = || json!({ "name": "run-command", "parameters": { "command": "shape.rectangle", "params": { "x": 0, "y": 0, "width": 10, "height": 10 } } });
        let objects = |app: &VectorcraftApp| app.session.active().map(|d| d.doc.node_count());
        let before = objects(&app);

        let (request, pending) = ToolRequest::new(draw());
        requests.send(request).unwrap();
        serve(&mut app);
        assert!(matches!(pending.wait(Duration::from_secs(5)), Waited::Done(Ok(_))));
        let drawn = objects(&app);
        assert_ne!(drawn, before);

        // The host stops waiting before the UI thread takes the request: it is certain not to run.
        let (request, pending) = ToolRequest::new(draw());
        requests.send(request).unwrap();
        assert_eq!(pending.wait(Duration::ZERO), Waited::NotRun);
        serve(&mut app);
        assert_eq!(objects(&app), drawn);

        // Taken and not yet answered: the host cannot know, and says so.
        let (request, pending) = ToolRequest::new(draw());
        assert!(request.begin());
        assert_eq!(pending.wait(Duration::ZERO), Waited::MayHaveRun);
    }

    /// Runs `command` as Studio does, through the queue the host fills.
    fn studio_runs(app: &mut VectorcraftApp, requests: &SyncSender<ToolRequest>, command: &str) -> Result<Value, String> {
        let (request, pending) = ToolRequest::new(json!({ "name": "run-command", "parameters": { "command": command } }));
        requests.send(request).unwrap();
        serve(app);
        match pending.wait(Duration::from_secs(5)) {
            Waited::Done(result) => result,
            other => panic!("{command}: {other:?}"),
        }
    }

    /// Studio's requests count as automation, the person's own do not: once Studio's request is
    /// answered, whether it worked or not, closing and reverting changed work still ask.
    #[test]
    fn a_studio_request_leaves_the_questions_before_losing_work_as_they_were() {
        let dir = std::env::temp_dir().join(format!("paulga-vector-asks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.vectorcraft").to_string_lossy().into_owned();
        // A saved document with a change since, after `asks` Studio requests.
        let changed = |asks: &[&str]| {
            let (requests, queue) = sync_channel(4);
            let mut app = app().with_studio(Link::new(true)).with_studio_requests(queue);
            // The questions are dialogs of a window.
            crate::unsaved::ready_for_test(&mut app);
            new_document(&mut app);
            app.run("document.save", json!({ "path": path })).unwrap();
            app.run("shape.rectangle", json!({ "x": 0, "y": 0, "width": 10, "height": 10 })).unwrap();
            for command in asks {
                let _ = studio_runs(&mut app, &requests, command);
                assert!(!app.automation_is_acting(), "{command} left the app answering Studio");
            }
            (app, requests)
        };
        let kept = |app: &VectorcraftApp| app.session.active().is_some_and(|d| d.is_dirty());

        for command in ["file.close", "file.revert"] {
            // The person's own, before and after Studio's requests: the same question.
            let (mut alone, _requests) = changed(&[]);
            let question = alone.run(command, json!({})).unwrap();
            assert!(question["pending"].is_string(), "{command} did not ask: {question}");
            let (mut after, _requests) = changed(&["select.all", "no.such.command"]);
            assert_eq!(after.run(command, json!({})).unwrap(), question);
            assert!(kept(&alone) && kept(&after), "{command} lost the change before it was answered");
            // Studio's own request loses nothing without an answer either.
            let (mut asked, requests) = changed(&[]);
            let _ = studio_runs(&mut asked, &requests, command);
            assert!(kept(&asked), "Studio's {command} lost the change without asking");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
