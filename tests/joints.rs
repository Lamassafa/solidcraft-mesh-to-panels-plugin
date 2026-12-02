//! The panels as real square-edged prisms: no two may overlap, and across every shared edge
//! their nearest edge corners are exactly the gap apart.

use std::collections::{HashMap, HashSet};
use mesh_to_panels::plan::{distance, prism, separation, Frame, Solid};
use mesh_to_panels::*;

type V3 = [f64; 3];
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// The panel as a solid, rebuilt from what the plugin sketches: outline, frame and direction.
fn solid(p: &Panel, t: f64) -> Solid {
    let f: &Frame = &p.body_frame;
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
    prism(&pts, n, lo, hi)
}

fn check_joints(v: &[V3], f: &[[usize; 3]], side: Side, gap: f64) {
    for corners in [Corners::Clip, Corners::PullBack] {
        check_joints_t(v, f, side, gap, 4.0, corners);
    }
}

fn check_joints_t(v: &[V3], f: &[[usize; 3]], side: Side, gap: f64, t: f64, corners: Corners) {
    let s = Settings {
        sizing: Sizing::Fixed,
        thickness: t,
        gap,
        corners,
        side,
        prefix: "T".into(),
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
        number_face: Face::Inner,
        lines_face: Face::Inner,
        merge_coplanar: std::env::var("TP_MERGE").is_ok(),
    };
    let p = plan(v, f, &s);
    if std::env::var("TP_STL").is_err() {
        assert!(p.skipped_too_small.is_empty(), "{:?}", p.warnings);
    }
    let mut gaps: Vec<f64> = Vec::new();
    let prisms: HashMap<usize, Solid> =
        p.panels.iter().map(|x| (x.triangle, solid(x, t))).collect();
    // Triangles sharing a corner.
    let mut at_vertex: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, tri) in f.iter().enumerate() {
        for &c in tri {
            at_vertex.entry(c).or_default().push(i);
        }
    }
    let shares_edge = |a: usize, b: usize| f[a].iter().filter(|c| f[b].contains(c)).count() == 2;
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
    let (mut worst, mut edge_pairs, mut exact) = (f64::INFINITY, 0, 0);
    let mut widest: f64 = 0.0;
    for &(a, b) in &pairs {
        if !prisms.contains_key(&a) || !prisms.contains_key(&b) {
            continue;
        }
        let sep = separation(&prisms[&a], &prisms[&b]);
        worst = worst.min(sep);
        assert!(sep > -1e-5, "{side:?} {corners:?} gap {gap}: panels of triangles {a} and {b} (sharing {} corners) overlap by {:e} mm", f[a].iter().filter(|c| f[b].contains(c)).count(), -sep);
        let shared: Vec<usize> = f[a].iter().filter(|c| f[b].contains(c)).cloned().collect();
        if shared.len() == 2 {
            edge_pairs += 1;
            // Across a shared edge the two solids are exactly the gap apart (more where a whole
            // edge was pulled back for a corner).
            let nearest = distance(&prisms[&a], &prisms[&b]);
            assert!(
                nearest > gap - 1e-5,
                "{side:?} gap {gap}: edge {a}/{b} corners {nearest:.6} mm apart"
            );
            widest = widest.max(nearest);
            gaps.push(nearest - gap);
            if (nearest - gap).abs() < 1e-5 {
                exact += 1;
            }
        }
    }
    assert!(edge_pairs > 0);
    assert_eq!(p.corner_unresolved, 0, "{:?}", p.warnings);
    gaps.sort_by(f64::total_cmp);
    let over = |x: f64| gaps.iter().filter(|&&g| g > x).count();
    eprintln!("{side:?} {corners:?} gap {gap} — extra gap beyond the setting: >0.1 mm on {}, >0.5 mm on {}, >1 mm on {}, >3 mm on {} of {} edges; skipped {:?}",
        over(0.1), over(0.5), over(1.0), over(3.0), gaps.len(), p.skipped_too_small);
    // Panels meeting only at a corner are kept at least the gap apart too.
    for &(a, b) in &pairs {
        if !shares_edge(a, b) && prisms.contains_key(&a) && prisms.contains_key(&b) {
            let sep = distance(&prisms[&a], &prisms[&b]);
            assert!(
                sep > gap - 1e-5,
                "{side:?} gap {gap}: corner pair {a}/{b} only {sep:.5} mm apart"
            );
        }
    }
    for w in &p.warnings {
        if w.contains("twice the thickness") || w.contains("left out") {
            eprintln!("    warning: {w}");
        }
    }
    eprintln!(
        "{side:?} {corners:?} gap {gap}: widest edge gap {widest:.2} mm, {exact}/{edge_pairs} edges at exactly the gap, {} edges pulled back for corners, largest pull-back {:.3} mm, {} panels with clipped corners",
        p.corner_fixes, p.max_inset, p.panels.iter().filter(|x| x.body_outline.len() > 3).count()
    );
}

