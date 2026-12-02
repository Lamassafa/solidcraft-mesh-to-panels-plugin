//! Flat neighbours joined into one panel: a cube's faces become squares, an L-shaped block's
//! top an L. The joined panels still only meet edge on edge, the gap apart, and keep their
//! lines and number on them.

use std::collections::{HashMap, HashSet};
use mesh_to_panels::plan::{inset_poly, pieces, pieces_distance, text_box, Solid};
use mesh_to_panels::*;

type V3 = [f64; 3];
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn settings(side: Side, gap: f64, corners: Corners) -> Settings {
    Settings {
        sizing: Sizing::PerPanel {
            number: 0.2,
            line: 0.12,
            min_text: 5.0,
            max_text: 15.0,
        },
        thickness: 5.0,
        gap,
        corners,
        side,
        prefix: "".into(),
        start: 1,
        groups: 1,
        group_prefixes: Vec::new(),
        digits: 3,
        text_height: 6.0,
        mark_length: 5.0,
        mark_spacing: 1.5,
        mark_width: 0.6,
        matching: true,
        engrave_depth: 0.5,
        number_face: Face::Outer,
        lines_face: Face::Outer,
        merge_coplanar: true,
    }
}

/// The panel as convex pieces, rebuilt from what the plugin sketches.
fn solid(p: &Panel, t: f64) -> Vec<Solid> {
    let f = &p.body_frame;
    let n = cross(f.x, f.y);
    let (lo, hi) = match p.body_direction {
        "negative" => (-t, 0.0),
        "positive" => (0.0, t),
        _ => (-t / 2.0, t / 2.0),
    };
    let pts: Vec<V3> = p
        .body_outline
        .iter()
        .map(|q| add(f.origin, add(mul(f.x, q[0]), mul(f.y, q[1]))))
        .collect();
    pieces(&pts, n, lo, hi)
}

/// Every pair of panels touching at a mesh corner is at least the gap apart, nowhere overlapping;
/// every panel has 1, 2 and 3 lines on three of its edges, and its lines and number on it.
fn check(v: &[V3], f: &[[usize; 3]], s: &Settings) -> Plan {
    let p = plan(v, f, s);
    assert!(p.skipped_too_small.is_empty(), "{:?}", p.warnings);
    assert_eq!(p.corner_unresolved, 0, "{:?}", p.warnings);
    let covered: usize = p.panels.iter().map(|x| x.triangles.len()).sum();
    assert_eq!(covered, f.len());
    let solids: Vec<Vec<Solid>> = p.panels.iter().map(|x| solid(x, s.thickness)).collect();
    let mut panel_of = vec![usize::MAX; f.len()];
    for (i, x) in p.panels.iter().enumerate() {
        for &t in &x.triangles {
            panel_of[t] = i;
        }
    }
    let mut at_vertex: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (t, tri) in f.iter().enumerate() {
        for &c in tri {
            at_vertex.entry(c).or_default().insert(panel_of[t]);
        }
    }
    let mut pairs = HashSet::new();
    for list in at_vertex.values() {
        for &a in list {
            for &b in list {
                if a < b {
                    pairs.insert((a, b));
                }
            }
        }
    }
    for &(a, b) in &pairs {
        let d = pieces_distance(&solids[a], &solids[b]);
        assert!(
            d > s.gap - 1e-5,
            "{:?} {:?} gap {}: panels {} {:?} and {} {:?} only {d:.5} mm apart",
            s.side,
            s.corners,
            s.gap,
            p.panels[a].label,
            p.panels[a].triangles.iter().map(|&t| f[t]).collect::<Vec<_>>(),
            p.panels[b].label,
            p.panels[b].triangles.iter().map(|&t| f[t]).collect::<Vec<_>>()
        );
    }
    for x in &p.panels {
        let mut c: Vec<u8> = x.counts.iter().copied().filter(|&c| c > 0).collect();
        c.sort();
        assert_eq!(c, [1, 2, 3], "{} counts {:?}", x.label, x.counts);
        assert_eq!(x.counts.len() >= 3, true);
        assert_eq!(x.marks.len(), 6);
        // The outline in the engrave frame (both on the outer face here).
        let f3 = &x.body_frame;
        let own: Vec<[f64; 2]> = x
            .body_outline
            .iter()
            .map(|q| {
                let w = add(add(f3.origin, add(mul(f3.x, q[0]), mul(f3.y, q[1]))), mul(cross(f3.x, f3.y), s.thickness));
                let d = [w[0] - x.number_frame.origin[0], w[1] - x.number_frame.origin[1], w[2] - x.number_frame.origin[2]];
                let fx = x.number_frame.x;
                let fy = x.number_frame.y;
                [d[0] * fx[0] + d[1] * fx[1] + d[2] * fx[2], d[0] * fy[0] + d[1] * fy[1] + d[2] * fy[2]]
            })
            .collect();
        for m in &x.marks {
            // Each line's far end is on the panel (it starts just outside its edge).
            assert!(inset_poly(&own, m[2]) > 0.0 && inset_poly(&own, m[3]) > 0.0, "{} line off the panel", x.label);
        }
        // (A panel too small for any number gets lines only.)
        if let Some((c, h)) = x.text {
            let b = text_box(&x.label, c, h);
            assert!(b.iter().all(|&q| inset_poly(&own, q) > 0.4), "{} number off the panel", x.label);
        }
    }
    p
}

