//! Bidirectional PAULGA Send Mode mesh-bundle exchange (`export-selected-mesh`, `import-mesh-bundle`).
//!
//! Exports Vector paths as 2D curves (mm, Y-up) into the shared `schemaVersion: "3.1"` bundle and
//! imports curves/meshes/images from AutoCAD, PAULGA CAD, Rhino, SketchUp, Revit, Blender and
//! PAULGA Photo into the active document via embedded SVG/PNG placement.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};
use vectorcraft_doc::{Node, NodeId, NodeKind};
use vectorcraft_engine::file_access;

use crate::VectorcraftApp;

const SCHEMA_VERSION: &str = "3.1";
const PT_TO_MM: f64 = 25.4 / 72.0;
const MM_TO_PT: f64 = 72.0 / 25.4;
/// Triangles of one received mesh drawn as lines; the rest is reported as left out.
const MAX_MESH_TRIANGLES: usize = 5_000;

#[derive(Default)]
struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
    any: bool,
}

impl Bounds {
    fn add(&mut self, x: f64, y: f64, z: f64) {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return;
        }
        if !self.any {
            self.min = [x, y, z];
            self.max = [x, y, z];
            self.any = true;
        } else {
            self.min[0] = self.min[0].min(x);
            self.min[1] = self.min[1].min(y);
            self.min[2] = self.min[2].min(z);
            self.max[0] = self.max[0].max(x);
            self.max[1] = self.max[1].max(y);
            self.max[2] = self.max[2].max(z);
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "min": { "x": self.min[0], "y": self.min[1], "z": self.min[2] },
            "max": { "x": self.max[0], "y": self.max[1], "z": self.max[2] },
        })
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn eval_cubic(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], t: f64) -> [f64; 2] {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    let a = mt2 * mt;
    let b = 3.0 * mt2 * t;
    let c = 3.0 * mt * t2;
    let d = t2 * t;
    [
        a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0],
        a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1],
    ]
}

/// Which objects the curves came from: every path that gave one, and every chosen object (group,
/// layer) above it. A chosen object missing from here (text, an image, an empty path) sent nothing.
#[derive(Default)]
struct Sent {
    chosen_above: Vec<u64>,
    objects: HashSet<u64>,
}

fn collect_paths(
    node: &Node,
    layer_name: &str,
    filter: Option<&HashSet<u64>>,
    in_selected: bool,
    curves: &mut Vec<Value>,
    bounds: &mut Bounds,
    sent: &mut Sent,
) {
    let chosen = filter.is_some_and(|set| set.contains(&node.id.0));
    if chosen {
        sent.chosen_above.push(node.id.0);
    }
    let before = curves.len();
    collect_node(node, layer_name, filter, in_selected || chosen || filter.is_none(), curves, bounds, sent);
    if curves.len() > before && matches!(node.kind, NodeKind::Path { .. }) {
        sent.objects.insert(node.id.0);
        sent.objects.extend(sent.chosen_above.iter().copied());
    }
    if chosen {
        sent.chosen_above.pop();
    }
}