fn icosphere(r: f64, levels: usize) -> (Vec<V3>, Vec<[usize; 3]>) {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v: Vec<V3> = vec![
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ];
    let mut f: Vec<[usize; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..levels {
        let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
        let mut nf = Vec::new();
        for tri in &f {
            let mut m = |a: usize, b: usize| {
                *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    v.push(mul(add(v[a], v[b]), 0.5));
                    v.len() - 1
                })
            };
            let (ab, bc, ca) = (m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0]));
            nf.extend([
                [tri[0], ab, ca],
                [tri[1], bc, ab],
                [tri[2], ca, bc],
                [ab, bc, ca],
            ]);
        }
        f = nf;
    }
    for p in &mut v {
        *p = mul(*p, r / len(*p));
    }
    (v, f)
}

/// A bumpy closed surface: convex and concave joints mixed.
fn bumpy() -> (Vec<V3>, Vec<[usize; 3]>) {
    let (mut v, f) = icosphere(200.0, 2);
    for (i, p) in v.iter_mut().enumerate() {
        let k = 1.0 + 0.18 * ((i * 7919 % 13) as f64 / 13.0 - 0.5);
        *p = mul(*p, k);
    }
    (v, f)
}

/// An open wavy sheet: saddles, ridges and valleys.
fn terrain() -> (Vec<V3>, Vec<[usize; 3]>) {
    let n = 8;
    let mut v = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 * 40.0, j as f64 * 40.0);
            v.push([x, y, 25.0 * (x / 60.0).sin() * (y / 45.0).cos()]);
        }
    }
    let mut f = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            f.push([a, a + 1, a + n + 2]);
            f.push([a, a + n + 2, a + n + 1]);
        }
    }
    (v, f)
}

#[test]
fn panels_meet_edge_on_edge_without_overlap() {
    for (name, (v, f)) in [
        ("icosahedron", icosphere(80.0, 0)),
        ("geodesic", icosphere(300.0, 2)),
        ("bumpy", bumpy()),
        ("terrain", terrain()),
    ] {
        for side in [Side::Outside, Side::Inside, Side::Middle] {
            for gap in [0.0, 0.5] {
                eprint!("{name}: ");
                check_joints(&v, &f, side, gap);
            }
        }
    }
}

#[test]
fn flat_joint_is_just_the_gap() {
    // Two coplanar triangles: each edge pulled back half the gap.
    let v = vec![
        [0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0],
        [0.0, 100.0, 0.0],
        [100.0, 100.0, 0.0],
    ];
    let ins = mesh_to_panels::plan::joint_insets(&v, &[[0, 1, 2], [1, 3, 2]], -3.0, 0.0, 0.5);
    assert!((ins[0][1] - 0.25).abs() < 1e-9 && (ins[1][2] - 0.25).abs() < 1e-9);
    assert_eq!(ins[0][0], 0.0); // free edge
}

/// TP_STL=mesh.stl (ASCII) cargo test --release --test joints -- --ignored --nocapture
#[test]
#[ignore]
fn stl_from_env() {
    let path = std::env::var("TP_STL").expect("TP_STL");
    let text = std::fs::read_to_string(path).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut v, mut f, mut cur) = (Vec::new(), Vec::new(), Vec::new());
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
    let t: f64 = std::env::var("TP_T")
        .map(|x| x.parse().unwrap())
        .unwrap_or(5.0);
    for side in [Side::Outside, Side::Inside, Side::Middle] {
        for gap in [0.0, 0.5] {
            for corners in [Corners::Clip, Corners::PullBack] {
                check_joints_t(&v, &f, side, gap, t, corners);
            }
        }
    }
}

#[test]
fn pulled_back_past_itself_leaves_nothing() {
    // A thin triangle (inradius about 4 mm) with one edge pulled back 86 mm: nothing is left,
    // even though the three lines still meet in a (half-turned) triangle.
    let p = [[0.0, 0.0, 0.0], [90.0, 0.0, 0.0], [-120.0, 20.6, 0.0]];
    let n = [0.0, 0.0, 1.0];
    assert!(mesh_to_panels::plan::outline(p, n, [86.0, 16.0, 0.45], [0.0; 3]).is_none());
    assert!(mesh_to_panels::plan::outline(p, n, [0.5, 0.5, 0.5], [0.0; 3]).is_some());
}
