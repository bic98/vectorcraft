//! The tools PAULGA Studio runs in this program. Each one is a thin face on registered commands,
//! so Studio can do nothing the command search cannot, and every change is an ordinary undo step.
//!
//! [`call`] is the single entry: the host's connection ([`super::serve`]), the control method
//! `studio.tool` and the command of the same name all go through it, with the same checks.

use craft_geom::Rect;
use serde_json::{Map, Value, json};
use vectorcraft_doc::NodeKind;
use vectorcraft_render::encode::{RasterExportOptions, RasterFormat};

use crate::VectorcraftApp;

/// What a tool does to the document; Studio asks its operator before a `Change`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Change,
    /// Runs JavaScript/ExtendScript Studio sent. Only with the authorization Studio's bridge puts
    /// on that one request ([`authorize`]), never from a parameter.
    Script,
}

pub struct Tool {
    pub name: &'static str,
    pub access: Access,
    pub domain: &'static str,
    pub risk: &'static str,
    pub description: &'static str,
    /// The parameters as JSON Schema properties: `(name, type, description)`.
    pub params: &'static [(&'static str, &'static str, &'static str)],
}

const fn read(
    name: &'static str,
    domain: &'static str,
    description: &'static str,
    params: &'static [(&'static str, &'static str, &'static str)],
) -> Tool {
    Tool { name, access: Access::Read, domain, risk: "low", description, params }
}

const fn change(
    name: &'static str,
    domain: &'static str,
    risk: &'static str,
    description: &'static str,
    params: &'static [(&'static str, &'static str, &'static str)],
) -> Tool {
    Tool { name, access: Access::Change, domain, risk, description, params }
}

/// Every tool, in the order `get-capabilities` lists them. Studio's allowlist for this program
/// names exactly these.
pub const TOOLS: &[Tool] = &[
    read("get-capabilities", "system", "List the tools PAULGA Vector runs for PAULGA Studio.", &[]),
    read(
        "get-context",
        "document",
        "The open documents and the active one: name, path, units, color mode, artboards, current layer, object count, selection, view.",
        &[],
    ),
    read(
        "inspect-document",
        "document",
        "Inspect the active document tree (layers, artboards, objects) as JSON.",
        &[("depth", "integer", "Tree depth to return (default 2)."), ("limit", "integer", "Most objects returned (default 200, at most 5000).")],
    ),
    read(
        "query-objects",
        "data",
        "Query vector objects by ids or inspect the active document's object list.",
        &[("ids", "array", "Optional object ids to inspect."), ("limit", "integer", "Most objects returned (default 200, at most 5000).")],
    ),
    read(
        "get-selection",
        "object",
        "Ids of the selected objects; with `geometry`, each one's name, kind, bounds and paint too.",
        &[
            ("geometry", "boolean", "Also return each object's name, kind, bounds and paint (default false)."),
            ("limit", "integer", "Most objects returned with geometry (default 200, at most 5000)."),
            (
                "idsFilePath",
                "string",
                "PAULGA Studio's new selection id file (software-snapshots/<uuid>.ids): the whole selection is written there and only counts are returned.",
            ),
        ],
    ),
    read("query-buckets", "layer", "The document's top-level layers as buckets: id `layer:<id>`, name, color, whether shown.", &[]),
    read(
        "list-commands",
        "system",
        "PAULGA Vector's command catalog for `run-command`: id, label and the JSON parameters each takes.",
        &[
            ("filter", "string", "Only commands whose id or label contains this text."),
            ("limit", "integer", "Most commands returned (default 60, at most 5000)."),
        ],
    ),
    read(
        "capture-view",
        "view",
        "A PNG of the artwork: the part the window shows or the whole document, on white, or the selected objects alone, on nothing.",
        &[
            (
                "mode",
                "string",
                "`current` (default): what the window shows; `whole`: every artboard and all artwork; `selection`: the selected objects alone, cropped to what they draw, transparent around them.",
            ),
            ("longEdgePx", "integer", "Long edge in pixels, 256 to 8192 (default 2048)."),
        ],
    ),
    change(
        "new-document",
        "document",
        "medium",
        "Create a new vector document (width, height in points; defaults 612x792).",
        &[
            ("width", "number", "Artboard width in points."),
            ("height", "number", "Artboard height in points."),
            ("name", "string", "Optional document name."),
        ],
    ),
    change(
        "open-document",
        "document",
        "medium",
        "Open a vector document (.vectorcraft, .svg, .pdf, .ai, .eps, etc.) from disk.",
        &[("path", "string", "Absolute file path to open.")],
    ),
    change(
        "save-document",
        "document",
        "medium",
        "Save the active document (.vectorcraft), or export it to another format (.svg, .pdf, .png, etc.). An export leaves the document where it is saved.",
        &[
            ("path", "string", "Destination file path (default: the file the document was opened from or last saved to)."),
            ("format", "string", "Optional export format."),
        ],
    ),
    change(
        "place-image",
        "object",
        "medium",
        "Place an image or SVG file from disk into the active document.",
        &[
            ("path", "string", "Absolute file path to place."),
            ("x", "number", "Optional X position in points."),
            ("y", "number", "Optional Y position in points."),
            ("width", "number", "Optional placed width in points."),
            ("height", "number", "Optional placed height in points."),
            ("link", "boolean", "Link instead of embedding (default false)."),
        ],
    ),
    change(
        "select",
        "object",
        "low",
        "Select objects by id, select all, or clear the selection.",
        &[("ids", "array", "Object ids to select."), ("all", "boolean", "Select all objects."), ("clear", "boolean", "Clear the selection.")],
    ),
    change(
        "create-shape",
        "object",
        "low",
        "Create a rectangle, ellipse, polygon, star, or line.",
        &[
            ("kind", "string", "`rectangle` (default), `ellipse`, `polygon`, `star`, or `line`."),
            ("x", "number", "Left edge in points; the center for a polygon or star given by `radius`; where a line starts."),
            ("y", "number", "Top edge in points; the center for a polygon or star given by `radius`; where a line starts."),
            ("width", "number", "Width in points; for a line, how far it runs across."),
            ("height", "number", "Height in points; for a line, how far it runs down."),
            ("radius", "number", "Corner radius (rectangle) or radius (polygon/star)."),
            ("sides", "integer", "Number of sides/points (polygon/star)."),
        ],
    ),
    change(
        "create-path",
        "object",
        "low",
        "Create a vector path from points or SVG path data.",
        &[
            ("points", "array", "Array of [x, y] points."),
            ("d", "string", "Optional SVG path `d` string."),
            ("closed", "boolean", "Close the path (default false)."),
        ],
    ),
    change(
        "create-text",
        "object",
        "low",
        "Create point or area text at [x, y].",
        &[
            ("text", "string", "Text content."),
            ("x", "number", "X position in points."),
            ("y", "number", "Y position in points."),
            ("fontSize", "number", "Font size in points."),
            ("fontFamily", "string", "Optional font family name."),
        ],
    ),
    change(
        "set-style",
        "object",
        "low",
        "Set fill color, stroke color, or stroke width on the selected objects (or given `ids`).",
        &[
            ("ids", "array", "Optional object ids to select before styling."),
            ("fill", "string", "Fill hex color `#rrggbb` or `none`."),
            ("stroke", "string", "Stroke hex color `#rrggbb` or `none`."),
            ("strokeWidth", "number", "Stroke width in points."),
        ],
    ),
    change(
        "transform-objects",
        "object",
        "medium",
        "Move, scale, or rotate the selected objects (or given `ids`).",
        &[
            ("ids", "array", "Optional object ids to transform."),
            ("dx", "number", "Horizontal offset in points."),
            ("dy", "number", "Vertical offset in points."),
            ("scaleX", "number", "Horizontal scale factor."),
            ("scaleY", "number", "Vertical scale factor (default: the same as `scaleX`)."),
            ("angle", "number", "Rotation in degrees, counter-clockwise."),
        ],
    ),
    change(
        "delete-objects",
        "object",
        "medium",
        "Delete the selected objects (or given `ids`).",
        &[("ids", "array", "Optional object ids to delete.")],
    ),
    change(
        "create-layer",
        "layer",
        "low",
        "Create a new top-level layer.",
        &[("name", "string", "Optional layer name."), ("color", "string", "Optional highlight color `#rrggbb`.")],
    ),
    Tool {
        name: "run-command",
        access: Access::Change,
        domain: "system",
        risk: "high",
        description: "Run one PAULGA Vector command with JSON parameters (see `list-commands`). Commands that run scripts, actions or plug-ins, or quit the program, are refused.",
        params: &[
            ("command", "string", "Command id, e.g. `shape.rectangle`, `object.group`, `layer.new`."),
            ("params", "object", "The command's parameters."),
        ],
    },
    change(
        "run-batch",
        "system",
        "high",
        "Run multiple PAULGA Vector commands in one undo step (`commands`: `[{command, params}]`).",
        &[("commands", "array", "Array of `{command, params}` objects to run as one undo step.")],
    ),
    Tool {
        name: "undo",
        access: Access::Change,
        domain: "system",
        risk: "medium",
        description: "Undo the last change, or the last `count` changes.",
        params: &[("count", "integer", "Steps to undo (default 1).")],
    },
    change(
        "redo",
        "system",
        "medium",
        "Redo the last undone change, or the last `count` changes.",
        &[("count", "integer", "Steps to redo (default 1).")],
    ),
    Tool {
        name: "apply-layer-visibility",
        access: Access::Change,
        domain: "layer",
        risk: "low",
        description: "Show or hide top-level layers: `states` [{name, visible}] (a layer's name, or its bucket id `layer:<id>` as `id`), or `showAll: true`.",
        params: &[("states", "array", "[{name, visible}] for each layer to change."), ("showAll", "boolean", "Show every layer, before `states`.")],
    },
    read(
        "export-selected-mesh",
        "object",
        "Export selected vector paths (or all artwork) as a PAULGA Send Mode mesh bundle.",
        &[
            ("scope", "string", "`selection-only`, `selection-or-all` (default), or `all`."),
            ("ids", "array", "Optional node ids to export directly."),
            ("bundleFilePath", "string", "Optional file path to write the bundle JSON to."),
        ],
    ),
    Tool {
        name: "import-mesh-bundle",
        access: Access::Change,
        domain: "object",
        risk: "medium",
        description: "Import a PAULGA Send Mode mesh bundle (curves, meshes, images) into the active document.",
        params: &[
            ("bundle", "object", "Inline Send Mode bundle JSON."),
            ("bundleFilePath", "string", "Path to a Send Mode bundle JSON file."),
            ("bundleFilePaths", "array", "Chunked Send Mode bundle JSON file paths."),
        ],
    },
    Tool {
        name: "execute-script",
        access: Access::Script,
        domain: "system",
        risk: "high",
        description: "Run JavaScript / ExtendScript in PAULGA Vector through `vc.run(id, params)` and `vc.document`, as one transactional undo step (rolled back on error). Needs script execution switched on for PAULGA Vector in PAULGA Studio.",
        params: &[
            ("code", "string", "JavaScript/ExtendScript source (at most 16000 chars). Use `vc.run(id, params)` and `vc.log(...)`."),
            ("args", "object", "Optional JSON arguments exposed as `vc.args`."),
        ],
    },
];