fn collect_node(
    node: &Node,
    layer_name: &str,
    filter: Option<&HashSet<u64>>,
    selected_here: bool,
    curves: &mut Vec<Value>,
    bounds: &mut Bounds,
    sent: &mut Sent,
) {
    match &node.kind {
        NodeKind::Layer { children, .. } => {
            let next_layer = node.name.as_deref().filter(|s| !s.is_empty()).unwrap_or(layer_name);
            for child in children {
                collect_paths(child, next_layer, filter, selected_here, curves, bounds, sent);
            }
        }
        NodeKind::Group { children, .. } | NodeKind::Compound { children, .. } => {
            for child in children {
                collect_paths(child, layer_name, filter, selected_here, curves, bounds, sent);
            }
        }
        NodeKind::Path { path, .. } if selected_here => {
            for (sub_idx, sp) in path.subpaths.iter().enumerate() {
                if sp.anchors.len() < 2 {
                    continue;
                }
                let mut flat: Vec<f64> = Vec::new();
                let seg_count = if sp.closed { sp.anchors.len() } else { sp.anchors.len() - 1 };
                for i in 0..seg_count {
                    let a = &sp.anchors[i];
                    let b = &sp.anchors[(i + 1) % sp.anchors.len()];
                    let p0 = [a.p.x, a.p.y];
                    let p1 = [a.h_out.x, a.h_out.y];
                    let p2 = [b.h_in.x, b.h_in.y];
                    let p3 = [b.p.x, b.p.y];
                    let is_line = (p1[0] - p0[0]).abs() < 1e-6
                        && (p1[1] - p0[1]).abs() < 1e-6
                        && (p2[0] - p3[0]).abs() < 1e-6
                        && (p2[1] - p3[1]).abs() < 1e-6;
                    let steps = if is_line { 1 } else { 12 };
                    let start_step = usize::from(i > 0);
                    for s in start_step..=steps {
                        let t = s as f64 / steps as f64;
                        let pt = if is_line {
                            if s == 0 { p0 } else { p3 }
                        } else {
                            eval_cubic(p0, p1, p2, p3, t)
                        };
                        let x_mm = pt[0] * PT_TO_MM;
                        let y_mm = -pt[1] * PT_TO_MM;
                        bounds.add(x_mm, y_mm, 0.0);
                        flat.push(round3(x_mm));
                        flat.push(round3(y_mm));
                        flat.push(0.0);
                    }
                }
                if flat.len() >= 6 {
                    let id = format!("{}_{sub_idx}", node.id.0);
                    let display_name = node.name.as_deref().filter(|s| !s.is_empty()).unwrap_or(id.as_str());
                    curves.push(json!({
                        "id": format!("curve_{id}"),
                        "sourceObjectIds": [node.id.0.to_string()],
                        "sourceObjectNames": [display_name],
                        "layerName": layer_name,
                        "type": "polyline",
                        "closed": sp.closed,
                        "points": flat,
                    }));
                }
            }
        }
        _ => {}
    }
}

/// `get-selection` with `idsFilePath`: the selection written into Studio's new id file (object id, the
/// top layer it is on, that layer's colour), answered with counts only: a selection of any size.
pub fn capture_selection_ids(app: &VectorcraftApp, raw: &str) -> Result<Value, String> {
    let path = super::ids_file::new_file(raw)?;
    let active = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Vector")?;
    let doc = &active.doc;
    let mut rows: Vec<(String, String, String)> = Vec::with_capacity(active.selection.objects.len());
    let mut layers: Vec<(String, usize, String)> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    for id in &active.selection.objects {
        if !seen.insert(id.0) {
            continue;
        }
        let layer = doc.layer_of(*id).and_then(|layer| doc.node(layer));
        let name = layer.map(|layer| layer.display_name().to_string()).unwrap_or_default();
        let colour = match layer.map(|layer| &layer.kind) {
            Some(NodeKind::Layer { color, .. }) => {
                let [r, g, b] = color.rgb();
                format!("#{r:02x}{g:02x}{b:02x}")
            }
            _ => String::new(),
        };
        match layers.iter_mut().find(|(layer, ..)| *layer == name) {
            Some((_, count, _)) => *count += 1,
            None => layers.push((name.clone(), 1, colour.clone())),
        }
        rows.push((id.0.to_string(), name, colour));
    }
    super::ids_file::write(&path, super::PLATFORM, &rows)?;
    Ok(json!({
        "count": rows.len(),
        "layers": layers.iter().map(|(name, count, colour)| json!({ "name": name, "count": count, "colorHex": colour })).collect::<Vec<_>>(),
        "documentName": active.title().to_string(),
        "documentPath": Value::Null,
    }))
}

