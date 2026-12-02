//! Mesh to Panels: a SolidCraft command plugin.
//!
//! For every triangle of a mesh body (or every flat group of neighbouring triangles, joined) it
//! makes a solid panel of the chosen thickness, then engraves on one face the panel's part number
//! and, on three of its edges, 1, 2 or 3 short lines square to the edge from its middle, so the
//! panels can be put back together.

pub mod cmds;
pub mod groups;
pub mod numbering;
pub mod plan;

pub use plan::{plan, Corners, Face, Frame, Panel, Plan, Settings, Side, Sizing};

use serde_json::Value;

/// Reads the entry's parameters, with the manifest's defaults for anything missing.
pub fn settings_from(params: &Value) -> Result<(String, Settings, String), (String, String)> {
    let num = |k: &str, d: f64| params.get(k).and_then(Value::as_f64).unwrap_or(d);
    let positive = |k: &str, d: f64| {
        let v = num(k, d);
        if v.is_finite() && v > 0.0 {
            Ok(v)
        } else {
            Err((k.to_string(), "must be a number above 0".to_string()))
        }
    };
    let mesh = match params.get("mesh") {
        Some(Value::Array(items)) if !items.is_empty() => match &items[0] {
            Value::String(s) => s.clone(),
            Value::Object(o) => o
                .get("name")
                .and_then(Value::as_str)
                .ok_or(("mesh".to_string(), "pick a body".to_string()))?
                .to_string(),
            _ => return Err(("mesh".into(), "pick a body".into())),
        },
        Some(Value::String(s)) => s.clone(),
        _ => {
            return Err((
                "mesh".into(),
                "pick the mesh body to split into panels".into(),
            ))
        }
    };
    let side = match params
        .get("side")
        .and_then(Value::as_str)
        .unwrap_or("inside")
    {
        "outside" => Side::Outside,
        "inside" => Side::Inside,
        "middle" => Side::Middle,
        o => {
            return Err((
                "side".into(),
                format!("`{o}` is not outside, inside or middle"),
            ))
        }
    };
    let face = |key: &str| -> Result<Face, (String, String)> {
        match params.get(key).and_then(Value::as_str).unwrap_or("outer") {
            "inner" => Ok(Face::Inner),
            "outer" => Ok(Face::Outer),
            o => Err((key.to_string(), format!("`{o}` is not inner or outer"))),
        }
    };
    let number_face = face("number_face")?;
    let lines_face = face("lines_face")?;

    let thickness = positive("thickness", 5.0)?;
    let gap = num("gap", 0.5);
    if !(gap.is_finite() && gap >= 0.0) {
        return Err(("gap".into(), "must be 0 or more".into()));
    }
    let engrave_depth = positive("engrave_depth", 0.5)?;
    if engrave_depth >= thickness {
        return Err((
            "engrave_depth".into(),
            "must be less than the thickness".into(),
        ));
    }
    if number_face != lines_face && 2.0 * engrave_depth >= thickness {
        return Err((
            "engrave_depth".into(),
            "must be less than half the thickness when both faces are engraved".into(),
        ));
    }
    let sizing = match params
        .get("sizing")
        .and_then(Value::as_str)
        .unwrap_or("per_panel")
    {
        "fixed" => Sizing::Fixed,
        "per_panel" => {
            let pct = |k: &str, d: f64, max: f64| {
                let v = num(k, d);
                if v.is_finite() && v > 0.0 && v <= max {
                    Ok(v / 100.0)
                } else {
                    Err((
                        k.to_string(),
                        format!("must be above 0 and at most {max} %"),
                    ))
                }
            };
            let (min_text, max_text) = (
                positive("min_text_height", 5.0)?,
                positive("max_text_height", 15.0)?,
            );
            if max_text < min_text {
                return Err((
                    "max_text_height".into(),
                    "must be at least the smallest number height".into(),
                ));
            }
            Sizing::PerPanel {
                number: pct("number_size", 20.0, 80.0)?,
                line: pct("line_size", 12.0, 40.0)?,
                min_text,
                max_text,
            }
        }
        o => return Err(("sizing".into(), format!("`{o}` is not per_panel or fixed"))),
    };
    let corners = match params
        .get("corners")
        .and_then(Value::as_str)
        .unwrap_or("clip")
    {
        "clip" => Corners::Clip,
        "pull_back" => Corners::PullBack,
        o => return Err(("corners".into(), format!("`{o}` is not clip or pull_back"))),
    };
    let groups = params.get("groups").and_then(Value::as_u64).unwrap_or(1);
    if !(1..=200).contains(&groups) {
        return Err(("groups".into(), "must be from 1 to 200".into()));
    }
    let groups = groups as usize;
    // One prefix per group, comma-separated; missing ones are A, B, C, … (not already used).
    let mut group_prefixes: Vec<String> = params
        .get("group_prefixes")
        .and_then(Value::as_str)
        .unwrap_or("")
        .split(',')
        .map(|p| p.trim().to_string())
        .take(groups)
        .collect();
    let mut auto = 0;
    for i in 0..groups {
        let given = group_prefixes.get(i).map_or(false, |p| !p.is_empty());
        if !given {
            let mut next = groups::letters(auto);
            while group_prefixes.contains(&next) {
                auto += 1;
                next = groups::letters(auto);
            }
            auto += 1;
            if i < group_prefixes.len() {
                group_prefixes[i] = next;
            } else {
                group_prefixes.push(next);
            }
        }
    }
    if groups > 1 {
        for (i, p) in group_prefixes.iter().enumerate() {
            if group_prefixes[..i].contains(p) {
                return Err((
                    "group_prefixes".into(),
                    format!("`{p}` is used for two groups"),
                ));
            }
        }
    }
    let s = Settings {
        groups,
        group_prefixes,
        corners,
        sizing,
        thickness,
        gap,
        side,
        prefix: params
            .get("prefix")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        start: params.get("start").and_then(Value::as_u64).unwrap_or(1),
        digits: params
            .get("digits")
            .and_then(Value::as_u64)
            .unwrap_or(3)
            .clamp(1, 6) as usize,
        text_height: positive("text_height", 6.0)?,
        mark_length: positive("mark_length", 5.0)?,
        mark_spacing: positive("mark_spacing", 1.5)?,
        mark_width: positive("mark_width", 0.6)?,
        matching: params
            .get("matching")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        engrave_depth,
        number_face,
        lines_face,
        merge_coplanar: params
            .get("merge")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };
    let font = params
        .get("font")
        .and_then(Value::as_str)
        .unwrap_or("Arial")
        .to_string();
    Ok((mesh, s, font))
}