/// Commands `run-command` does not run, by how their id starts (compared in lower case): they
/// run a script, an action or plug-in code, change which plug-ins load, or are this connection's
/// own.
const REFUSED_PREFIXES: &[&str] =
    &["script.", "plugin.", "action.", "actionset.", "actionstudio.", "ui.action.", "ui.actionset.", "ui.actionstudio.", "studio."];
/// Commands `run-command` does not run, by id (in lower case): the interface's ways to the same
/// (Other Script…, an installed script, Check Script…, Install Plug-in…, a plug-in's panel, Batch…,
/// Safe Mode…), and quitting.
const REFUSED: &[&str] = &[
    "app.quit",
    "ui.runscript",
    "ui.runinstalledscript",
    "ui.checkscript",
    "ui.installplugin",
    "ui.batchdialog",
    "help.safemode",
    "window.pluginpanel",
];

const DEFAULT_PAGE: u64 = 200;
const MAX_PAGE: u64 = 5000;
const DEFAULT_LONG_EDGE: f64 = 2048.0;
const MAX_SCRIPT_CHARS: usize = 16_000;
const MAX_AUTHORIZATION_MS: u64 = 5 * 60 * 1000;

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// What `get-capabilities` answers: one descriptor per tool.
pub fn capabilities() -> Value {
    let operations: Vec<Value> = TOOLS
        .iter()
        .map(|tool| {
            let verb = tool.name.replace('-', "_");
            let properties: Map<String, Value> =
                tool.params.iter().map(|(name, kind, description)| (name.to_string(), json!({ "type": kind, "description": description }))).collect();
            json!({
                "toolName": tool.name,
                "action": format!("cad.{verb}"),
                "domain": tool.domain,
                "verb": verb,
                "description": tool.description,
                "risk": tool.risk,
                "access": match tool.access {
                    Access::Read => "read",
                    Access::Change => "change",
                    Access::Script => "script",
                },
                "requiresScriptAuthorization": tool.access == Access::Script,
                "paramSchema": { "type": "object", "properties": properties },
            })
        })
        .collect();
    json!({
        "platform": super::PLATFORM,
        "displayName": super::DISPLAY_NAME,
        "pluginVersion": env!("CARGO_PKG_VERSION"),
        "cadVersion": env!("CARGO_PKG_VERSION"),
        "units": "points",
        "supportsDocumentFence": true,
        // get-selection writes Studio's selection id file and export-selected-mesh reads it (ids_file.rs).
        "selectionIdsFileVersion": 1,
        "operations": operations,
    })
}

/// Run the tool `params` names: `{name | toolName, parameters?, expectedRuntimeDocumentId?}`.
///
/// A request meant for another document than the open one is refused before anything runs, and so
/// is a change while the person is in the middle of something ([`super::busy`]).
pub fn call(app: &mut VectorcraftApp, params: &Value) -> Result<Value, String> {
    let name = params.get("name").or_else(|| params.get("toolName")).and_then(Value::as_str).ok_or("missing tool `name`")?;
    let tool = find(name).ok_or_else(|| format!("UNSUPPORTED_TOOL: PAULGA Vector has no tool named `{name}`; get-capabilities lists them"))?;
    let empty = json!({});
    let parameters = match params.get("parameters") {
        None | Some(Value::Null) => &empty,
        Some(p) if p.is_object() => p,
        Some(_) => return Err("tool `parameters` must be an object".into()),
    };
    super::publish(app);
    if let (Some(expected), Some(link)) = (params.get("expectedRuntimeDocumentId").and_then(Value::as_str), &app.studio) {
        let open = link.snapshot().document.runtime_id;
        if open != expected {
            return Err(format!("DOCUMENT_FENCE_MISMATCH: the request was for document {expected}, and PAULGA Vector now shows {open}"));
        }
    }
    if tool.access == Access::Script {
        let open = app.studio.as_ref().map(|link| link.snapshot().document.runtime_id);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        authorize(params, open.as_deref(), now)?;
    }
    if tool.access != Access::Read
        && let Some(why) = super::busy(app)
    {
        return Err(format!("CAD_BUSY: {why} in PAULGA Vector; finish or cancel it first"));
    }
    let result = run(app, tool.name, parameters)?;
    if tool.access != Access::Read {
        // The change did not come from this window: say so where the person looks.
        app.status(format!("PAULGA Studio ran {}", tool.name));
    }
    Ok(result)
}

fn run(app: &mut VectorcraftApp, name: &str, p: &Value) -> Result<Value, String> {
    match name {
        "get-capabilities" => Ok(capabilities()),
        "get-context" => Ok(context(app)),
        "inspect-document" => inspect_document(app, p),
        "query-objects" => query_objects(app, p),
        "get-selection" => selection(app, p),
        "query-buckets" => Ok(buckets(app)),
        "list-commands" => Ok(commands(app, p)),
        "capture-view" => capture(app, p),
        "new-document" => run_checked(app, "file.new", p.clone()),
        "open-document" => open_document(app, p),
        "save-document" => save_document(app, p),
        "place-image" => place_image(app, p),
        "select" => select_tool(app, p),
        "create-shape" => create_shape(app, p),
        "create-path" => create_path(app, p),
        "create-text" => create_text(app, p),
        "set-style" => set_style(app, p),
        "transform-objects" => transform_objects(app, p),
        "delete-objects" => delete_objects(app, p),
        "create-layer" => run_checked(app, "layer.new", p.clone()),
        "run-command" => run_command(app, p),
        "run-batch" => run_checked(app, "command.batch", p.clone()),
        "undo" => undo(app, p),
        "redo" => redo(app, p),
        "apply-layer-visibility" => layer_visibility(app, p),
        "export-selected-mesh" => super::exchange::export_selected_mesh(app, p),
        "import-mesh-bundle" => super::exchange::import_mesh_bundle(app, p),
        "execute-script" => execute_script(app, p),
        other => Err(format!("UNSUPPORTED_TOOL: {other}")),
    }
}