pub fn export_selected_mesh(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    let active = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Vector")?;
    let doc = active.doc.clone();
    let doc_name = active.title().to_string();
    let scope = p.get("scope").and_then(Value::as_str).unwrap_or("selection-or-all");

    // `handlesFile`: Studio's selection id file (ids_file.rs), for a card of any number of objects.
    let selected_ids: HashSet<u64> = if scope == "all" {
        HashSet::new()
    } else if let Some(raw) = p.get("handlesFile").and_then(Value::as_str) {
        super::ids_file::read_ids(&super::ids_file::existing_file(raw)?)?.iter().filter_map(|id| id.parse().ok()).collect()
    } else if let Some(ids) = p.get("ids").and_then(Value::as_array) {
        ids.iter()
            .filter_map(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
            .collect()
    } else {
        active.selection.objects.iter().map(|id| id.0).collect()
    };

    if scope == "selection-only" && selected_ids.is_empty() {
        return Err("NO_SELECTION: PAULGA Vector에서 내보낼 객체를 먼저 선택해 주세요".into());
    }

    let filter = (!selected_ids.is_empty()).then_some(&selected_ids);
    let mut curves = Vec::new();
    let mut bounds = Bounds::default();
    let mut sent = Sent::default();
    for layer in &doc.layers {
        let name = layer.name.as_deref().filter(|s| !s.is_empty()).unwrap_or("Layer 1");
        collect_paths(layer, name, filter, false, &mut curves, &mut bounds, &mut sent);
    }

    if curves.is_empty() {
        return Err("NO_GEOMETRY: PAULGA Vector에서 내보낼 벡터 패스가 없습니다".into());
    }

    // Counted in objects, as Studio asked for them: a group, a compound path or a path of several
    // subpaths is one object however many curves it gives. Chosen objects that are not in the
    // document are missing; chosen ones that gave no curve (text, images, empty paths) are left out.
    let (selected_count, exported_count) = match filter {
        Some(chosen) => {
            let found = chosen.iter().filter(|id| doc.node(NodeId(**id)).is_some()).count();
            (found, chosen.iter().filter(|id| sent.objects.contains(id)).count())
        }
        None => (sent.objects.len(), sent.objects.len()),
    };
    let missing_count = selected_ids.len().saturating_sub(selected_count);
    let left_out = selected_count - exported_count;
    let stats = json!({
        "meshCount": 0,
        "objectCount": exported_count,
        "vertexCount": 0,
        "faceCount": 0,
        "triangleCount": 0,
        "curveCount": curves.len(),
        "pointCount": 0,
        "textCount": 0,
    });

    let mut bundle = json!({
        "schemaVersion": SCHEMA_VERSION,
        "units": "mm",
        "source": {
            "platform": super::PLATFORM,
            "documentName": doc_name,
        },
        "selectedCount": selected_count,
        "exportedCount": exported_count,
        "meshes": [],
        "curves": curves,
        "points": [],
        "instances": [],
        "definitions": {},
        "texts": [],
        "hatches": [],
        "stats": stats,
    });
    if bounds.any {
        bundle["bounds"] = bounds.to_json();
    }

    let mut result = json!({
        "selectedElementCount": selected_count,
        "selectedCount": selected_count,
        "exportedCount": exported_count,
        "missingIdCount": missing_count,
        "skipped": {
            "count": left_out,
            "byReason": if left_out > 0 { json!({ "unsupported": left_out }) } else { json!({}) },
            "partialPieces": 0,
        },
        "stats": stats,
    });
    if bounds.any {
        result["bounds"] = bounds.to_json();
    }

    if let Some(path) = p.get("bundleFilePath").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        file_access::check_write(path)?;
        let bytes = serde_json::to_vec(&bundle).map_err(|e| format!("bundle serialize failed: {e}"))?;
        if let Some(parent) = Path::new(path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, &bytes).map_err(|e| format!("failed to write bundle file {path}: {e}"))?;
        result["bundleFilePath"] = json!(path);
        result["bundleSizeBytes"] = json!(bytes.len());
    } else {
        result["bundle"] = bundle;
    }

    Ok(result)
}

/// A mesh's triangle indices: `faces` in the shared bundle (AutoCAD, Rhino, SketchUp, Revit, Blender and
/// Studio), or `indices` from a PAULGA app from before it wrote `faces` — it wrote and read only
/// `indices`, so its meshes reached no other program and theirs never came in.
fn mesh_faces(mesh: &Value) -> Option<&Vec<Value>> {
    mesh.get("faces").or_else(|| mesh.get("indices")).and_then(Value::as_array)
}

