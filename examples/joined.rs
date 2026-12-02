//! Prints the joined panels (several triangles) of an STL as JSON: outline, lines, number.
//!   TP_PARAMS='{"groups":8}' cargo run --example joined -- mesh.stl
use std::collections::HashMap;
use mesh_to_panels::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut v, mut f, mut cur): (Vec<[f64; 3]>, Vec<[usize; 3]>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.first() == Some(&"vertex") {
            let p = [w[1].parse::<f64>().unwrap(), w[2].parse().unwrap(), w[3].parse().unwrap()];
            let i = *index.entry([p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]).or_insert_with(|| {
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
    let mut params: serde_json::Value = serde_json::from_str(&std::env::var("TP_PARAMS").unwrap_or("{}".into())).unwrap();
    params["mesh"] = serde_json::json!(["m"]);
    let (_, s, _) = settings_from(&params).unwrap();
    let p = plan(&v, &f, &s);
    let out: Vec<serde_json::Value> = p
        .panels
        .iter()
        .filter(|x| x.triangles.len() > 1)
        .map(|x| {
            // Everything in the number's frame (the outline mapped from the body frame).
            let bf = &x.body_frame;
            let nf = &x.number_frame;
            let to = |q: &[f64; 2]| {
                let w = [0, 1, 2].map(|i| bf.origin[i] + bf.x[i] * q[0] + bf.y[i] * q[1] - nf.origin[i]);
                let d = |a: [f64; 3]| w[0] * a[0] + w[1] * a[1] + w[2] * a[2];
                [d(nf.x), d(nf.y)]
            };
            serde_json::json!({
                "label": x.label, "triangles": x.triangles,
                "outline": x.body_outline.iter().map(to).collect::<Vec<_>>(),
                "marks": x.marks, "text": x.text, "same_face": x.same_face(),
                "box": x.text.map(|(c, h)| plan::text_box(&x.label, c, h)),
            })
        })
        .collect();
    println!("{}", serde_json::to_string(&out).unwrap());
}