/// Whether the request may run a script: `scriptAuthorization` must be Studio's, for this very
/// request (`requestId`), this connection (`clientId`) and the document that is open (`open`),
/// and not expired.
pub fn authorize(request: &Value, open: Option<&str>, now_unix_ms: u64) -> Result<(), String> {
    let invalid = |why: &str| Err(format!("SCRIPT_AUTHORIZATION_INVALID: {why}"));
    let Some(auth) = request.get("scriptAuthorization").filter(|a| a.is_object()) else {
        return Err("SCRIPT_AUTHORIZATION_REQUIRED: PAULGA Vector runs a script only when PAULGA Studio authorizes that request; switch script execution on for PAULGA Vector in PAULGA Studio".into());
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if auth.get("enabled") != Some(&Value::Bool(true)) {
        return invalid("it is not enabled");
    }
    let (Some(request_id), Some(client_id), Some(open)) = (text(request, "requestId"), text(request, "clientId"), open) else {
        return invalid("the request does not come from a PAULGA Studio connection");
    };
    if text(auth, "requestId").as_deref() != Some(request_id.as_str()) {
        return invalid("it is for another request");
    }
    if text(auth, "targetClientId").as_deref() != Some(client_id.as_str()) {
        return invalid("it is for another connection");
    }
    if text(auth, "runtimeDocumentId").as_deref() != Some(open) {
        return invalid("it is for another document than the open one");
    }
    match auth.get("expiresAtUnixMs").and_then(Value::as_u64) {
        Some(expires) if expires <= now_unix_ms => Err("SCRIPT_AUTHORIZATION_EXPIRED: the authorization ran out before the script started".into()),
        Some(expires) if expires - now_unix_ms > MAX_AUTHORIZATION_MS => invalid("it lasts longer than five minutes"),
        Some(_) => Ok(()),
        None => invalid("it has no expiry"),
    }
}

/// `document.inspect` of the active document without its layer tree; `None` with no document.
fn inspect(app: &mut VectorcraftApp, query: Value) -> Option<Map<String, Value>> {
    inspect_to(app, query, 0)
}

/// The document with the rows under each layer down to `depth` (0: the layers alone).
fn inspect_to(app: &mut VectorcraftApp, mut query: Value, depth: u64) -> Option<Map<String, Value>> {
    app.session.active()?;
    query["depth"] = json!(depth);
    match app.run("document.inspect", query) {
        Ok(Value::Object(document)) => Some(document),
        _ => None,
    }
}

fn context(app: &mut VectorcraftApp) -> Value {
    let active = app.session.active_index();
    let readable = |path: &String| vectorcraft_engine::file_access::check_read(path).is_ok();
    let documents: Vec<Value> = app
        .session
        .documents()
        .iter()
        .enumerate()
        .map(|(index, d)| json!({ "index": index, "name": d.title(), "path": d.path.clone().filter(readable), "modified": d.is_dirty(), "active": Some(index) == active }))
        .collect();
    let runtime_id = app.studio.as_ref().map(|link| link.snapshot().document.runtime_id);
    let view = app.view().map(|v| json!({ "center": [v.center.x, v.center.y], "zoom": v.zoom, "rotation": v.rotation, "outline": v.outline }));
    let mut out = json!({
        "platform": super::PLATFORM,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "documents": documents,
        "document": Value::Null,
        "runtimeDocumentId": runtime_id,
        "selectedCount": 0,
        "busy": super::busy(app),
    });
    // No document open (the Home screen): the list is empty and `document` stays null.
    if let Some(mut document) = inspect(app, json!({ "limit": 0 })) {
        // The layers come from query-buckets and the selected ids from get-selection.
        let selected = document.remove("selection").and_then(|ids| ids.as_array().map(Vec::len)).unwrap_or(0);
        let layers = document.remove("total").unwrap_or(Value::Null);
        for key in ["layers", "history", "redo", "layerRows"] {
            document.remove(key);
        }
        document.insert("name".into(), document.get("title").cloned().unwrap_or(Value::Null));
        document.insert("layerCount".into(), layers);
        document.insert("selectedCount".into(), json!(selected));
        document.insert("view".into(), view.unwrap_or(Value::Null));
        out["selectedCount"] = json!(selected);
        out["document"] = Value::Object(document);
    }
    out
}

fn selection(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    // `idsFilePath`: the selection goes into Studio's id file, whatever its size; only counts come back.
    if let Some(raw) = p.get("idsFilePath").and_then(Value::as_str) {
        return super::exchange::capture_selection_ids(app, raw);
    }
    let ids = inspect(app, json!({ "limit": 0 })).and_then(|mut document| document.remove("selection")).unwrap_or_else(|| json!([]));
    let count = ids.as_array().map_or(0, Vec::len);
    let mut out = json!({ "selectedIds": ids, "selectedCount": count });
    if p.get("geometry").and_then(Value::as_bool) == Some(true) && count > 0 {
        let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
        let found = app.run("document.inspect", json!({ "ids": out["selectedIds"], "depth": 0, "limit": limit }))?;
        let objects = found.get("nodes").cloned().unwrap_or_else(|| json!([]));
        out["returned"] = json!(objects.as_array().map_or(0, Vec::len));
        out["objects"] = objects;
        out["selectionBounds"] = found.get("selectionBounds").cloned().unwrap_or(Value::Null);
    }
    Ok(out)
}

/// A top-level layer's highlight colour as `#rrggbb`, and what Layer Options says about it.
fn layer_options(app: &VectorcraftApp, id: u64) -> Option<(String, Value)> {
    let document = &app.session.active()?.doc;
    let layer = document.layers.iter().find(|layer| layer.id.0 == id)?;
    let NodeKind::Layer { color, template, printable, .. } = &layer.kind else { return None };
    let [r, g, b] = color.rgb();
    Some((format!("#{r:02x}{g:02x}{b:02x}"), json!({ "template": template, "printable": printable })))
}

/// Studio's 모델 작업 layer eye and its "only these" focus: each named top-level layer shown or
/// hidden with `layer.setProps`. A name matches case-insensitively; `id` takes a bucket id
/// (`layer:<id>`).
fn layer_visibility(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let document = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Vector")?;
    let layers: Vec<(u64, String, bool)> =
        document.doc.layers.iter().map(|layer| (layer.id.0, layer.display_name().to_string(), layer.visible)).collect();
    let mut wanted: Vec<(u64, bool)> = Vec::new();
    if p.get("showAll").and_then(Value::as_bool) == Some(true) {
        wanted.extend(layers.iter().map(|(id, ..)| (*id, true)));
    }
    let mut failed = Vec::new();
    for state in p.get("states").and_then(Value::as_array).into_iter().flatten() {
        let Some(visible) = state.get("visible").and_then(Value::as_bool) else {
            return Err("each of `states` needs a layer `name` (or `id`) and a boolean `visible`".into());
        };
        let by_id = state.get("id").and_then(Value::as_str).and_then(|id| id.strip_prefix("layer:")).and_then(|id| id.parse::<u64>().ok());
        let name = state.get("name").and_then(Value::as_str);
        match layers.iter().find(|(id, n, _)| by_id == Some(*id) || name.is_some_and(|name| n.eq_ignore_ascii_case(name))) {
            Some((id, ..)) => {
                wanted.retain(|(w, _)| w != id);
                wanted.push((*id, visible));
            }
            // A row under a layer (an object, a group, a sublayer) by its bucket id: `layer.setProps` takes any row.
            None if by_id.is_some() => {
                let id = by_id.unwrap_or_default();
                wanted.retain(|(w, _)| *w != id);
                wanted.push((id, visible));
            }
            None => failed.push(json!({ "name": name.unwrap_or_default(), "error": "no such layer" })),
        }
    }
    if wanted.is_empty() && failed.is_empty() {
        return Err("apply-layer-visibility needs `states` [{name, visible}] or `showAll: true`".into());
    }
    let (mut changed, mut unchanged) = (0u32, 0u32);
    for (id, visible) in wanted {
        if layers.iter().any(|(l, _, shown)| *l == id && *shown == visible) {
            unchanged += 1;
            continue;
        }
        match app.run("layer.setProps", json!({ "ids": [id], "visible": visible })) {
            Ok(_) => changed += 1,
            Err(error) => failed.push(json!({ "id": format!("layer:{id}"), "error": error })),
        }
    }
    Ok(json!({ "changed": changed, "unchanged": unchanged, "failed": failed }))
}

/// How deep the rows under a layer are listed for Studio, and how many rows and pictures at the most.
const BUCKET_DEPTH: u64 = 8;
const BUCKET_ROWS: usize = 2000;
const BUCKET_PICTURES: usize = 400;

/// The rows under one row of the Layers panel (a layer's objects, a group's members, a sublayer), in the panel's
/// order: Studio's layer list shows what the panel shows, a group as a group with its members under it.
fn child_buckets(doc: Option<&vectorcraft_doc::Document>, nodes: &Value, parent: u64, depth: u64, out: &mut Vec<Value>, listed: &mut Vec<u64>) {
    for node in nodes.as_array().into_iter().flatten() {
        if out.len() >= BUCKET_ROWS {
            return;
        }
        let Some(id) = node.get("id").and_then(Value::as_u64) else { continue };
        let members = node.get("children").filter(|v| v.is_array());
        let mut meta = json!({
            "layerId": id,
            "parent": format!("layer:{parent}"),
            "depth": depth,
            "layerKind": node["kind"],
            "locked": node["locked"],
            "bounds": node["bounds"],
        });
        if let Some(members) = members.and_then(Value::as_array) {
            meta["children"] = json!(members.len());
        }
        meta["thumbnail"] = json!(doc.filter(|_| out.len() < BUCKET_PICTURES).and_then(|doc| layer_thumbnail(doc, id)));
        listed.push(id);
        out.push(json!({ "id": format!("layer:{id}"), "name": node["name"], "kind": "layer", "visible": node["visible"], "meta": meta }));
        if let Some(members) = members.filter(|_| depth < BUCKET_DEPTH) {
            child_buckets(doc, members, id, depth + 1, out, listed);
        }
    }
}

fn buckets(app: &mut VectorcraftApp) -> Value {
    let Some(document) = inspect_to(app, json!({ "limit": BUCKET_ROWS }), BUCKET_DEPTH) else {
        return json!({ "kinds": ["layer"], "count": 0, "buckets": [] });
    };
    let current = document.get("currentLayer").cloned().unwrap_or(Value::Null);
    let doc = app.session.active().map(|d| d.doc.clone());
    let mut out = Vec::new();
    let mut listed = Vec::new();
    for layer in document.get("layers").and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = layer.get("id").and_then(Value::as_u64) else { continue };
        let (color, options) = layer_options(app, id).unzip();
        let mut meta = options.unwrap_or_else(|| json!({}));
        meta["layerId"] = json!(id);
        meta["locked"] = layer["locked"].clone();
        meta["current"] = json!(current == layer["id"]);
        meta["bounds"] = layer["bounds"].clone();
        let members = layer.get("children").filter(|v| v.is_array());
        if let Some(count) = layer.get("childCount").cloned().or_else(|| members.and_then(Value::as_array).map(|m| json!(m.len()))) {
            meta["children"] = count;
        }
        meta["depth"] = json!(0);
        meta["layerKind"] = json!("Layer");
        // The layer's picture, as the Layers panel draws it.
        meta["thumbnail"] = json!(doc.as_deref().and_then(|doc| layer_thumbnail(doc, id)));
        listed.push(id);
        out.push(
            json!({ "id": format!("layer:{id}"), "name": layer["name"], "kind": "layer", "visible": layer["visible"], "color": color, "meta": meta }),
        );
        if let Some(members) = members {
            child_buckets(doc.as_deref(), members, id, 1, &mut out, &mut listed);
        }
    }
    LAYER_PICTURES.with(|pictures| pictures.borrow_mut().retain(|id, _| listed.contains(id)));
    json!({ "kinds": ["layer"], "count": out.len(), "buckets": out })
}

/// A layer picture's side in pixels: a 16-point cell at twice the pixels.
const THUMBNAIL_PX: u32 = 32;

/// By layer id: the layer a picture was made of, and the picture.
type LayerPictures = std::collections::HashMap<u64, (std::sync::Arc<vectorcraft_doc::Node>, Option<String>)>;

thread_local! {
    /// The pictures already made for Studio's layer list, by layer id, with the layer each was
    /// made of: an unchanged layer keeps its `Arc`, so its picture is not drawn again.
    static LAYER_PICTURES: std::cell::RefCell<LayerPictures> =
        std::cell::RefCell::default();
}

/// Layer `id`'s picture for Studio's layer list, as a PNG data URL; none for a layer that draws
/// nothing or is too heavy to draw while Studio waits.
fn layer_thumbnail(doc: &vectorcraft_doc::Document, id: u64) -> Option<String> {
    use vectorcraft_ui_dialogs::panels::layers::thumbs;
    let node = thumbs::node_arc(doc, vectorcraft_doc::NodeId(id))?;
    LAYER_PICTURES.with(|pictures| {
        let mut pictures = pictures.borrow_mut();
        if let Some((made_of, picture)) = pictures.get(&id)
            && std::sync::Arc::ptr_eq(made_of, &node)
        {
            return picture.clone();
        }
        let picture = thumbs::studio_layer_thumbnail(doc, &node, THUMBNAIL_PX)
            .map(|png| format!("data:image/png;base64,{}", vectorcraft_format::base64_encode(&png)));
        pictures.insert(id, (node, picture.clone()));
        picture
    })
}

/// Does `run-command` refuse the command `id`?
fn refused(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    REFUSED.contains(&id.as_str()) || REFUSED_PREFIXES.iter().any(|prefix| id.starts_with(prefix))
}

/// The first reason `run-command` refuses `command` with `params`, if any: the command itself, a
/// step of a batch, or a plug-in its parameters name (an effect, importer or exporter a plug-in
/// adds is `plugin.<id>…`, its panel `plugin:<id>`, and running either runs the plug-in's code).
fn refusal(command: &str, params: &Value, depth: usize) -> Option<String> {
    if refused(command) {
        return Some(format!("PAULGA Studio does not run `{command}` through run-command"));
    }
    if depth > 8 {
        return Some("the batch is nested too deeply".into());
    }
    if command == "command.batch" {
        for step in params.get("commands").and_then(Value::as_array).into_iter().flatten() {
            let inner = step.get("command").and_then(Value::as_str).unwrap_or_default();
            if let Some(why) = refusal(inner, step.get("params").unwrap_or(&Value::Null), depth + 1) {
                return Some(why);
            }
        }
        return None;
    }
    names_plugin(params)
        .then(|| format!("the parameters of `{command}` name a plug-in, and PAULGA Studio does not run plug-in code through run-command"))
}

/// Does a string anywhere in `value` start as a plug-in's id does?
fn names_plugin(value: &Value) -> bool {
    match value {
        Value::String(text) => {
            let text = text.trim_start().to_ascii_lowercase();
            text.starts_with("plugin.") || text.starts_with("plugin:")
        }
        Value::Array(items) => items.iter().any(names_plugin),
        Value::Object(fields) => fields.values().any(names_plugin),
        _ => false,
    }
}

