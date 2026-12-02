//! The SolidCraft command arguments for one panel, built without calling the host, so the same
//! sequence can be written out as a script (`examples/script.rs`) and replayed in solidcraft-cli.

use crate::plan::{Frame, Panel, Settings};
use serde_json::{json, Value};

/// Keeps the JSON short and the sketch free of 1e-17 noise.
fn r(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}
fn p2(p: [f64; 2]) -> Value {
    json!([r(p[0]), r(p[1])])
}
fn plane(f: &Frame) -> Value {
    json!({
        "origin": [r(f.origin[0]), r(f.origin[1]), r(f.origin[2])],
        "x_dir": [f.x[0], f.x[1], f.x[2]],
        "y_dir": [f.y[0], f.y[1], f.y[2]],
    })
}

/// Closed outlines as a DXF drawing (closed LWPOLYLINEs, in mm), so `sketch.insert_dxf` draws
/// them all in one command, where `sketch.line` takes one command per outline. Every host
/// command costs more as the model grows, so fewer commands per panel is most of the speed.
pub fn dxf(polys: &[Vec<[f64; 2]>]) -> String {
    let mut out = String::from("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    for pts in polys {
        out.push_str(&format!("0\nLWPOLYLINE\n8\n0\n90\n{}\n70\n1\n", pts.len()));
        for q in pts {
            out.push_str(&format!("10\n{}\n20\n{}\n", r(q[0]), r(q[1])));
        }
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

/// A new sketch on `frame` named `name`, with these closed outlines drawn in it: one command.
fn sketch_with(frame: &Frame, name: &str, polys: &[Vec<[f64; 2]>]) -> (&'static str, Value) {
    (
        "sketch.insert_dxf",
        json!({"text": dxf(polys), "plane": plane(frame), "name": name}),
    )
}

/// The panel's outline sketch, created and drawn in one command.
pub fn outline_sketch(p: &Panel) -> (&'static str, Value) {
    sketch_with(
        &p.body_frame,
        &format!("{} outline", p.label),
        &[p.body_outline.clone()],
    )
}
pub fn body_extrude(p: &Panel, s: &Settings, sketch: &Value) -> Value {
    json!({
        "sketch": sketch, "distance": s.thickness, "direction": p.body_direction,
        "operation": "new", "body_name": p.label, "name": p.label,
    })
}
/// One engraving sketch and the cut that goes with it.
pub struct Engraving {
    /// The command that creates the sketch, with the lines already in it when there are any.
    pub open: (&'static str, Value),
    /// The feature name of the cut (and of the sketch).
    pub name: String,
    /// What else to draw in the sketch: the number (`sketch.text`).
    pub draw: Vec<(&'static str, Value)>,
}

fn text(p: &Panel, font: &str) -> Option<Value> {
    p.text.map(|(at, height)| {
        json!({
            "text": p.label, "at": p2(at), "height": r(height), "font": font,
            "align": "center", "vertical_align": "middle",
        })
    })
}
/// The engraved lines, each a closed rectangle.
fn marks(p: &Panel) -> Vec<Vec<[f64; 2]>> {
    p.marks.iter().map(|m| m.to_vec()).collect()
}

/// The panel's engravings: one when the number and the lines share a face (cut together), or one
/// per face. An engraving with nothing to draw is left out.
pub fn engravings(p: &Panel, font: &str) -> Vec<Engraving> {
    let number: Vec<_> = text(p, font)
        .map(|t| ("sketch.text", t))
        .into_iter()
        .collect();
    let lines = marks(p);
    let mut out = Vec::new();
    let mut add = |frame: &Frame, name: String, lines: &[Vec<[f64; 2]>], draw: Vec<(&'static str, Value)>| {
        if lines.is_empty() && draw.is_empty() {
            return;
        }
        let open = if lines.is_empty() {
            ("sketch.create", json!({"plane": plane(frame), "name": name}))
        } else {
            sketch_with(frame, &name, lines)
        };
        out.push(Engraving { open, name, draw });
    };
    if p.same_face() {
        add(&p.number_frame, format!("{} engraving", p.label), &lines, number);
    } else {
        add(&p.number_frame, format!("{} number", p.label), &[], number);
        add(&p.lines_frame, format!("{} lines", p.label), &lines, Vec::new());
    }
    out
}

pub fn engrave_cut(e: &Engraving, s: &Settings, sketch: &Value, body: &str) -> Value {
    json!({
        "sketch": sketch, "distance": s.engrave_depth, "direction": "negative",
        "operation": "cut", "targets": [body], "name": e.name,
    })
}

/// The whole sequence for one panel, referring to its sketches and body by name (as a script
/// must). The plugin itself uses the ids the host returns instead.
pub fn script(p: &Panel, s: &Settings, font: &str) -> Vec<(&'static str, Value)> {
    let mut out = vec![
        outline_sketch(p),
        ("sketch.finish", json!({})),
        (
            "solid.extrude",
            body_extrude(p, s, &json!(format!("{} outline", p.label))),
        ),
    ];
    for e in engravings(p, font) {
        out.push(e.open.clone());
        out.extend(e.draw.iter().cloned());
        out.push(("sketch.finish", json!({})));
        out.push((
            "solid.extrude",
            engrave_cut(&e, s, &json!(e.name), &p.label),
        ));
    }
    out
}
