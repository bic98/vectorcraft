//! The tools PAULGA Studio runs in this program. Each one is a thin face on registered commands,
//! so Studio can do nothing the command search cannot, and every change is an ordinary undo step.
//!
//! [`call`] is the single entry: the host's connection ([`super::serve`]), the control method
//! `studio.tool` and the command of the same name all go through it, with the same checks.

use serde_json::{Map, Value, json};
use vectorcraft_doc::NodeKind;
use vectorcraft_geom::Rect;
use vectorcraft_render::encode::{RasterExportOptions, RasterFormat};

use crate::VectorcraftApp;

/// What a tool does to the document; Studio asks its operator before a `Change`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Change,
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
        "get-selection",
        "object",
        "Ids of the selected objects; with `geometry`, each one's name, kind, bounds and paint too.",
        &[
            ("geometry", "boolean", "Also return each object's name, kind, bounds and paint (default false)."),
            ("limit", "integer", "Most objects returned with geometry (default 200, at most 5000)."),
        ],
    ),
    read("query-buckets", "layer", "The document's top-level layers as buckets: id `layer:<id>`, name, color, whether shown.", &[]),
    read(
        "list-commands",
        "system",
        "PAULGA Vector's command catalog for `run-command`: id, label and the JSON parameters each takes.",
        &[
            ("filter", "string", "Only commands whose id or label contains this text."),
            ("limit", "integer", "Most commands returned (default 60, at most 1000)."),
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
    Tool {
        name: "undo",
        access: Access::Change,
        domain: "system",
        risk: "medium",
        description: "Undo the last change, or the last `count` changes.",
        params: &[("count", "integer", "Steps to undo (default 1).")],
    },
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
];

/// Commands `run-command` does not run, by how their id starts (compared in lower case): they
/// run a script, an action or plug-in code, change which plug-ins load, or are this connection's
/// own.
const REFUSED_PREFIXES: &[&str] = &["script.", "plugin.", "action.", "actionset.", "ui.action.", "ui.actionset.", "studio."];
/// Commands `run-command` does not run, by id (in lower case): the interface's ways to the same
/// (Other Script…, an installed script, Check Script…, Install Plug-in…, Batch…, Safe Mode…), and
/// quitting.
const REFUSED: &[&str] =
    &["app.quit", "ui.runscript", "ui.runinstalledscript", "ui.checkscript", "ui.installplugin", "ui.batchdialog", "help.safemode"];

const DEFAULT_PAGE: u64 = 200;
const MAX_PAGE: u64 = 5000;
const DEFAULT_LONG_EDGE: f64 = 2048.0;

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
                },
                "requiresScriptAuthorization": false,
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
        "get-selection" => selection(app, p),
        "query-buckets" => Ok(buckets(app)),
        "list-commands" => Ok(commands(app, p)),
        "capture-view" => capture(app, p),
        "run-command" => run_command(app, p),
        "undo" => undo(app, p),
        "apply-layer-visibility" => layer_visibility(app, p),
        "export-selected-mesh" => super::exchange::export_selected_mesh(app, p),
        "import-mesh-bundle" => super::exchange::import_mesh_bundle(app, p),
        other => Err(format!("UNSUPPORTED_TOOL: {other}")),
    }
}

/// `document.inspect` of the active document without its layer tree; `None` with no document.
fn inspect(app: &mut VectorcraftApp, mut query: Value) -> Option<Map<String, Value>> {
    app.session.active()?;
    query["depth"] = json!(0);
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

fn buckets(app: &mut VectorcraftApp) -> Value {
    let Some(document) = inspect(app, json!({})) else { return json!({ "kinds": ["layer"], "count": 0, "buckets": [] }) };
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
        if let Some(children) = layer.get("childCount") {
            meta["children"] = children.clone();
        }
        // The layer's picture, as the Layers panel draws it.
        meta["thumbnail"] = json!(doc.as_deref().and_then(|doc| layer_thumbnail(doc, id)));
        listed.push(id);
        out.push(
            json!({ "id": format!("layer:{id}"), "name": layer["name"], "kind": "layer", "visible": layer["visible"], "color": color, "meta": meta }),
        );
    }
    LAYER_PICTURES.with(|pictures| pictures.borrow_mut().retain(|id, _| listed.contains(id)));
    json!({ "kinds": ["layer"], "count": out.len(), "buckets": out })
}

/// A layer picture's side in pixels: a 16-point cell at twice the pixels.
const THUMBNAIL_PX: u32 = 32;

thread_local! {
    /// The pictures already made for Studio's layer list, by layer id, with the layer each was
    /// made of: an unchanged layer keeps its `Arc`, so its picture is not drawn again.
    static LAYER_PICTURES: std::cell::RefCell<std::collections::HashMap<u64, (std::sync::Arc<vectorcraft_doc::Node>, Option<String>)>> =
        std::cell::RefCell::default();
}

/// Layer `id`'s picture for Studio's layer list, as a PNG data URL; none for a layer that draws
/// nothing or is too heavy to draw while Studio waits.
fn layer_thumbnail(doc: &vectorcraft_doc::Document, id: u64) -> Option<String> {
    use crate::panels::layers::thumbs;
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
/// adds is `plugin.<id>…`, and running it runs the plug-in's code).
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
        Value::String(text) => text.trim_start().to_ascii_lowercase().starts_with("plugin."),
        Value::Array(items) => items.iter().any(names_plugin),
        Value::Object(fields) => fields.values().any(names_plugin),
        _ => false,
    }
}

fn commands(app: &VectorcraftApp, p: &Value) -> Value {
    let filter = p.get("filter").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let limit = usize::try_from(p.get("limit").and_then(Value::as_u64).unwrap_or(60).clamp(1, 1000)).unwrap_or(1000);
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
        let (document, crop) = vectorcraft_engine::cmd::fileio::selection_doc(state, "capture-view", false)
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
    if let Some(why) = refusal(id, &params, 0) {
        return Err(format!("COMMAND_REFUSED: {why}"));
    }
    // A key the command's description doesn't name is an error, as it is for `engine.execute`.
    crate::menus::check_params(&app.session, id, &params)?;
    let result = app.run(id, params)?;
    Ok(json!({ "command": id, "result": result }))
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
        assert!(tool(&mut app, "execute-script", json!({})).unwrap_err().starts_with("UNSUPPORTED_TOOL"));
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
            tool(&mut app, "run-command", json!({ "command": "shape.ellipse", "params": { "x": 40, "y": 20, "width": 200, "height": 100 } })).unwrap()["result"]["id"].clone();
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
        for bad in [json!([1, 2, 3]), json!([0, 0, 0, 10]), json!([0, 0, 10, -1]), json!([0, 0, "10", 10]), json!([0, 0, 10, 10, 10]), json!("here")] {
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