fn commands(app: &VectorcraftApp, p: &Value) -> Value {
    let filter = p.get("filter").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let limit = usize::try_from(p.get("limit").and_then(Value::as_u64).unwrap_or(60).clamp(1, MAX_PAGE)).unwrap_or(usize::MAX);
    let text = |v: &Value| v.as_str().unwrap_or("").to_lowercase();
    let all = crate::control::all_commands(app);
    let matching: Vec<&Value> = all
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|c| !refused(&text(&c["id"])))
                .filter(|c| filter.is_empty() || text(&c["id"]).contains(&filter) || text(&c["label"]).contains(&filter))
                .collect()
        })
        .unwrap_or_default();
    let listed: Vec<Value> =
        matching.iter().take(limit).map(|c| json!({ "id": c["id"], "label": c["label"], "params": c["params"], "enabled": c["enabled"] })).collect();
    json!({ "count": matching.len(), "returned": listed.len(), "commands": listed })
}

/// The part of the document the window shows, as an upright rectangle around it (a turned view
/// shows a turned rectangle); `None` before the canvas is laid out.
fn shown_region(app: &VectorcraftApp) -> Option<Rect> {
    let frame = app.screen_frame()?;
    let (w, h) = frame.size;
    Some(Rect::from_points(frame.at(0.0, 0.0), frame.at(w, h)).union_pt(frame.at(w, 0.0)).union_pt(frame.at(0.0, h)))
}

fn capture(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let mode = match p.get("mode").and_then(Value::as_str).unwrap_or("current") {
        mode @ ("current" | "whole" | "selection") => mode,
        other => return Err(format!("capture-view mode must be `current`, `whole` or `selection`, not `{other}`")),
    };
    let long_edge = p.get("longEdgePx").and_then(Value::as_f64).unwrap_or(DEFAULT_LONG_EDGE).clamp(256.0, 8192.0);
    let state = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Vector")?;
    let (document, region) = if mode == "selection" {
        // The selected objects alone, in the layers and groups that hold them, cropped to what
        // they draw (strokes and effects included): the document File › Export Selection writes.
        if state.selection.objects.is_empty() {
            return Err("NOTHING_SELECTED: nothing is selected in PAULGA Vector".into());
        }
        let (document, crop) = vectorcraft_engine::cmd::fileio::selection_doc(state, "capture-view", "png")
            .map_err(|_| "NOTHING_SELECTED: nothing selected in PAULGA Vector draws anything")?;
        (std::sync::Arc::new(document), Some(crop))
    } else {
        let document = state.doc.clone();
        // Before the window has shown the document there is no view to capture: its artboard stands in.
        let artboard = app.view().and_then(|v| document.artboards.get(v.artboard)).or(document.artboards.first()).map(|a| a.rect);
        let region = if mode == "whole" { app.content_bounds() } else { shown_region(app).or(artboard) };
        (document, region)
    };
    let region = region.filter(|r| r.width() > 0.0 && r.height() > 0.0).ok_or("NOTHING_TO_CAPTURE: the document has no artboard and no artwork")?;
    let scale = long_edge / region.width().max(region.height());
    vectorcraft_render::raster_size(region, scale)?;
    // Drawn as a PNG export draws it, so the picture is what an export would give: on white, or
    // for the selection alone on nothing, so only the objects come back where they were.
    let background = (mode != "selection").then_some([255; 3]);
    let options = RasterExportOptions { background, ..Default::default() }.render_options(RasterFormat::Png);
    let image = app.canvas.renderer.render_region_with(&document, region, scale, &options);
    let png = image.to_png()?;
    Ok(json!({
        "image": vectorcraft_format::base64_encode(&png),
        "mimeType": "image/png",
        "width": image.width,
        "height": image.height,
        "mode": mode,
        "region": [region.x0, region.y0, region.width(), region.height()],
        "scale": scale,
    }))
}

fn run_checked(app: &mut VectorcraftApp, id: &str, params: Value) -> Result<Value, String> {
    if let Some(why) = refusal(id, &params, 0) {
        return Err(format!("COMMAND_REFUSED: {why}"));
    }
    crate::menus::check_params(&app.session, id, &params)?;
    let result = app.run(id, params)?;
    Ok(json!({ "command": id, "result": result }))
}

fn run_command(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let id = p
        .get("command")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .ok_or("run-command needs `command`")?;
    let params = match p.get("params") {
        None | Some(Value::Null) => json!({}),
        Some(params) if params.is_object() => params.clone(),
        Some(_) => return Err("run-command `params` must be an object".into()),
    };
    run_checked(app, id, params)
}

fn inspect_document(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    if app.session.active().is_none() {
        return Err("NO_DOCUMENT: no document is open in PAULGA Vector".into());
    }
    let depth = p.get("depth").and_then(Value::as_u64).unwrap_or(2).clamp(0, 16);
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    app.run("document.inspect", json!({ "depth": depth, "limit": limit }))
}

fn query_objects(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    if app.session.active().is_none() {
        return Err("NO_DOCUMENT: no document is open in PAULGA Vector".into());
    }
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let mut query = json!({ "depth": 1, "limit": limit });
    if let Some(ids) = p.get("ids").filter(|v| v.is_array()) {
        query["ids"] = ids.clone();
    }
    app.run("document.inspect", query)
}

fn select_tool(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    if p.get("clear").and_then(Value::as_bool) == Some(true) {
        return run_checked(app, "select.none", json!({}));
    }
    if p.get("all").and_then(Value::as_bool) == Some(true) {
        return run_checked(app, "select.all", json!({}));
    }
    if let Some(ids) = p.get("ids").filter(|v| v.is_array()) {
        return run_checked(app, "select.set", json!({ "ids": ids }));
    }
    Err("select needs `ids`, `all: true`, or `clear: true`".into())
}

/// The file a tool needs: its `path`, which may not be left out. Without one these commands ask
/// for a file in a dialog, and nobody Studio works for is there to answer it.
fn needs_path<'a>(p: &'a Value, tool: &str) -> Result<&'a str, String> {
    p.get("path").and_then(Value::as_str).filter(|path| !path.trim().is_empty()).ok_or_else(|| format!("{tool} needs `path`"))
}

fn open_document(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    needs_path(p, "open-document")?;
    run_checked(app, "file.open", p.clone())
}

/// The file extensions whose files are this program's own documents.
const OWN_EXTENSIONS: [&str; 2] = ["vectorcraft", "vctemplate"];

/// Saves the document in its own format, or onto the file it was opened from; any other format is
/// an export, which leaves the document where it is. The file is written before this answers.
fn save_document(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let own = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Vector")?.path.clone();
    let path = p.get("path").and_then(Value::as_str).filter(|path| !path.trim().is_empty());
    let format = p.get("format").and_then(Value::as_str).filter(|format| !format.trim().is_empty());
    let Some(target) = path.or(own.as_deref()) else {
        return Err("save-document needs `path`: this document has not been saved yet".into());
    };
    let extension = std::path::Path::new(target).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let saves = match format {
        Some(format) => OWN_EXTENSIONS.contains(&format) || format == "template",
        None => extension.is_empty() || OWN_EXTENSIONS.contains(&extension.as_str()) || own.as_deref() == Some(target),
    };
    let target = target.to_owned();
    crate::background::in_foreground(app, |app| {
        if saves {
            return run_checked(app, "file.save", p.clone());
        }
        crate::menus::check_params(&app.session, "document.export", p)?;
        crate::io::export(app, format, Some(target), p)
    })
}

/// Runs `edits` as one undo step named `label`; an error takes back what they had changed.
fn one_step(app: &mut VectorcraftApp, label: &str, edits: impl FnOnce(&mut VectorcraftApp) -> Result<Value, String>) -> Result<Value, String> {
    app.run("edit.undoGroup.begin", json!({ "label": label }))?;
    let result = edits(app);
    let ended = app.run("edit.undoGroup.end", json!({ "cancel": result.is_err() }));
    let result = result?;
    ended?;
    Ok(result)
}

/// `file.place` puts a file at its own size around a centre; this puts it with its top-left at
/// `x`, `y` and at `width` and `height`. One of the two keeps the picture's proportions.
fn place_image(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    needs_path(p, "place-image")?;
    let number = |key: &str| p.get(key).and_then(Value::as_f64);
    let (x, y, width, height) = (number("x"), number("y"), number("width"), number("height"));
    if [width, height].into_iter().flatten().any(|size| size <= 0.0) {
        return Err("place-image `width` and `height` must be more than 0".into());
    }
    let mut place = p.as_object().cloned().unwrap_or_default();
    for key in ["x", "y", "width", "height"] {
        place.remove(key);
    }
    // Its import options are not asked for either.
    place.entry("showImportOptions").or_insert(json!(false));
    if [x, y, width, height].iter().all(Option::is_none) {
        return run_checked(app, "file.place", Value::Object(place));
    }
    one_step(app, "Place", |app| {
        let mut placed = run_checked(app, "file.place", Value::Object(place))?;
        let ids = placed["result"]["ids"].clone();
        let bounds = |app: &mut VectorcraftApp| -> Result<[f64; 4], String> {
            app.run("select.set", json!({ "ids": ids }))?;
            let found = app.run("document.inspect", json!({ "limit": 0, "depth": 0 }))?;
            let edge = |key: &str| found["selectionBounds"][key].as_f64().ok_or("place-image could not measure what it placed");
            Ok([edge("x")?, edge("y")?, edge("width")?, edge("height")?])
        };
        let [left, top, w, h] = bounds(app)?;
        let (sx, sy) = match (width, height) {
            (Some(width), Some(height)) => (width / w, height / h),
            (Some(width), None) => (width / w, width / w),
            (None, Some(height)) => (height / h, height / h),
            (None, None) => (1.0, 1.0),
        };
        if !(sx.is_finite() && sy.is_finite()) {
            return Err("place-image could not measure what it placed".into());
        }
        if sx != 1.0 || sy != 1.0 {
            app.run("object.scale", json!({ "ids": ids, "sx": sx * 100.0, "sy": sy * 100.0, "origin": [left, top] }))?;
        }
        let [left, top, ..] = bounds(app)?;
        let (dx, dy) = (x.map_or(0.0, |x| x - left), y.map_or(0.0, |y| y - top));
        if dx != 0.0 || dy != 0.0 {
            app.run("object.move", json!({ "ids": ids, "dx": dx, "dy": dy }))?;
        }
        let [left, top, w, h] = bounds(app)?;
        placed["bounds"] = json!([left, top, w, h]);
        Ok(placed)
    })
}

/// Moves `params[from]` to `params[to]`, unless the command's own name was given too.
fn rename_param(params: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(value) = params.remove(from) {
        params.entry(to).or_insert(value);
    }
}