fn load_bundles(p: &Value) -> Result<Vec<Value>, String> {
    if let Some(bundle) = p.get("bundle").filter(|v| v.is_object()) {
        return Ok(vec![bundle.clone()]);
    }
    let mut paths: Vec<String> = Vec::new();
    if let Some(path) = p.get("bundleFilePath").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        paths.push(path.to_string());
    }
    if let Some(arr) = p.get("bundleFilePaths").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str().filter(|s| !s.trim().is_empty()) {
                paths.push(s.to_string());
            }
        }
    }
    if paths.is_empty() {
        return Err("import-mesh-bundle needs `bundle` or `bundleFilePath`".into());
    }
    let mut bundles = Vec::with_capacity(paths.len());
    for path in paths {
        file_access::check_read(&path)?;
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("failed to read bundle file {path}: {e}"))?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("invalid bundle JSON in {path}: {e}"))?;
        bundles.push(parsed);
    }
    Ok(bundles)
}

fn parse_points_2d(val: &Value) -> Vec<[f64; 2]> {
    let Some(arr) = val.as_array() else { return Vec::new() };
    if arr.is_empty() {
        return Vec::new();
    }
    if arr[0].is_number() {
        return arr.chunks_exact(3).filter_map(|c| Some([c[0].as_f64()?, c[1].as_f64()?])).collect();
    }
    arr.iter()
        .filter_map(|item| {
            if let Some(a) = item.as_array() {
                Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
            } else if let Some(o) = item.as_object() {
                Some([o.get("x")?.as_f64()?, o.get("y")?.as_f64()?])
            } else {
                None
            }
        })
        .collect()
}

/// Where a bundle's picture goes: `placement.region`, `[x, y, width, height]` in points (the
/// region a `capture-view` of the selection answered). `None` without one; a region that is not
/// four finite numbers with a positive size is an error, so the picture is never put elsewhere.
fn placement_region(mesh: &Value) -> Result<Option<[f64; 4]>, String> {
    let Some(region) = mesh.pointer("/placement/region").filter(|v| !v.is_null()) else { return Ok(None) };
    let numbers: Option<Vec<f64>> = region.as_array().map(|a| a.iter().filter_map(Value::as_f64).filter(|n| n.is_finite()).collect());
    match numbers.as_deref() {
        Some(&[x, y, width, height]) if region.as_array().is_some_and(|a| a.len() == 4) && width > 0.0 && height > 0.0 => Ok(Some([x, y, width, height])),
        _ => Err("INVALID_PLACEMENT: placement.region must be [x, y, width, height] with a positive width and height".into()),
    }
}