/// Reads `model.mesh`'s reply.
/// A 4×4 placement as `component.list` gives it: column-major, `m[column][row]`, the
/// translation in the last column.
pub type Mat = [[f64; 4]; 4];

const IDENTITY: Mat = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    let mut out = [[0.0; 4]; 4];
    for col in 0..4 {
        for row in 0..4 {
            out[col][row] = (0..4).map(|k| a[k][row] * b[col][k]).sum();
        }
    }
    out
}

/// Inverse of an affine placement (rotation, scale, translation).
fn mat_inverse(m: &Mat) -> Option<Mat> {
    let a = |r: usize, c: usize| m[c][r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    if det.abs() < 1e-12 {
        return None;
    }
    let mut inv = IDENTITY;
    // Inverse of the 3×3 part (cofactors / det), stored column-major.
    let co = |r: usize, c: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
        a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)
    };
    for r in 0..3 {
        for c in 0..3 {
            inv[c][r] = co(c, r) / det; // (adjugate)[r][c] = cofactor[c][r]
        }
    }
    for r in 0..3 {
        inv[3][r] = -(0..3).map(|k| inv[k][r] * m[3][k]).sum::<f64>();
    }
    Some(inv)
}

pub fn transform_point(m: &Mat, p: [f64; 3]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (row, o) in out.iter_mut().enumerate() {
        *o = m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row];
    }
    out
}