/// `create-shape` names every shape by its box or its centre; the commands each have their own
/// names, which are taken as they are when given.
fn create_shape(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("rectangle").to_ascii_lowercase();
    let mut params = p.as_object().cloned().unwrap_or_default();
    params.remove("kind");
    let command = match kind.as_str() {
        "rectangle" | "rect" | "square" => "shape.rectangle",
        "ellipse" | "circle" => {
            // A circle by its centre and radius.
            if let Some(r) = params.get("radius").and_then(Value::as_f64) {
                params.remove("radius");
                for (at, size) in [("x", "width"), ("y", "height")] {
                    if !params.contains_key(size) {
                        let centre = params.get(at).and_then(Value::as_f64).unwrap_or(0.0);
                        params.insert(at.into(), json!(centre - r));
                        params.insert(size.into(), json!(r * 2.0));
                    }
                }
            }
            "shape.ellipse"
        }
        "polygon" | "star" => {
            // In a box, its centre and the radius that fits; else `x`, `y` is the centre.
            let (w, h) = (params.remove("width").and_then(|v| v.as_f64()), params.remove("height").and_then(|v| v.as_f64()));
            if let Some((w, h)) = w.or(h).map(|size| (w.unwrap_or(size), h.unwrap_or(size))) {
                for (at, size) in [("x", w), ("y", h)] {
                    if let Some(edge) = params.get(at).and_then(Value::as_f64) {
                        params.insert(at.into(), json!(edge + size / 2.0));
                    }
                }
                params.entry("radius").or_insert(json!(w.min(h) / 2.0));
            }
            rename_param(&mut params, "x", "cx");
            rename_param(&mut params, "y", "cy");
            if kind == "star" {
                rename_param(&mut params, "radius", "radius1");
                rename_param(&mut params, "sides", "points");
                "shape.star"
            } else {
                "shape.polygon"
            }
        }
        "line" => {
            // `width` and `height` are how far it runs from `x`, `y`.
            for (at, size, from, to) in [("x", "width", "x1", "x2"), ("y", "height", "y1", "y2")] {
                let length = params.remove(size).and_then(|v| v.as_f64());
                rename_param(&mut params, at, from);
                if let (None, Some(length), Some(start)) = (params.get(to), length, params.get(from).and_then(Value::as_f64)) {
                    params.insert(to.into(), json!(start + length));
                } else if !params.contains_key(to)
                    && let Some(start) = params.get(from).cloned()
                {
                    params.insert(to.into(), start);
                }
            }
            "shape.line"
        }
        other => return Err(format!("create-shape `kind` must be rectangle, ellipse, polygon, star or line, not `{other}`")),
    };
    run_checked(app, command, Value::Object(params))
}

/// `create-path` takes `points` as `[x, y]` or `{x, y}`; `path.create` takes anchors.
fn create_path(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let mut params = p.as_object().cloned().unwrap_or_default();
    if let Some(points) = params.remove("points") {
        let points = points.as_array().ok_or("create-path `points` must be a list of [x, y]")?;
        let anchors: Vec<Value> = points
            .iter()
            .map(|point| match point {
                Value::Array(at) if at.len() == 2 && at.iter().all(Value::is_number) => Ok(json!({ "x": at[0], "y": at[1] })),
                Value::Object(_) => Ok(point.clone()),
                _ => Err(format!("create-path `points` must be a list of [x, y], not {point}")),
            })
            .collect::<Result<_, String>>()?;
        if !params.contains_key("d") {
            params.entry("anchors").or_insert(Value::Array(anchors));
        }
    }
    run_checked(app, "path.create", Value::Object(params))
}

fn create_text(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let mut params = p.as_object().cloned().unwrap_or_default();
    rename_param(&mut params, "fontSize", "size");
    rename_param(&mut params, "fontFamily", "font");
    run_checked(app, "text.create", Value::Object(params))
}

/// Selects the objects `ids` names, when it names any.
fn select_given(app: &mut VectorcraftApp, p: &Value) -> Result<(), String> {
    match p.get("ids").filter(|v| v.is_array()) {
        Some(ids) => app.run("select.set", json!({ "ids": ids })).map(drop),
        None => Ok(()),
    }
}

fn set_style(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let given = |key: &str| p.get(key).filter(|v| !v.is_null());
    if ["fill", "stroke", "strokeWidth"].iter().all(|key| given(key).is_none()) {
        return Err("set-style needs at least one of `fill`, `stroke`, or `strokeWidth`".into());
    }
    one_step(app, "Set Style", |app| {
        select_given(app, p)?;
        let mut applied = Vec::new();
        for (key, command) in [("fill", "paint.setFill"), ("stroke", "paint.setStroke")] {
            if let Some(paint) = given(key) {
                let params = if paint.as_str() == Some("none") { json!({ "none": true }) } else { json!({ "color": paint }) };
                run_checked(app, command, params)?;
                applied.push(key);
            }
        }
        if let Some(width) = given("strokeWidth") {
            run_checked(app, "stroke.set", json!({ "weight": width }))?;
            applied.push("strokeWidth");
        }
        Ok(json!({ "applied": applied }))
    })
}

fn transform_objects(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let number = |key: &str| p.get(key).and_then(Value::as_f64);
    let (dx, dy, angle) = (number("dx"), number("dy"), number("angle"));
    let (sx, sy) = (number("scaleX"), number("scaleY"));
    if [dx, dy, angle, sx, sy].iter().all(Option::is_none) {
        return Err("transform-objects needs `dx`/`dy`, `scaleX`/`scaleY`, or `angle`".into());
    }
    one_step(app, "Transform", |app| {
        select_given(app, p)?;
        let mut applied = Vec::new();
        if dx.is_some() || dy.is_some() {
            run_checked(app, "object.move", json!({ "dx": dx.unwrap_or(0.0), "dy": dy.unwrap_or(0.0) }))?;
            applied.push("move");
        }
        // Factors here, percent there. One factor scales both ways.
        if let Some(both) = sx.or(sy) {
            run_checked(app, "object.scale", json!({ "sx": sx.unwrap_or(both) * 100.0, "sy": sy.unwrap_or(both) * 100.0 }))?;
            applied.push("scale");
        }
        if let Some(angle) = angle {
            run_checked(app, "object.rotate", json!({ "angle": angle }))?;
            applied.push("rotate");
        }
        Ok(json!({ "applied": applied }))
    })
}

fn delete_objects(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let ids = p.get("ids").filter(|v| v.is_array());
    run_checked(app, "edit.clear", ids.map_or_else(|| json!({}), |ids| json!({ "ids": ids })))
}

fn execute_script(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let code = p
        .get("code")
        .or_else(|| p.get("script"))
        .or_else(|| p.get("source"))
        .and_then(Value::as_str)
        .filter(|c| !c.trim().is_empty())
        .ok_or("execute-script needs `code`")?;
    if code.chars().count() > MAX_SCRIPT_CHARS {
        return Err(format!("SCRIPT_TOO_LONG: a script is at most {MAX_SCRIPT_CHARS} characters"));
    }
    let mut run = json!({ "source": code, "name": "studio-script" });
    if let Some(args) = p.get("args").filter(|v| v.is_object()) {
        run["args"] = args.clone();
    }
    app.run("script.run", run)
}

