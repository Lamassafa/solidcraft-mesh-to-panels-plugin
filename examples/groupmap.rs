//! Prints {"group": [per mesh triangle, -1 when no panel], "labels": [...]} for an STL.
//!   TP_PARAMS='{"groups":8}' cargo run --example groupmap -- mesh.stl
use std::collections::HashMap;
use mesh_to_panels::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut v, mut f, mut cur): (Vec<[f64; 3]>, Vec<[usize; 3]>, Vec<usize>) =
        (Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.first() == Some(&"vertex") {
            let p = [
                w[1].parse::<f64>().unwrap(),
                w[2].parse().unwrap(),
                w[3].parse().unwrap(),
            ];
            let i = *index
                .entry([p[0].to_bits(), p[1].to_bits(), p[2].to_bits()])
                .or_insert_with(|| {
                    v.push(p);
                    v.len() - 1
                });
            cur.push(i);
            if cur.len() == 3 {
                f.push([cur[0], cur[1], cur[2]]);
                cur.clear();
            }
        }
    }
    let mut params: serde_json::Value =
        serde_json::from_str(&std::env::var("TP_PARAMS").unwrap_or("{}".into())).unwrap();
    params["mesh"] = serde_json::json!(["m"]);
    let (_, s, _) = settings_from(&params).unwrap();
    let p = plan(&v, &f, &s);
    let mut group = vec![-1i64; f.len()];
    let mut labels = vec![String::new(); f.len()];
    for pan in &p.panels {
        for &t in &pan.triangles {
            group[t] = pan.group as i64;
            labels[t] = pan.label.clone();
        }
    }
    let colors: Vec<String> = (0..p.groups.len())
        .map(mesh_to_panels::groups::color)
        .collect();
    println!(
        "{}",
        serde_json::json!({"group": group, "labels": labels, "groups": p.groups, "colors": colors, "warnings": p.warnings})
    );
}