/// From a component's own coordinates to the coordinates of the active component (where the
/// panels are sketched), through the occurrences listed by `component.list`. Also returns a note
/// when the component has several occurrences (the first one is used).
pub fn placement(list: &Value, mesh_component: i64) -> Result<(Mat, Option<String>), String> {
    let comps = list["components"]
        .as_array()
        .ok_or("component.list gave no components")?;
    let root = comps
        .iter()
        .find(|c| c["parent"].is_null())
        .and_then(|c| c["id"].as_i64())
        .unwrap_or(0);
    let mut occs: Vec<&Value> = comps
        .iter()
        .filter_map(|c| c["occurrences"].as_array())
        .flatten()
        .collect();
    occs.sort_by_key(|o| o["id"].as_i64().unwrap_or(0));
    let parse = |o: &Value| -> Result<Mat, String> {
        let t = o["transform"]
            .as_array()
            .filter(|t| t.len() == 4)
            .ok_or("bad occurrence transform")?;
        let mut m = IDENTITY;
        for (c, col) in t.iter().enumerate() {
            let col = col
                .as_array()
                .filter(|x| x.len() == 4)
                .ok_or("bad occurrence transform")?;
            for (r, v) in col.iter().enumerate() {
                m[c][r] = v.as_f64().ok_or("bad occurrence transform")?;
            }
        }
        Ok(m)
    };
    let mut note = None;
    // A component's placement in the design: its occurrence, then its parents' (up to 16 deep).
    let chain = |mut comp: i64, note: &mut Option<String>| -> Result<Mat, String> {
        let mut m = IDENTITY;
        for _ in 0..16 {
            if comp == root {
                return Ok(m);
            }
            let mine: Vec<&&Value> = occs
                .iter()
                .filter(|o| o["component"].as_i64() == Some(comp))
                .collect();
            let occ = mine
                .first()
                .ok_or(format!("component {comp} has no occurrence"))?;
            if mine.len() > 1 && note.is_none() {
                *note = Some(format!(
                    "the mesh's component is placed {} times: panels follow its first copy ({})",
                    mine.len(),
                    occ["name"].as_str().unwrap_or("?")
                ));
            }
            m = mat_mul(&parse(occ)?, &m);
            comp = occ["parent"].as_i64().unwrap_or(root);
        }
        Err("components nested too deep".into())
    };
    let mesh_to_design = chain(mesh_component, &mut note)?;
    let active = list["active"].as_i64().unwrap_or(root);
    let mut ignore = None;
    let active_to_design = chain(active, &mut ignore)?;
    let design_to_active = mat_inverse(&active_to_design)
        .ok_or("the active component's placement can't be inverted")?;
    Ok((mat_mul(&design_to_active, &mesh_to_design), note))
}