fn undo(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let count = p.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 1000);
    let mut undone = Vec::new();
    for _ in 0..count {
        match app.run("edit.undo", json!({})) {
            Ok(step) => undone.push(step),
            // Nothing was undone at all: that is the answer. Fewer steps than asked: say how many.
            Err(error) if undone.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    Ok(json!({ "undone": undone.len(), "steps": undone }))
}

fn redo(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let count = p.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 1000);
    let mut redone = Vec::new();
    for _ in 0..count {
        match app.run("edit.redo", json!({})) {
            Ok(step) => redone.push(step),
            Err(error) if redone.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    Ok(json!({ "redone": redone.len(), "steps": redone }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::Link;
    use vectorcraft_engine::Session;

    fn app() -> VectorcraftApp {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({ "width": 400, "height": 200 })).unwrap();
        app
    }

    /// An app that writes real files as the desktop's does, on the background thread where it can.
    fn writing_app() -> VectorcraftApp {
        let write = |path: &str, bytes: &[u8]| std::fs::write(path, bytes).map_err(|e| e.to_string());
        let services = crate::Services {
            write: Some(Box::new(write)),
            write_new: Some(crate::testing::new_file_writer()),
            write_shared: Some(std::sync::Arc::new(write) as crate::background::SharedWriteFn),
            exists: Some(std::sync::Arc::new(|path: &str| std::path::Path::new(path).exists())),
            read: Some(Box::new(|path: &str| std::fs::read(path).map_err(|e| e.to_string()))),
            ..Default::default()
        };
        VectorcraftApp::new(Session::new(), services)
    }

    fn tool(app: &mut VectorcraftApp, name: &str, parameters: Value) -> Result<Value, String> {
        call(app, &json!({ "name": name, "parameters": parameters }))
    }

    fn rectangle() -> Value {
        json!({ "command": "shape.rectangle", "params": { "x": 10, "y": 10, "width": 80, "height": 40 } })
    }

    fn objects(app: &mut VectorcraftApp) -> u64 {
        tool(app, "get-context", json!({})).unwrap()["document"]["objects"].as_u64().unwrap()
    }

    #[test]
    fn every_listed_tool_is_one_the_dispatcher_runs() {
        let listed: Vec<String> =
            capabilities()["operations"].as_array().unwrap().iter().map(|o| o["toolName"].as_str().unwrap().to_string()).collect();
        assert_eq!(listed.len(), TOOLS.len());
        let mut app = app();
        for name in &listed {
            let error = tool(&mut app, name, json!({})).err().unwrap_or_default();
            assert!(!error.starts_with("UNSUPPORTED_TOOL"), "{name}: {error}");
        }
        assert!(tool(&mut app, "execute-script", json!({})).unwrap_err().starts_with("SCRIPT_AUTHORIZATION_REQUIRED"));
        assert!(tool(&mut app, "execute-python", json!({})).unwrap_err().starts_with("UNSUPPORTED_TOOL"));
    }

    /// The bounds `[x, y, width, height]` of object `id`, as the document reads back.
    fn bounds(app: &mut VectorcraftApp, id: &Value) -> Vec<f64> {
        app.run("select.set", json!({ "ids": [id] })).unwrap();
        let found = app.run("document.inspect", json!({ "limit": 0, "depth": 0 })).unwrap();
        ["x", "y", "width", "height"].iter().map(|key| found["selectionBounds"][key].as_f64().unwrap()).collect()
    }

    fn near(got: &[f64], want: [f64; 4]) {
        assert!(got.len() == 4 && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01), "{got:?} is not {want:?}");
    }

    #[test]
    fn the_drawing_tools_take_the_parameters_they_list() {
        let mut app = app();
        tool(&mut app, "set-style", json!({ "fill": "none", "stroke": "none" })).unwrap();
        for (shape, want) in [
            (json!({ "kind": "rectangle", "x": 10, "y": 20, "width": 80, "height": 40 }), [10.0, 20.0, 80.0, 40.0]),
            (json!({ "x": 10, "y": 20, "width": 80, "height": 40, "radius": 5 }), [10.0, 20.0, 80.0, 40.0]),
            (json!({ "kind": "ellipse", "x": 10, "y": 20, "width": 80, "height": 40 }), [10.0, 20.0, 80.0, 40.0]),
            (json!({ "kind": "circle", "x": 100, "y": 100, "radius": 30 }), [70.0, 70.0, 60.0, 60.0]),
            (json!({ "kind": "polygon", "x": 100, "y": 100, "radius": 40, "sides": 4 }), [60.0, 60.0, 80.0, 80.0]),
            (json!({ "kind": "polygon", "x": 60, "y": 60, "width": 80, "height": 80, "sides": 4 }), [60.0, 60.0, 80.0, 80.0]),
            (json!({ "kind": "star", "x": 100, "y": 100, "radius": 40, "sides": 4 }), [60.0, 60.0, 80.0, 80.0]),
            (json!({ "kind": "line", "x": 10, "y": 20, "width": 50, "height": 30 }), [10.0, 20.0, 50.0, 30.0]),
        ] {
            let id = tool(&mut app, "create-shape", shape.clone()).unwrap_or_else(|e| panic!("{shape}: {e}"))["result"]["id"].clone();
            near(&bounds(&mut app, &id), want);
        }
        assert!(tool(&mut app, "create-shape", json!({ "kind": "banana", "x": 0, "y": 0 })).is_err());

        let id = tool(&mut app, "create-path", json!({ "points": [[0, 0], [30, 0], [30, 50]], "closed": true })).unwrap()["result"]["id"].clone();
        near(&bounds(&mut app, &id), [0.0, 0.0, 30.0, 50.0]);
        assert!(tool(&mut app, "create-path", json!({ "points": ["a"] })).is_err());
        tool(&mut app, "create-path", json!({ "d": "M0 0L10 10" })).unwrap();

        let id = tool(&mut app, "create-text", json!({ "text": "A", "x": 20, "y": 60, "fontSize": 36 })).unwrap()["result"]["id"].clone();
        let node = app.run("document.inspect", json!({ "ids": [id], "depth": 0 })).unwrap()["nodes"][0].to_string();
        assert!(node.contains("36"), "{node}");
    }

    #[test]
    fn objects_move_scale_turn_and_go_each_as_one_undo_step() {
        let mut app = app();
        let id = tool(&mut app, "create-shape", json!({ "x": 10, "y": 10, "width": 80, "height": 40 })).unwrap()["result"]["id"].clone();
        tool(&mut app, "set-style", json!({ "ids": [id], "fill": "#ff0000", "stroke": "none" })).unwrap();
        tool(&mut app, "select", json!({ "clear": true })).unwrap();

        tool(&mut app, "transform-objects", json!({ "ids": [id], "dx": 5, "dy": 6, "scaleX": 2 })).unwrap();
        // Moved, then twice the size about its centre.
        near(&bounds(&mut app, &id), [-25.0, -4.0, 160.0, 80.0]);
        tool(&mut app, "undo", json!({})).unwrap();
        near(&bounds(&mut app, &id), [10.0, 10.0, 80.0, 40.0]);
        tool(&mut app, "transform-objects", json!({ "ids": [id], "angle": 90 })).unwrap();
        near(&bounds(&mut app, &id), [30.0, -10.0, 40.0, 80.0]);
        tool(&mut app, "undo", json!({})).unwrap();

        tool(&mut app, "set-style", json!({ "ids": [id], "stroke": "#0000ff", "strokeWidth": 7 })).unwrap();
        let node = app.run("document.inspect", json!({ "ids": [id], "depth": 0 })).unwrap()["nodes"][0].to_string();
        assert!(node.contains("7"), "{node}");
        assert!(tool(&mut app, "set-style", json!({ "ids": [id] })).is_err());

        let before = objects(&mut app);
        tool(&mut app, "delete-objects", json!({ "ids": [id] })).unwrap();
        assert_eq!(objects(&mut app), before - 1);
        tool(&mut app, "undo", json!({})).unwrap();
        assert_eq!(objects(&mut app), before);
    }

    #[test]
    fn saving_writes_the_document_and_any_other_format_is_an_export() {
        let mut app = writing_app();
        app.run("file.new", json!({ "width": 400, "height": 200 })).unwrap();
        app.run("shape.rectangle", json!({ "x": 10, "y": 10, "width": 80, "height": 40 })).unwrap();
        // Never saved, and no path: a save panel would wait for someone.
        assert!(tool(&mut app, "save-document", json!({})).unwrap_err().contains("path"));
        assert!(tool(&mut app, "open-document", json!({})).unwrap_err().contains("path"));
        assert!(tool(&mut app, "place-image", json!({})).unwrap_err().contains("path"));

        let dir = std::env::temp_dir().join(format!("paulga-vector-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let (native, png, svg) = (file("a.vectorcraft"), file("a.png"), file("b.svg"));
        tool(&mut app, "save-document", json!({ "path": native })).unwrap();
        tool(&mut app, "save-document", json!({ "path": png })).unwrap();
        tool(&mut app, "save-document", json!({ "path": svg, "format": "svg" })).unwrap();
        for path in [&native, &png, &svg] {
            assert!(std::fs::metadata(path).unwrap().len() > 0, "{path}");
        }
        assert_eq!(app.session.active().unwrap().path.as_deref(), Some(native.as_str()), "an export leaves the document where it is");

        // Placed where and as large as asked, as one undo step.
        let before = objects(&mut app);
        let placed = tool(&mut app, "place-image", json!({ "path": png, "x": 30, "y": 40, "width": 60 })).unwrap();
        let at: Vec<f64> = placed["bounds"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!((at[0] - 30.0).abs() < 0.01 && (at[1] - 40.0).abs() < 0.01 && (at[2] - 60.0).abs() < 0.01, "{at:?}");
        tool(&mut app, "undo", json!({})).unwrap();
        assert_eq!(objects(&mut app), before);

        tool(&mut app, "open-document", json!({ "path": svg })).unwrap();
        assert_eq!(app.session.documents().len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The parameters the tests above leave out, each with something it changes: a tool hands its
    /// parameters to a command, and a name the command does not know is refused or does nothing.
    #[test]
    fn the_document_layer_and_file_tools_take_the_parameters_they_list() {
        let mut app = writing_app();
        tool(&mut app, "new-document", json!({ "width": 300, "height": 150, "name": "Plan" })).unwrap();
        let context = tool(&mut app, "get-context", json!({})).unwrap();
        assert!(context["document"]["name"].as_str().unwrap().contains("Plan"), "{context}");
        let artboard = tool(&mut app, "capture-view", json!({ "mode": "whole", "longEdgePx": 600 })).unwrap();
        assert_eq!((artboard["width"].as_u64(), artboard["height"].as_u64()), (Some(600), Some(300)));

        tool(&mut app, "create-layer", json!({ "name": "Walls", "color": "#ff0000" })).unwrap();
        let bucket = |app: &mut VectorcraftApp| {
            let listed = tool(app, "query-buckets", json!({})).unwrap();
            listed["buckets"].as_array().unwrap().iter().find(|b| b["name"] == "Walls").cloned().unwrap()
        };
        assert_eq!(bucket(&mut app)["color"], "#ff0000");
        for (states, shown) in [(json!({ "states": [{ "name": "Walls", "visible": false }] }), false), (json!({ "showAll": true }), true)] {
            tool(&mut app, "apply-layer-visibility", states).unwrap();
            assert_eq!(bucket(&mut app)["visible"], shown);
        }

        let before = objects(&mut app);
        let batch =
            json!({ "commands": [rectangle(), rectangle(), { "command": "shape.ellipse", "params": { "x": 0, "y": 0, "width": 9, "height": 9 } }] });
        tool(&mut app, "run-batch", batch).unwrap();
        assert_eq!(objects(&mut app), before + 3);
        tool(&mut app, "undo", json!({ "count": 1 })).unwrap();
        assert_eq!(objects(&mut app), before);
        tool(&mut app, "redo", json!({ "count": 1 })).unwrap();
        assert_eq!(objects(&mut app), before + 3);

        tool(&mut app, "select", json!({ "all": true })).unwrap();
        let ids = tool(&mut app, "get-selection", json!({})).unwrap()["selectedIds"].clone();
        assert_eq!(ids.as_array().unwrap().len(), 3);
        tool(&mut app, "select", json!({ "ids": [ids[0]] })).unwrap();
        let found = tool(&mut app, "query-objects", json!({ "ids": ids, "limit": 2 })).unwrap();
        assert_eq!(found["nodes"].as_array().unwrap().len(), 2, "{found}");
        tool(&mut app, "inspect-document", json!({ "depth": 1, "limit": 5 })).unwrap();

        let written = tool(&mut app, "create-text", json!({ "text": "A", "x": 20, "y": 60, "fontFamily": "No Such Family" }));
        let named = written.map_or_else(|e| e, |made| app.run("document.node", json!({ "id": made["result"]["id"] })).unwrap().to_string());
        assert!(named.contains("No Such Family"), "the family reaches the command: {named}");

        let dir = std::env::temp_dir().join(format!("paulga-vector-params-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let (png, bundle) = (file("a.png"), file("a.json"));
        tool(&mut app, "save-document", json!({ "path": png, "format": "png" })).unwrap();
        tool(&mut app, "place-image", json!({ "path": png, "link": true })).unwrap();
        let placed = tool(&mut app, "place-image", json!({ "path": png, "x": 5, "y": 6, "width": 40, "height": 30, "link": true })).unwrap();
        let at: Vec<f64> = placed["bounds"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        near(&at, [5.0, 6.0, 40.0, 30.0]);
        let exported = tool(&mut app, "export-selected-mesh", json!({ "ids": [ids[0]], "bundleFilePath": bundle })).unwrap();
        assert_eq!(exported["exportedCount"], 1);
        for from in [json!({ "bundleFilePath": bundle }), json!({ "bundleFilePaths": [bundle] })] {
            assert_eq!(tool(&mut app, "import-mesh-bundle", from).unwrap()["importedCount"], 1);
        }
        std::fs::remove_dir_all(&dir).unwrap();

        // What `execute-script` hands to `script.run`.
        let run = json!({ "source": "vc.log(vc.args.n)", "name": "studio-script", "args": { "n": 7 } });
        crate::menus::check_params(&app.session, "script.run", &run).unwrap();
    }

    /// With `--automation-read-root` and `--automation-write-root` in force, a bundle is read and
    /// written only inside them, as every other file automation names.
    #[test]
    fn a_bundle_file_keeps_to_the_automation_roots() {
        use vectorcraft_engine::file_access::{AutomationRoots, confine};
        let base = std::env::temp_dir().join(format!("paulga-vector-roots-{}", std::process::id()));
        for folder in ["in", "out", "outside"] {
            std::fs::create_dir_all(base.join(folder)).unwrap();
        }
        let file = |folder: &str| base.join(folder).join("a.json").to_string_lossy().into_owned();
        let roots = AutomationRoots::new(&[&base.join("in")], &[&base.join("out")]).unwrap().unwrap();
        let mut app = app();
        tool(&mut app, "run-command", rectangle()).unwrap();
        let before = objects(&mut app);
        let export =
            |app: &mut VectorcraftApp, folder: &str| tool(app, "export-selected-mesh", json!({ "scope": "all", "bundleFilePath": file(folder) }));
        let import = |app: &mut VectorcraftApp, folder: &str| tool(app, "import-mesh-bundle", json!({ "bundleFilePath": file(folder) }));
        confine(Some(&roots), || {
            export(&mut app, "out").unwrap();
            assert!(export(&mut app, "outside").is_err());
        });
        assert!(!std::path::Path::new(&file("outside")).exists(), "nothing was written outside the write root");
        for folder in ["in", "outside"] {
            std::fs::copy(file("out"), file(folder)).unwrap();
        }
        confine(Some(&roots), || {
            assert!(import(&mut app, "outside").is_err());
            assert_eq!(objects(&mut app), before);
            import(&mut app, "in").unwrap();
        });
        assert!(objects(&mut app) > before);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn mesh_bundle_round_trips_vector_paths_and_cad_curves() {
        let mut src = app();
        tool(&mut src, "run-command", rectangle()).unwrap();
        let exported = tool(&mut src, "export-selected-mesh", json!({ "scope": "all" })).unwrap();
        assert!(exported["exportedCount"].as_u64().unwrap() >= 1);
        let bundle = exported["bundle"].clone();
        assert!(!bundle["curves"].as_array().unwrap().is_empty());

        let mut dst = app();
        let before = objects(&mut dst);
        let imported = tool(&mut dst, "import-mesh-bundle", json!({ "bundle": bundle })).unwrap();
        assert!(imported["importedCount"].as_u64().unwrap() >= 1);
        assert!(objects(&mut dst) > before);
    }

    // Studio's agent transfer compares these counts with the ids it asked for: a group of two
    // rectangles answered "2" (its curves), and the receiver said neither how many it was given
    // nor what it left out.
    #[test]
    fn mesh_exchange_counts_objects_not_curves_and_what_was_left_out() {
        let mut src = app();
        tool(&mut src, "run-command", rectangle()).unwrap();
        tool(&mut src, "run-command", json!({ "command": "shape.rectangle", "params": { "x": 200, "y": 10, "width": 30, "height": 30 } })).unwrap();
        tool(&mut src, "run-command", json!({ "command": "select.all", "params": {} })).unwrap();
        let group = tool(&mut src, "run-command", json!({ "command": "object.group", "params": {} })).unwrap()["result"]["id"].clone();
        let text =
            tool(&mut src, "run-command", json!({ "command": "text.create", "params": { "x": 20, "y": 120, "text": "A" } })).unwrap()["result"]["id"]
                .clone();
        assert!(group.is_u64() && text.is_u64(), "{group} {text}");
        let exported = tool(&mut src, "export-selected-mesh", json!({ "scope": "selection-only", "ids": [group, text, "999999"] })).unwrap();
        assert_eq!(exported["selectedCount"], 2, "the group and the text, not the group's two curves");
        assert_eq!(exported["exportedCount"], 1);
        assert_eq!(exported["missingIdCount"], 1);
        assert_eq!(exported["skipped"]["count"], 1, "the text gives no curve");
        assert_eq!(exported["stats"]["curveCount"], 2);

        let mut dst = app();
        let triangles: Vec<u32> = (0..5_001u32).flat_map(|_| [0, 1, 2]).collect();
        let bundle = json!({
            "schemaVersion": "3.1", "units": "mm",
            "curves": [{ "points": [0,0,0, 10,0,0] }, { "points": [5,5,0] }],
            "meshes": [{ "vertices": [0,0,0, 10,0,0, 10,10,0], "faces": triangles }],
            "points": [{ "position": { "x": 0, "y": 0 } }],
        });
        let imported = tool(&mut dst, "import-mesh-bundle", json!({ "bundle": bundle })).unwrap();
        assert_eq!(imported["sourceCount"], 4);
        assert_eq!(imported["importedCount"], 2);
        assert_eq!(imported["skipped"]["byReason"], json!({ "unsupported": 1, "empty": 1 }));
        assert_eq!(imported["skipped"]["piecesByReason"], json!({ "limit": 1 }));
    }

    #[test]
    fn a_command_studio_runs_draws_and_undoes_like_one_the_person_chose() {
        let mut app = app();
        let before = objects(&mut app);
        let drawn = tool(&mut app, "run-command", rectangle()).unwrap();
        assert_eq!(drawn["command"], "shape.rectangle");
        assert!(drawn["result"]["id"].is_u64());
        assert!(objects(&mut app) > before);
        assert_eq!(tool(&mut app, "undo", json!({})).unwrap()["undone"], 1);
        assert_eq!(objects(&mut app), before);
        assert!(
            tool(&mut app, "run-command", json!({ "command": "shape.rectangle", "params": { "nonsense": 1 } })).is_err(),
            "an unknown key is an error"
        );
    }

    #[test]
    fn run_command_refuses_scripts_actions_plug_ins_and_quitting_however_they_are_reached() {
        let mut app = app();
        let before = objects(&mut app);
        let source = json!({ "source": "vc.run('shape.rectangle', {x: 0, y: 0, width: 5, height: 5})" });
        let refused = [
            ("script.run", source.clone()),
            ("SCRIPT.RUN", source.clone()),
            ("ui.runScript", source.clone()),
            ("ui.runInstalledScript", json!({})),
            ("plugin.install", json!({ "path": "x.wasm" })),
            ("ui.installPlugin", json!({})),
            ("plugin.run", json!({ "id": "x" })),
            ("plugin.someone.command", json!({})),
            ("action.batch", json!({})),
            ("ui.action.play", json!({})),
            ("ui.actionSet.load", json!({})),
            ("actionStudio.play", json!({ "id": 1 })),
            ("ui.actionStudio.replay", json!({})),
            ("window.pluginPanel", json!({ "id": "someone.palette" })),
            ("window.panel", json!({ "panel": "plugin:someone.palette" })),
            ("app.quit", json!({})),
            ("studio.disconnect", json!({})),
            // A refused command inside a batch, and a plug-in's effect by its name.
            ("command.batch", json!({ "commands": [rectangle(), { "command": "script.run", "params": source }] })),
            ("effect.apply", json!({ "effect": "plugin.someone.glow", "params": {} })),
        ];
        for (command, params) in refused {
            let error = tool(&mut app, "run-command", json!({ "command": command, "params": params })).unwrap_err();
            assert!(error.starts_with("COMMAND_REFUSED"), "{command}: {error}");
        }
        assert_eq!(objects(&mut app), before, "nothing ran");
        assert!(!app.session.script_running());
        let listed = tool(&mut app, "list-commands", json!({ "filter": "script", "limit": 1000 })).unwrap();
        assert!(listed["commands"].as_array().unwrap().iter().all(|c| c["id"] != "script.run" && c["id"] != "ui.runScript"));
        // A batch of ordinary commands still runs, as one undo step.
        tool(&mut app, "run-command", json!({ "command": "command.batch", "params": { "commands": [rectangle(), rectangle()] } })).unwrap();
        assert_eq!(objects(&mut app), before + 2);
        tool(&mut app, "undo", json!({})).unwrap();
        assert_eq!(objects(&mut app), before);
    }

    /// The interface's own commands (opening and saving files) come last in the catalog, so a page
    /// smaller than the catalog would drop them without a word.
    #[test]
    fn the_largest_page_lists_every_command_the_file_ones_included() {
        let mut app = app();
        let listed = tool(&mut app, "list-commands", json!({ "limit": MAX_PAGE })).unwrap();
        assert_eq!(listed["returned"], listed["count"]);
        for id in ["file.new", "file.open", "file.save", "file.saveAs", "file.place", "document.export"] {
            assert!(listed["commands"].as_array().unwrap().iter().any(|c| c["id"] == id), "{id}");
            let found = tool(&mut app, "list-commands", json!({ "filter": id })).unwrap();
            assert!(found["commands"].as_array().unwrap().iter().any(|c| c["id"] == id), "{id} by its name");
        }
    }

    #[test]
    fn the_selection_reads_back_as_ids_and_with_geometry_as_objects() {
        let mut app = app();
        assert_eq!(tool(&mut app, "get-selection", json!({ "geometry": true })).unwrap()["selectedCount"], 0);
        let id = tool(&mut app, "run-command", rectangle()).unwrap()["result"]["id"].clone();
        tool(&mut app, "run-command", json!({ "command": "select.all", "params": {} })).unwrap();
        let plain = tool(&mut app, "get-selection", json!({})).unwrap();
        assert_eq!(plain["selectedIds"], json!([id]));
        assert!(plain.get("objects").is_none());
        let detailed = tool(&mut app, "get-selection", json!({ "geometry": true })).unwrap();
        assert_eq!(detailed["objects"][0]["id"], id);
        assert!(detailed["objects"][0]["bounds"].is_array() || detailed["objects"][0]["bounds"].is_object());
    }

    #[test]
    fn layers_are_buckets_that_follow_the_document() {
        let mut app = app();
        let first = tool(&mut app, "query-buckets", json!({})).unwrap();
        let count = first["count"].as_u64().unwrap();
        assert!(count >= 1);
        let bucket = &first["buckets"][0];
        assert_eq!(bucket["kind"], "layer");
        assert!(bucket["id"].as_str().unwrap().starts_with("layer:"));
        assert!(bucket["color"].as_str().unwrap().starts_with('#'));
        assert_eq!(bucket["visible"], true);
        tool(&mut app, "run-command", json!({ "command": "layer.new", "params": {} })).unwrap();
        let hidden = tool(&mut app, "query-buckets", json!({})).unwrap();
        assert_eq!(hidden["count"].as_u64().unwrap(), count + 1);
        let id = hidden["buckets"][0]["meta"]["layerId"].clone();
        tool(&mut app, "run-command", json!({ "command": "layer.setProps", "params": { "id": id, "visible": false } })).unwrap();
        let after = tool(&mut app, "query-buckets", json!({})).unwrap();
        let changed = after["buckets"].as_array().unwrap().iter().find(|b| b["meta"]["layerId"] == id).unwrap();
        assert_eq!(changed["visible"], false);
    }

    #[test]
    fn a_layer_comes_with_its_picture_drawn_again_only_when_it_changes() {
        let mut app = app();
        tool(&mut app, "run-command", rectangle()).unwrap();
        let picture = |app: &mut VectorcraftApp| {
            let listed = tool(app, "query-buckets", json!({})).unwrap();
            let drawn = listed["buckets"].as_array().unwrap().iter().find(|b| b["meta"]["children"].as_u64().unwrap_or(0) > 0).unwrap().clone();
            drawn["meta"]["thumbnail"].as_str().unwrap().to_string()
        };
        let first = picture(&mut app);
        assert!(first.starts_with("data:image/png;base64,iVBOR"), "{first}");
        assert_eq!(picture(&mut app), first, "an unchanged layer keeps its picture");
        tool(&mut app, "run-command", json!({ "command": "shape.ellipse", "params": { "x": 120, "y": 120, "width": 300, "height": 200 } })).unwrap();
        assert_ne!(picture(&mut app), first, "a changed layer is drawn again");
    }

    #[test]
    fn a_capture_is_a_png_of_the_asked_size_and_the_whole_document_covers_its_artwork() {
        let mut app = app();
        tool(&mut app, "run-command", rectangle()).unwrap();
        let shot = tool(&mut app, "capture-view", json!({ "mode": "whole", "longEdgePx": 256 })).unwrap();
        assert!(shot["image"].as_str().unwrap().starts_with("iVBOR"), "base64 of a PNG");
        assert_eq!(shot["width"], 256);
        assert!(shot["height"].as_u64().unwrap() < 256, "a wide artboard gives a wide picture");
        // Artwork off the artboard widens what `whole` covers.
        tool(&mut app, "run-command", json!({ "command": "shape.rectangle", "params": { "x": 900, "y": 10, "width": 50, "height": 50 } })).unwrap();
        let wider = tool(&mut app, "capture-view", json!({ "mode": "whole", "longEdgePx": 256 })).unwrap();
        assert!(wider["region"][2].as_f64().unwrap() > shot["region"][2].as_f64().unwrap());
        assert!(tool(&mut app, "capture-view", json!({ "longEdgePx": 256 })).is_ok(), "before the window shows it, the artboard stands in");
        assert!(tool(&mut app, "capture-view", json!({ "mode": "sideways" })).is_err());
        let mut none = VectorcraftApp::new(Session::new(), Default::default());
        assert!(tool(&mut none, "capture-view", json!({})).unwrap_err().starts_with("NO_DOCUMENT"));
    }

    /// The decoded pixels of a capture, with its size.
    fn pixels(shot: &Value) -> (u32, u32, Vec<u8>) {
        let png = vectorcraft_format::base64_decode(shot["image"].as_str().unwrap()).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        (image.width(), image.height(), image.into_raw())
    }

    /// The box of the selected objects, as `[x, y, width, height]`.
    fn selected_box(app: &VectorcraftApp) -> [f64; 4] {
        let state = app.session.active().unwrap();
        let b = state.doc.bounds_of(&state.selection.objects, false).unwrap();
        [b.x0, b.y0, b.width(), b.height()]
    }

    #[test]
    fn a_capture_of_the_selection_draws_the_selected_objects_alone() {
        let mut app = app();
        assert!(tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap_err().starts_with("NOTHING_SELECTED: "), "nothing drawn yet");
        let id = tool(&mut app, "run-command", rectangle()).unwrap()["result"]["id"].clone();
        // An ellipse over part of the rectangle, and beyond it.
        let ellipse =
            tool(&mut app, "run-command", json!({ "command": "shape.ellipse", "params": { "x": 40, "y": 20, "width": 200, "height": 100 } }))
                .unwrap()["result"]["id"]
                .clone();
        tool(&mut app, "run-command", json!({ "command": "select.set", "params": { "ids": [id] } })).unwrap();
        let shot = tool(&mut app, "capture-view", json!({ "mode": "selection", "longEdgePx": 256 })).unwrap();
        assert_eq!(shot["mode"], "selection");
        assert!(shot.get("viewState").is_none());
        // The region is what the rectangle draws: its box and half its 1 pt stroke on each side.
        let region: Vec<f64> = shot["region"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        for (got, want) in region.iter().zip([9.5, 9.5, 81.0, 41.0]) {
            assert!((got - want).abs() < 1e-6, "{region:?}");
        }
        assert!((shot["scale"].as_f64().unwrap() - 256.0 / 81.0).abs() < 1e-9);
        // The same picture as the rectangle alone in a document gives: the ellipse is not in it.
        let mut alone = self::app();
        tool(&mut alone, "run-command", rectangle()).unwrap();
        let only = tool(&mut alone, "capture-view", json!({ "mode": "selection", "longEdgePx": 256 })).unwrap();
        assert_eq!(pixels(&shot), pixels(&only));
        let whole = tool(&mut app, "capture-view", json!({ "mode": "whole", "longEdgePx": 256 })).unwrap();
        assert!(whole["region"][2].as_f64().unwrap() > region[2], "the other modes still draw everything");
        assert_eq!(pixels(&whole).2[3], 255, "on white");
        // Around the selected objects the picture is transparent: the corner of the ellipse's box.
        tool(&mut app, "run-command", json!({ "command": "select.all", "params": {} })).unwrap();
        tool(&mut app, "run-command", json!({ "command": "select.set", "params": { "ids": [ellipse] } })).unwrap();
        let round = tool(&mut app, "capture-view", json!({ "mode": "selection", "longEdgePx": 256 })).unwrap();
        let (width, height, rgba) = pixels(&round);
        assert_eq!(rgba[3], 0, "outside the ellipse");
        let centre = ((height / 2 * width + width / 2) * 4 + 3) as usize;
        assert_eq!(rgba[centre], 255, "inside it");
        // Nothing selected is its own error, which Studio reads by its code.
        tool(&mut app, "run-command", json!({ "command": "select.none", "params": {} })).unwrap();
        assert!(tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap_err().starts_with("NOTHING_SELECTED: "));
        assert!(tool(&mut app, "capture-view", json!({ "mode": "sideways" })).unwrap_err().contains("`current`, `whole` or `selection`"));
    }

    #[test]
    fn a_picture_with_a_placement_goes_back_where_it_was_captured() {
        let mut app = app();
        tool(&mut app, "run-command", rectangle()).unwrap();
        let shot = tool(&mut app, "capture-view", json!({ "mode": "selection", "longEdgePx": 256 })).unwrap();
        let region: Vec<f64> = shot["region"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let bundle = |placement: Option<Value>| {
            let mut mesh = json!({ "id": "mesh_render_image", "material": { "textureDataUrl": format!("data:image/png;base64,{}", shot["image"].as_str().unwrap()) } });
            if let Some(placement) = placement {
                mesh["placement"] = placement;
            }
            json!({ "bundle": { "meshes": [mesh] } })
        };
        let before = objects(&mut app);
        tool(&mut app, "import-mesh-bundle", bundle(Some(json!({ "region": region })))).unwrap();
        assert_eq!(objects(&mut app), before + 1);
        // The picture has the region's proportions to a pixel's rounding, so it covers the region.
        for (got, want) in selected_box(&app).iter().zip(&region) {
            assert!((got - want).abs() < 0.5, "{:?} covers {region:?}", selected_box(&app));
        }
        // One undo step, as any import.
        tool(&mut app, "undo", json!({})).unwrap();
        assert_eq!(objects(&mut app), before);
        // Without a placement the picture comes at its own size, as before.
        tool(&mut app, "import-mesh-bundle", bundle(None)).unwrap();
        let own = selected_box(&app);
        assert!((own[2] - shot["width"].as_f64().unwrap()).abs() < 1e-6, "{own:?}");
        assert!((own[3] - shot["height"].as_f64().unwrap()).abs() < 1e-6, "{own:?}");
        // A placement that is not a region places nothing.
        let before = objects(&mut app);
        for bad in [json!([1, 2, 3]), json!([0, 0, 0, 10]), json!([0, 0, 10, -1]), json!([0, 0, "10", 10]), json!([0, 0, 10, 10, 10]), json!("here")]
        {
            let error = tool(&mut app, "import-mesh-bundle", bundle(Some(json!({ "region": bad })))).unwrap_err();
            assert!(error.starts_with("INVALID_PLACEMENT: "), "{bad}: {error}");
        }
        assert_eq!(objects(&mut app), before);
    }

    #[test]
    fn a_request_for_another_document_changes_nothing() {
        let link = Link::new(true);
        let mut app = app().with_studio(link.clone());
        crate::studio::publish(&app);
        let open = link.snapshot().document.runtime_id;
        let before = objects(&mut app);
        let draw = |expected: &str| json!({ "name": "run-command", "expectedRuntimeDocumentId": expected, "parameters": rectangle() });
        assert!(call(&mut app, &draw("someone-else:1")).unwrap_err().starts_with("DOCUMENT_FENCE_MISMATCH"));
        assert_eq!(objects(&mut app), before);
        call(&mut app, &draw(&open)).unwrap();
        assert_eq!(objects(&mut app), before + 1);
        // Another document came to the front since the request was made.
        app.run("file.new", json!({ "width": 50, "height": 50 })).unwrap();
        assert!(call(&mut app, &draw(&open)).unwrap_err().starts_with("DOCUMENT_FENCE_MISMATCH"));
    }

    #[test]
    fn a_change_waits_while_the_person_is_mid_edit_and_reads_do_not() {
        let mut app = app();
        let before = objects(&mut app);
        app.begin_interaction("Move").unwrap();
        let error = tool(&mut app, "run-command", rectangle()).unwrap_err();
        assert!(error.starts_with("CAD_BUSY"), "{error}");
        assert!(tool(&mut app, "undo", json!({})).unwrap_err().starts_with("CAD_BUSY"));
        assert_eq!(tool(&mut app, "get-context", json!({})).unwrap()["document"]["objects"], before);
        assert!(app.session.in_interaction(), "the person's edit is still theirs to finish");
    }

    #[test]
    fn the_context_names_the_open_document_and_is_empty_without_one() {
        let mut none = VectorcraftApp::new(Session::new(), Default::default());
        let empty = tool(&mut none, "get-context", json!({})).unwrap();
        assert_eq!(empty["document"], Value::Null);
        assert_eq!(empty["documents"], json!([]));
        assert_eq!(tool(&mut none, "query-buckets", json!({})).unwrap()["count"], 0);
        let mut app = app();
        let context = tool(&mut app, "get-context", json!({})).unwrap();
        assert_eq!(context["documents"].as_array().unwrap().len(), 1);
        assert_eq!(context["documents"][0]["active"], true);
        assert_eq!(context["document"]["name"], context["documents"][0]["name"]);
        assert_eq!(context["document"]["artboards"].as_array().unwrap().len(), 1);
        assert!(context["document"]["units"].is_string());
        assert!(context["document"].get("layers").is_none(), "layers come from query-buckets");
    }
}