fn cube() -> (Vec<V3>, Vec<[usize; 3]>) {
    let v: Vec<V3> = (0..8)
        .map(|i| [(i & 1) as f64 * 100.0, ((i >> 1) & 1) as f64 * 100.0, ((i >> 2) & 1) as f64 * 100.0])
        .collect();
    let f = vec![
        [0, 2, 1], [1, 2, 3], // bottom (z = 0), facing down
        [4, 5, 6], [5, 7, 6], // top
        [0, 1, 4], [1, 5, 4], // y = 0
        [2, 6, 3], [3, 6, 7], // y = 100
        [0, 4, 2], [2, 4, 6], // x = 0
        [1, 3, 5], [3, 7, 5], // x = 100
    ];
    (v, f)
}

/// An L-shaped block, 50 high, with an extra corner halfway along its first side (so the top L
/// has a corner in line, and that side is two triangles pairs on one plane).
fn l_block() -> (Vec<V3>, Vec<[usize; 3]>) {
    let l: [[f64; 2]; 7] = [
        [0.0, 0.0],
        [50.0, 0.0],
        [100.0, 0.0],
        [100.0, 40.0],
        [40.0, 40.0],
        [40.0, 100.0],
        [0.0, 100.0],
    ];
    let m = l.len();
    let mut v: Vec<V3> = Vec::new();
    for q in &l {
        v.push([q[0], q[1], 0.0]);
    }
    for q in &l {
        v.push([q[0], q[1], 50.0]);
    }
    let b = |i: usize| i % m;
    let t = |i: usize| m + i % m;
    let mut f = Vec::new();
    // Top and bottom: five triangles covering the L.
    for [x, y, z] in [[0, 1, 4], [1, 2, 3], [1, 3, 4], [0, 4, 6], [4, 5, 6]] {
        f.push([t(x), t(y), t(z)]);
        f.push([b(x), b(z), b(y)]);
    }
    for i in 0..m {
        f.push([b(i), b(i + 1), t(i + 1)]);
        f.push([b(i), t(i + 1), t(i)]);
    }
    (v, f)
}

#[test]
fn cube_faces_become_squares() {
    let (v, f) = cube();
    for side in [Side::Inside, Side::Outside, Side::Middle] {
        for corners in [Corners::Clip, Corners::PullBack] {
            let p = check(&v, &f, &settings(side, 0.5, corners));
            assert_eq!(p.panels.len(), 6);
            assert!(p.panels.iter().all(|x| x.triangles.len() == 2));
        }
    }
    // Without joining, twelve triangles.
    let mut s = settings(Side::Inside, 0.5, Corners::Clip);
    s.merge_coplanar = false;
    assert_eq!(plan(&v, &f, &s).panels.len(), 12);
}

#[test]
fn l_block_top_is_one_l_shaped_panel() {
    let (v, f) = l_block();
    for side in [Side::Inside, Side::Outside, Side::Middle] {
        for gap in [0.0, 0.5] {
            for corners in [Corners::Clip, Corners::PullBack] {
                let p = check(&v, &f, &settings(side, gap, corners));
                // Top, bottom and seven sides, the first of which joins two pairs.
                assert_eq!(p.panels.len(), 2 + 7 - 1, "{:?}", p.warnings);
                let top = p.panels.iter().find(|x| x.triangles.contains(&0)).unwrap();
                assert_eq!(top.triangles.len(), 5);
            }
        }
    }
}

#[test]
fn a_fold_is_never_joined() {
    // Two triangles 1° apart stay two panels; 0.02° apart (0.035 mm off) they join.
    for (deg, panels) in [(1.0f64, 2), (0.02, 1)] {
        let z = 100.0 * deg.to_radians().tan();
        let v = vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0], [100.0, 100.0, z]];
        let f = vec![[0, 1, 2], [1, 3, 2]];
        let p = plan(&v, &f, &settings(Side::Inside, 0.5, Corners::Clip));
        assert_eq!(p.panels.len(), panels, "{deg}°");
    }
}

/// TP_STL=mesh.stl (ASCII) cargo test --release --test merge -- --ignored --nocapture
#[test]
#[ignore]
fn stl_from_env() {
    let path = std::env::var("TP_STL").expect("TP_STL");
    let text = std::fs::read_to_string(path).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut v, mut f, mut cur): (Vec<V3>, Vec<[usize; 3]>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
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
    for side in [Side::Inside, Side::Outside, Side::Middle] {
        for corners in [Corners::Clip, Corners::PullBack] {
            let p = plan(&v, &f, &settings(side, 0.5, corners));
            let joined: Vec<usize> = p.panels.iter().filter(|x| x.triangles.len() > 1).map(|x| x.triangles.len()).collect();
            eprintln!("{side:?} {corners:?}: {} panels from {} triangles; joined {:?}; warnings {:?}", p.panels.len(), f.len(), joined, p.warnings);
            if std::env::var("TP_CHECK").is_ok() {
                check(&v, &f, &settings(side, 0.5, corners));
            }
        }
    }
}
