# PAULGA Studio connection

PAULGA Vector connects to the PAULGA Studio desktop app on the same computer, so Studio can read
the open document, capture a picture of it and run PAULGA Vector commands in it. The connection
is built into the Windows desktop app: there is nothing to install.

## Using it

- **Window › PAULGA Studio** opens and closes the panel (panel id `studio`,
  `window.panel {panel: "studio"}`). Like the other panels that are not part of a workspace, it
  first opens floating; it docks, tabs and remembers its place like any panel.
- The panel shows the state (Off, Looking for PAULGA Studio, Connecting, Connected, refused), the
  document Studio sees, Studio's version and port, and how many tools Studio has run.
- **Connect / Disconnect** switches the connection. The choice is kept across restarts
  (`studio_connect` in the saved interface state); it is on by default. **Try Again** looks for
  Studio at once.
- The status line says when the connection comes up, drops or is refused, and names each tool
  that changed the document.

The same through the automation interface (`engine.execute`):

| Command | Result |
|---|---|
| `ui.toggle.studio` / `ui.panel.studio` | Close-or-open / open the panel. |
| `studio.connect` / `studio.disconnect` | Switch the connection; replies as `studio.status`. |
| `studio.status` | `{available, wanted, state, message, port, studioVersion, toolsRun, lastTool, document, panelOpen}`. |
| `studio.tool` `{name, parameters?, expectedRuntimeDocumentId?}` | Run a tool exactly as Studio's connection does. Also a control method. |

On the web build, on macOS and on Linux, and in `vectorcraft-cli`, `studio.status` replies
`available: false` and the others fail with that reason; the panel says the same.

## How it connects

1. Studio writes `%APPDATA%\@paulga\<app>\bridge.json`: a session token, its process id and, per
   program, whether it listens and on which loopback port (`status["paulga-vector"]`, ports
   38380–38389).
2. PAULGA Vector reads the freshest file whose Studio has not marked itself as exited and connects
   only to the port recorded for it. Other ports are never probed.
3. Before the token is sent, it checks that the process on that port is the Studio the file names
   (`desktopPid`, read from `netstat.exe`). A stale file cannot hand the token to another program.
4. It signs in (`x-paulga-session` header, then `auth`), and sends `cad:status` with the open
   document whenever that changes. The messages are the ones PAULGA CAD exchanges with Studio
   (`cad:execute-tool`, `cad:tool-started`, `cad:tool-result`, `ping`/`pong`, `disconnect`).

A dropped connection is retried after 1, 2, 4, 8, 16 s. A Studio that said it is exiting is not
tried again; a refused token is not sent again until Studio restarts or Connect is pressed.

Code: `apps/vectorcraft/src/paulga_studio/` (the socket), `crates/ui-egui/src/studio.rs` (state,
commands, the queue to the UI thread), `studio/tools.rs` (tools), `studio/panel.rs` (panel).

## Tools

`get-capabilities` lists every tool with its parameters (`TOOLS` in `studio/tools.rs`): these, and
the ones that open, save, place, draw, style, transform and exchange objects, each a face on
registered commands. Coordinates are document points.

| Tool | Access | What it does |
|---|---|---|
| `get-capabilities` | read | This list, with parameter schemas. |
| `get-context` | read | Open documents (`index`, `name`, `path`, `modified`, `active`) and the active one: `document.inspect` without its layer tree (name, path, units, color mode, artboards, current layer, object count, paint), with `layerCount`, `selectedCount` and the `view` (center, zoom, rotation). |
| `get-selection` | read | `selectedIds`; `geometry: true` adds `objects` (`document.inspect {ids}`: name, kind, bounds, paint; `limit` 200, at most 5000) and `selectionBounds`. |
| `query-buckets` | read | Top-level layers as buckets: `{id: "layer:<id>", name, kind: "layer", visible, color: "#rrggbb", meta: {layerId, locked, current, template, printable, bounds}}`, front first. |
| `list-commands` | read | The command catalog for `run-command`: `id`, `label`, `params`, `enabled`; `filter`, `limit` (60, at most 5000, which is more than there are). |
| `capture-view` | read | PNG on white as base64 in `image`, with `width`, `height`, `mimeType`, `region` and `scale`. `mode: current` is what the window shows, `whole` every artboard and all artwork; `longEdgePx` 256–8192 (default 2048). |
| `run-command` | change | One registered command with JSON `params`, checked as `engine.execute` checks them. |
| `undo` | change | Undo `count` changes (default 1); replies how many were undone. |

Rules every tool follows:

- **One document.** A request that carries `expectedRuntimeDocumentId` runs only if that document
  is still the open one (`DOCUMENT_FENCE_MISMATCH` otherwise). Another document, or the same one
  under another name or file, has another id.
- **The person first.** A change is refused (`CAD_BUSY`) while a drag or a previewing dialog is
  under way, a tool is still computing an edit, a dialog or menu that takes the keys is open, or a
  script runs; reads still answer.
- **No code.** `run-command` refuses (`COMMAND_REFUSED`) every `script.*`, `plugin.*`, `action.*`,
  `actionSet.*`, `actionStudio.*`, `ui.action.*`, `ui.actionSet.*`, `ui.actionStudio.*` and
  `studio.*` command, `ui.runScript`,
  `ui.runInstalledScript`, `ui.checkScript`, `ui.installPlugin`, `ui.batchDialog`,
  `help.safeMode`, `window.pluginPanel` and `app.quit`, in any letter case; a `command.batch` with such a step; and any
  command whose parameters hold a string that starts with `plugin.` or `plugin:` (an effect, importer,
  exporter or panel a plug-in adds). `list-commands` leaves the refused commands out.
- **Undo.** Each change is an ordinary undo step.
- Results over 50 MB are answered as a failure (`RESULT_TOO_LARGE`), not dropped.
- A tool that waits longer than Studio does is answered `TIMEOUT_NOT_RUN` (it was withdrawn and
  will not run) or `TIMEOUT_MAY_HAVE_RUN`.

## Not yet

- `execute-script` runs JavaScript only with the authorization Studio puts on that one request.
  Studio cannot run plug-ins in PAULGA Vector.
- `run-command` can open, save and export documents by path. Files are not limited to Studio's
  folders. With `--control` and automation roots in force, those roots hold for Studio's tools
  too.
- `run-command` can run a command that opens a dialog (`edit.preferences`, a command with no
  parameters that asks first). The dialog waits for the person, and changes are refused until it
  closes.
- A document that already uses an installed plug-in's effect is drawn with that plug-in, in
  `capture-view` as on screen.
- `capture-view` `current` ignores Outline view and a turned view: it draws the upright rectangle
  around what the window shows, as an export would. Before the window has shown the document it
  draws the active artboard.
- Sublayers are not buckets; `document.inspect` through `run-command` reads the whole tree.
- The Studio check is by process id; Studio's code signature is not verified.
- macOS and Linux: Studio writes its connection file only on Windows.
