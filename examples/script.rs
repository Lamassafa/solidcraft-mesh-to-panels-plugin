//! Writes the plugin's command sequence for an STL as a solidcraft-cli script, for debugging:
//!   cargo run --example script -- mesh.stl > script.json
//!   solidcraft-cli run script.json --results
use serde_json::{json, Value};
use std::collections::HashMap;
use mesh_to_panels::*;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: script mesh.stl [first last]");
    let first: usize = std::env::args()
        .nth(2)
        .map(|v| v.parse().unwrap())
        .unwrap_or(0);
    let last: usize = std::env::args()
        .nth(3)
        .map(|v| v.parse().unwrap())
        .unwrap_or(usize::MAX);
    // ASCII STL, corners merged by exact coordinates, like model.mesh.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut pos, mut tris, mut cur) = (Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.first() == Some(&"vertex") {
            let v = [
                w[1].parse::<f64>().unwrap(),
                w[2].parse().unwrap(),
                w[3].parse().unwrap(),
            ];
            let key = [v[0].to_bits(), v[1].to_bits(), v[2].to_bits()];
            let i = *index.entry(key).or_insert_with(|| {
                pos.push(v);
                pos.len() - 1
            });
            cur.push(i);
            if cur.len() == 3 {
                tris.push([cur[0], cur[1], cur[2]]);
                cur.clear();
            }
        }
    }
    let (_, s, font) = settings_from(
        &serde_json::from_str(
            &std::env::var("TP_PARAMS").unwrap_or(r#"{"mesh":["m"],"prefix":"Ours"}"#.into()),
        )
        .unwrap(),
    )
    .unwrap();
    let plan = plan(&pos, &tris, &s);
    eprintln!(
        "{} panels; warnings: {:?}",
        plan.panels.len(),
        plan.warnings
    );
    let mut commands: Vec<Value> =
        vec![json!({"command": "file.insert_mesh", "params": {"path": path}})];
    // TP_ONLY=3,17,42 picks panels by index instead of a range.
    let only: Option<Vec<usize>> = std::env::var("TP_ONLY")
        .ok()
        .map(|v| v.split(',').map(|x| x.parse().unwrap()).collect());
    let picked: Vec<&Panel> = match &only {
        Some(ix) => ix.iter().map(|&i| &plan.panels[i]).collect(),
        None => plan
            .panels
            .iter()
            .skip(first)
            .take(last.saturating_sub(first))
            .collect(),
    };
    for p in picked {
        for (c, params) in cmds::script(p, &s, &font) {
            commands.push(json!({"command": c, "params": params, "label": p.label}));
        }
    }
    println!("{}", json!({"commands": commands}));
}