pub fn mesh_from(reply: &Value) -> Result<(Vec<[f64; 3]>, Vec<[usize; 3]>), String> {
    let positions = reply["positions"]
        .as_array()
        .ok_or("model.mesh returned no positions")?
        .iter()
        .map(|p| {
            let a = p
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or("bad position")?;
            Ok([
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
            ])
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let tris = reply["triangles"]
        .as_array()
        .ok_or("model.mesh returned no triangles")?
        .iter()
        .map(|t| {
            let a = t
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or("bad triangle")?;
            let i = |k: usize| {
                a[k].as_u64()
                    .map(|v| v as usize)
                    .filter(|&v| v < positions.len())
            };
            match (i(0), i(1), i(2)) {
                (Some(x), Some(y), Some(z)) => Ok([x, y, z]),
                _ => Err("triangle index out of range"),
            }
        })
        .collect::<Result<Vec<_>, &str>>()?;
    Ok((positions, tris))
}

#[cfg(target_arch = "wasm32")]
mod guest {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use super::*;
    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, control, log};
    use exports::craft::plugin::entry::Guest;
    use serde_json::json;

    struct Plugin;

    fn invalid(field: &str, reason: impl ToString) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.to_string(),
        })
    }

    fn run(cmd: &str, args: Value) -> Result<Value, PluginError> {
        let reply = commands::run(cmd, &args.to_string())?;
        Ok(serde_json::from_str(&reply).unwrap_or(Value::Null))
    }

    fn sketch_id(reply: &Value) -> Value {
        reply.get("sketch").cloned().unwrap_or(Value::Null)
    }

    /// Makes one panel and returns the name of the body it made.
    /// Makes one panel; returns the body it made and the timeline items (sketches and features).
    fn make_panel(
        p: &Panel,
        s: &Settings,
        font: &str,
    ) -> Result<(String, Vec<Value>), PluginError> {
        let mut items = Vec::new();
        // 1. The panel: its outline on the mesh's plane, extruded to the thickness.
        let (cmd, args) = cmds::outline_sketch(p);
        let id = sketch_id(&run(cmd, args)?);
        items.push(id.clone());
        run("sketch.finish", json!({}))?;
        let made = run("solid.extrude", cmds::body_extrude(p, s, &id))?;
        items.push(made["feature"].clone());
        // Cut the body this extrude made, whatever it ended up being called.
        let body = made["created_bodies"]
            .as_array()
            .and_then(|b| (b.len() == 1).then(|| b[0].as_str()).flatten())
            .map(str::to_string)
            .ok_or_else(|| {
                PluginError::Unsupported(format!(
                    "{}: the extrude made {} instead of one panel body (mesh triangles {:?})",
                    p.label, made["created_bodies"], p.triangles
                ))
            })?;

        // 2. The engravings, cut into this panel only: number and lines together when they
        //    share a face, otherwise one cut per face.
        for e in cmds::engravings(p, font) {
            let id = sketch_id(&run(e.open.0, e.open.1.clone())?);
            items.push(id.clone());
            for (cmd, args) in &e.draw {
                run(cmd, args.clone())?;
            }
            run("sketch.finish", json!({}))?;
            let cut = run("solid.extrude", cmds::engrave_cut(&e, s, &id, &body))?;
            items.push(cut["feature"].clone());
        }
        items.retain(|v| !v.is_null());
        Ok((body, items))
    }

    /// The names of the bodies already in the design.
    fn body_names() -> Result<Vec<String>, PluginError> {
        let reply = run("inspect.measure", json!({"names_only": true}))?;
        Ok(reply["bodies"]
            .as_array()
            .map(|b| {
                b.iter()
                    .filter_map(|b| b["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            if entry != "make-panels" {
                return Err(invalid("entry", format!("no entry `{entry}`")));
            }
            let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e))?;
            let (mesh, s, font) = settings_from(&params).map_err(|(f, why)| invalid(&f, why))?;

            control::progress(0.0, "Reading the mesh");
            let reply = run("model.mesh", json!({"body": mesh}))?;
            let (mut positions, mut tris) = mesh_from(&reply).map_err(|e| invalid("mesh", e))?;
            // model.mesh is in the mesh's own component; place it where it shows (an import is
            // usually moved: centred on the origin, set on the ground), in the coordinates of
            // the component the panels go into.
            let mut placement_note = None;
            if let Some(comp) = reply["component"].as_i64() {
                let list = run("component.list", json!({}))?;
                let (m, note) = placement(&list, comp).map_err(|e| invalid("mesh", e))?;
                placement_note = note;
                if m != IDENTITY {
                    for p in &mut positions {
                        *p = transform_point(&m, *p);
                    }
                    // A mirroring placement turns the triangles inside out: turn them back.
                    let a = |r: usize, c: usize| m[c][r];
                    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
                        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
                        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
                    if det < 0.0 {
                        for t in &mut tris {
                            t.swap(1, 2);
                        }
                    }
                }
            }
            if tris.is_empty() {
                return Err(PluginError::Unsupported(format!("{mesh} has no triangles")));
            }
            let mut plan = plan(&positions, &tris, &s);
            if let Some(n) = placement_note {
                plan.warnings.push(n);
            }
            for w in &plan.warnings {
                log::log(log::Level::Warn, w);
            }

            // Part numbers must be free: a taken name would leave the panel with another one.
            let taken = body_names()?;
            let clash: Vec<&str> = plan
                .panels
                .iter()
                .filter(|p| taken.iter().any(|t| t == &p.label))
                .map(|p| p.label.as_str())
                .collect();
            if !clash.is_empty() {
                let shown = clash.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                let more = if clash.len() > 5 {
                    format!(" and {} more", clash.len() - 5)
                } else {
                    String::new()
                };
                return Err(invalid(
                    "prefix",
                    format!(
                        "the design already has bodies named {shown}{more}: change the prefix or the first number, or rename or delete those bodies"
                    ),
                ));
            }

            let total = plan.panels.len();
            let mut renamed = Vec::new();
            let mut bodies_of: Vec<Vec<String>> = vec![Vec::new(); plan.groups.len()];
            let mut features_of: Vec<Vec<Value>> = vec![Vec::new(); plan.groups.len()];
            for (i, p) in plan.panels.iter().enumerate() {
                if control::cancelled() {
                    return Err(PluginError::Cancelled);
                }
                control::progress(
                    i as f32 / total as f32,
                    &format!("Panel {} of {total}", i + 1),
                );
                let (body, items) = make_panel(p, &s, &font).map_err(|e| match e {
                    // Say which panel, so the triangle can be found and fixed in the mesh.
                    PluginError::CommandFailed(mut f) => {
                        f.reason =
                            format!("{} (mesh triangles {:?}): {}", p.label, p.triangles, f.reason);
                        PluginError::CommandFailed(f)
                    }
                    e => e,
                })?;
                if body != p.label {
                    renamed.push(json!({"part": p.label, "body": body}));
                }
                bodies_of[p.group].push(body);
                features_of[p.group].extend(items);
            }
            // Each group: its own colour, a folder under Bodies and a folder in the timeline,
            // named after its prefix ("Panels" for a single group without a prefix).
            let mut groups = Vec::new();
            for (g, (prefix, count)) in plan.groups.iter().enumerate() {
                let color = groups::color(g);
                if !bodies_of[g].is_empty() {
                    let name = if prefix.is_empty() {
                        "Panels".to_string()
                    } else {
                        prefix.clone()
                    };
                    if plan.groups.len() > 1 {
                        run(
                            "appearance.assign",
                            json!({"bodies": bodies_of[g], "color": color}),
                        )?;
                    }
                    run(
                        "browser.group",
                        json!({"folder": "bodies", "name": name, "items": bodies_of[g]}),
                    )?;
                    run(
                        "timeline.group",
                        json!({"name": name, "features": features_of[g]}),
                    )?;
                }
                groups.push(json!({
                    "prefix": prefix, "panels": count, "color": color,
                    "first": bodies_of[g].first(), "last": bodies_of[g].last(),
                }));
            }
            control::progress(1.0, "Done");

            Ok(json!({
                "panels": total,
                "groups": groups,
                "first": plan.panels.first().map(|p| p.label.clone()),
                "last": plan.panels.last().map(|p| p.label.clone()),
                "skipped_degenerate": plan.skipped_degenerate,
                "skipped_too_small": plan.skipped_too_small,
                "max_edge_pullback_mm": (plan.max_inset * 1000.0).round() / 1000.0,
                "shared_edges": plan.shared_edges,
                "mismatched_edges": plan.mismatched_edges,
                "non_manifold_edges": plan.non_manifold_edges,
                "warnings": plan.warnings,
                "renamed": renamed,
                // Replies are capped at 1 MiB: list the parts only for meshes of a sane size.
                "parts": plan.panels.iter().take(4000).map(|p| json!({
                    "group": p.group,
                    "part": p.label, "triangles": p.triangles, "lines_per_edge": p.counts,
                })).collect::<Vec<_>>(),
            })
            .to_string())
        }
    }

    export!(Plugin);
}