pub fn import_mesh_bundle(app: &mut VectorcraftApp, p: &Value) -> Result<Value, String> {
    if app.session.active().is_none() {
        return Err("NO_DOCUMENT: no document is open in PAULGA Vector".into());
    }
    let bundles = load_bundles(p)?;

    let mut polylines: Vec<(Vec<[f64; 2]>, bool)> = Vec::new();
    let mut images: Vec<(String, Option<[f64; 4]>)> = Vec::new();
    // What the bundle held, how many of its objects the drawing below carries, and why the rest
    // stayed out (the transfer report's counts): every line goes into one placed SVG.
    let mut given = 0usize;
    let mut drawn = 0usize;
    let (mut unsupported, mut empty, mut over_limit) = (0usize, 0usize, 0usize);

    for bundle in &bundles {
        // Points, texts, hatches and block instances are not drawn here.
        let kinds = ["points", "texts", "hatches", "instances"].iter().filter_map(|key| bundle.get(*key).and_then(Value::as_array)).map(Vec::len).sum::<usize>();
        given += kinds;
        unsupported += kinds;
        if let Some(curves) = bundle.get("curves").and_then(Value::as_array) {
            for curve in curves {
                given += 1;
                let pts = curve.get("points").map(parse_points_2d).unwrap_or_default();
                let closed = curve.get("closed").and_then(Value::as_bool).unwrap_or(false);
                if pts.len() >= 2 {
                    polylines.push((pts, closed));
                    drawn += 1;
                } else {
                    empty += 1;
                }
            }
        }
        if let Some(meshes) = bundle.get("meshes").and_then(Value::as_array) {
            for mesh in meshes {
                given += 1;
                if let Some(url) = mesh.pointer("/material/textureDataUrl").and_then(Value::as_str)
                    && let Some(b64) = url.strip_prefix("data:image/png;base64,")
                {
                    images.push((b64.to_string(), placement_region(mesh)?));
                    continue;
                }
                let (Some(verts_arr), Some(idx_arr)) =
                    (mesh.get("vertices").and_then(Value::as_array), mesh_faces(mesh))
                else {
                    empty += 1;
                    continue;
                };
                let verts: Vec<[f64; 2]> = verts_arr.chunks_exact(3).filter_map(|c| Some([c[0].as_f64()?, c[1].as_f64()?])).collect();
                let indices: Vec<usize> = idx_arr.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect();
                let before = polylines.len();
                for tri in indices.chunks_exact(3).take(MAX_MESH_TRIANGLES) {
                    if let (Some(&a), Some(&b), Some(&c)) = (verts.get(tri[0]), verts.get(tri[1]), verts.get(tri[2])) {
                        polylines.push((vec![a, b, c], true));
                    }
                }
                if polylines.len() == before {
                    empty += 1;
                    continue;
                }
                drawn += 1;
                if indices.len() / 3 > MAX_MESH_TRIANGLES {
                    over_limit += 1;
                }
            }
        }
    }

    // Every image is checked before anything is placed, so a broken one leaves the document as it
    // was ("iVBORw0KGgo" is the PNG signature in base64).
    if let Some(bad) = images.iter().position(|(b64, _)| !b64.starts_with("iVBORw0KGgo")) {
        return Err(format!("INVALID_IMAGE: image {bad} of the bundle is not a PNG"));
    }

    let mut imported_count = 0usize;

    if !polylines.is_empty() {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (pts, _) in &polylines {
            for &[x, y] in pts {
                let px = x * MM_TO_PT;
                let py = -y * MM_TO_PT;
                min_x = min_x.min(px);
                min_y = min_y.min(py);
                max_x = max_x.max(px);
                max_y = max_y.max(py);
            }
        }
        let width = (max_x - min_x).max(1.0);
        let height = (max_y - min_y).max(1.0);
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.2}" height="{height:.2}" viewBox="0 0 {width:.2} {height:.2}">"#
        );
        for (pts, closed) in &polylines {
            let mut d = String::new();
            for (idx, &[x, y]) in pts.iter().enumerate() {
                let px = x * MM_TO_PT - min_x;
                let py = -y * MM_TO_PT - min_y;
                let cmd = if idx == 0 { 'M' } else { 'L' };
                let _ = write!(d, "{cmd}{px:.2} {py:.2} ");
            }
            if *closed {
                d.push('Z');
            }
            let _ = write!(svg, r##"<path d="{d}" fill="none" stroke="#111111" stroke-width="1"/>"##);
        }
        svg.push_str("</svg>");
        app.run(
            "file.place",
            json!({
                "name": "studio-import.svg",
                "dataBase64": vectorcraft_format::base64_encode(svg.as_bytes()),
                "link": false,
            }),
        )?;
        imported_count += drawn;
    }

    for (idx, (b64, region)) in images.into_iter().enumerate() {
        let mut place = json!({
            "name": format!("studio-import-{idx}.png"),
            "dataBase64": b64,
            "link": false,
        });
        // A picture that comes back where it was captured covers that region again: Place fits
        // it inside, in the same undo step.
        if let Some(region) = region {
            place["rect"] = json!(region);
        }
        app.run("file.place", place)?;
        imported_count += 1;
    }

    let by = |list: &[(&str, usize)]| list.iter().filter(|(_, n)| *n > 0).map(|(reason, n)| (reason.to_string(), json!(n))).collect::<serde_json::Map<String, Value>>();
    Ok(json!({
        "sourceCount": given,
        "importedCount": imported_count,
        "createdCount": imported_count,
        "skipped": {
            "count": unsupported + empty,
            "byReason": by(&[("unsupported", unsupported), ("empty", empty)]),
            "partialPieces": over_limit,
            "piecesByReason": by(&[("limit", over_limit)]),
        },
    }))
}
