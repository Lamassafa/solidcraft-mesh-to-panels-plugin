use std::collections::HashMap;
use mesh_to_panels::plan::Frame;
use mesh_to_panels::*;

fn icosahedron(r: f64) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v = vec![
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
    for p in &mut v {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        *p = [p[0] / l * r, p[1] / l * r, p[2] / l * r];
    }
    let f = vec![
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
    (v, f)
}

/// Splits every triangle into four, pushing new corners onto the sphere.
fn subdivide(v: &mut Vec<[f64; 3]>, f: &[[usize; 3]], r: f64) -> Vec<[usize; 3]> {
    let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
    let mut m = |a: usize, b: usize, v: &mut Vec<[f64; 3]>| {
        *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let p = [
                (v[a][0] + v[b][0]) / 2.0,
                (v[a][1] + v[b][1]) / 2.0,
                (v[a][2] + v[b][2]) / 2.0,
            ];
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            v.push([p[0] / l * r, p[1] / l * r, p[2] / l * r]);
            v.len() - 1
        })
    };
    let mut out = Vec::new();
    for t in f {
        let (a, b, c) = (t[0], t[1], t[2]);
        let (ab, bc, ca) = (m(a, b, v), m(b, c, v), m(c, a, v));
        out.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
    }
    out
}

fn settings() -> Settings {
    Settings {
        sizing: Sizing::Fixed,
        thickness: 3.0,
        gap: 0.0,
        corners: Corners::Clip,
        side: Side::Outside,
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
        merge_coplanar: false,
    }
}

fn inside(q: [[f64; 2]; 3], p: [f64; 2], eps: f64) -> bool {
    let s =
        |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let (d0, d1, d2) = (s(q[0], q[1]), s(q[1], q[2]), s(q[2], q[0]));
    (d0 >= -eps && d1 >= -eps && d2 >= -eps) || (d0 <= eps && d1 <= eps && d2 <= eps)
}

fn check(v: &[[f64; 3]], f: &[[usize; 3]], s: &Settings) -> Plan {
    let p = plan(v, f, s);
    assert_eq!(p.panels.len(), f.len());
    for panel in &p.panels {
        let mut c = panel.counts.clone();
        c.sort();
        assert_eq!(c, [1, 2, 3], "{} counts", panel.label);
        assert_eq!(panel.marks.len(), 6);
        // Everything engraved lies on the triangle, in the engrave frame.
        let t = f[panel.triangle];
        // The triangle's corners in a face's frame, checking the face is the mesh plane or
        // offset from it by the thickness.
        let corners = |fr: &Frame| -> [[f64; 2]; 3] {
            let n = [
                fr.x[1] * fr.y[2] - fr.x[2] * fr.y[1],
                fr.x[2] * fr.y[0] - fr.x[0] * fr.y[2],
                fr.x[0] * fr.y[1] - fr.x[1] * fr.y[0],
            ];
            let q: Vec<[f64; 2]> = t
                .iter()
                .map(|&i| {
                    let d = [
                        v[i][0] - fr.origin[0],
                        v[i][1] - fr.origin[1],
                        v[i][2] - fr.origin[2],
                    ];
                    let off = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
                    assert!(
                        off.abs() < 1e-9 || (off.abs() - s.thickness).abs() < 1e-9,
                        "offset {off}"
                    );
                    [
                        d[0] * fr.x[0] + d[1] * fr.x[1] + d[2] * fr.x[2],
                        d[0] * fr.y[0] + d[1] * fr.y[1] + d[2] * fr.y[2],
                    ]
                })
                .collect();
            [q[0], q[1], q[2]]
        };
        let q = corners(&panel.number_frame);
        let ql = corners(&panel.lines_frame);
        // The panel's own outline (edges pulled back, corners maybe clipped) in the lines' frame.
        let own: Vec<[f64; 2]> = {
            let (bf, lf) = (&panel.body_frame, &panel.lines_frame);
            panel
                .body_outline
                .iter()
                .map(|q| {
                    let w = [0, 1, 2]
                        .map(|i| bf.origin[i] + bf.x[i] * q[0] + bf.y[i] * q[1] - lf.origin[i]);
                    [
                        w[0] * lf.x[0] + w[1] * lf.x[1] + w[2] * lf.x[2],
                        w[0] * lf.y[0] + w[1] * lf.y[1] + w[2] * lf.y[2],
                    ]
                })
                .collect()
        };
        // Upright: the longest edge on y = 0 and the triangle above it.
        assert!(
            q.iter().all(|p| p[1] > -1e-9),
            "{} below its baseline",
            panel.label
        );
        for m in &panel.marks {
            // The inner end is on the triangle, the outer end just past its edge.
            assert!(
                inside(ql, m[2], 1e-6) && inside(ql, m[3], 1e-6),
                "{} mark runs out",
                panel.label
            );
            assert!(
                mesh_to_panels::plan::inset_poly(&own, m[0]) < 0.0
                    || mesh_to_panels::plan::inset_poly(&own, m[1]) < 0.0,
                "{} mark doesn't reach its edge",
                panel.label
            );
        }
        if let Some((at, h)) = panel.text {
            assert!(h >= 1.0);
            let b = mesh_to_panels::plan::text_box(&panel.label, at, h);
            assert!(
                b.iter()
                    .all(|&c| mesh_to_panels::plan::inset(q, c) >= 0.49),
                "{} text off the panel",
                panel.label
            );
            for m in panel.marks.iter().filter(|_| panel.same_face()) {
                assert!(
                    !mesh_to_panels::plan::overlaps(&b, m, 0.49),
                    "{} text on a line",
                    panel.label
                );
            }
        }
    }
    p
}

#[test]
fn icosahedron_matches_every_edge() {
    let (v, f) = icosahedron(60.0);
    let p = check(&v, &f, &settings());
    assert_eq!(p.shared_edges, 30);
    assert_eq!(p.mismatched_edges, 0);
    assert_eq!(p.panels[0].label, "T001");
    assert_eq!(p.panels[19].label, "T020");
}

#[test]
fn geodesic_sphere_matches_every_edge() {
    let (mut v, f) = icosahedron(300.0);
    let f = subdivide(&mut v, &f, 300.0);
    let f = subdivide(&mut v, &f, 300.0);
    let f = subdivide(&mut v, &f, 300.0); // 1280 triangles
    let p = check(&v, &f, &settings());
    assert_eq!(p.shared_edges, 1920);
    assert_eq!(p.mismatched_edges, 0, "warnings: {:?}", p.warnings);
    // Shared edges carry the same count on both sides.
    let mut seen: HashMap<(usize, usize), u8> = HashMap::new();
    for panel in &p.panels {
        let t = f[panel.triangle];
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if let Some(c) = seen.insert((a.min(b), a.max(b)), panel.counts[k]) {
                assert_eq!(c, panel.counts[k]);
            }
        }
    }
}

#[test]
fn plain_numbering_and_outer_face() {
    let (v, f) = icosahedron(60.0);
    let mut s = settings();
    s.matching = false;
    s.number_face = Face::Outer;
    s.lines_face = Face::Outer;
    s.side = Side::Middle;
    let p = plan(&v, &f, &s);
    for panel in &p.panels {
        let mut c = panel.counts.clone();
        c.sort();
        assert_eq!(c, [1, 2, 3]);
    }
    let mut s2 = settings();
    s2.number_face = Face::Outer;
    s2.lines_face = Face::Outer;
    s2.side = Side::Inside;
    check(&v, &f, &s2);
}

#[test]
fn small_triangles_shrink_text_and_lines() {
    let v = vec![[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [0.0, 20.0, 0.0]];
    let p = check(&v, &[[0, 1, 2]], &settings());
    let (_, h) = p.panels[0].text.unwrap();
    assert!(h < 6.0);
    assert!(!p.warnings.is_empty());
}

#[test]
fn degenerate_triangles_are_skipped() {
    let v = vec![
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let p = plan(&v, &[[0, 1, 2], [0, 1, 3]], &settings());
    assert_eq!(p.panels.len(), 1);
    assert_eq!(p.skipped_degenerate, vec![0]);
    assert_eq!(p.panels[0].label, "T001");
}

#[test]
fn tiny_triangle_gets_lines_only() {
    let v = vec![[0.0, 0.0, 0.0], [12.0, 0.0, 0.0], [0.0, 8.0, 0.0]];
    let p = check(&v, &[[0, 1, 2]], &settings());
    assert!(p.panels[0].text.is_none());
}

#[test]
fn per_panel_sizing_scales_with_the_panel() {
    let v = vec![
        [0.0, 0.0, 0.0],
        [30.0, 0.0, 0.0],
        [12.0, 22.0, 0.0],
        [0.0, 0.0, 100.0],
        [600.0, 0.0, 100.0],
        [240.0, 440.0, 100.0],
    ];
    let mut s = settings();
    s.sizing = Sizing::PerPanel {
        number: 0.30,
        line: 0.15,
        min_text: 1.0,
        max_text: 1000.0,
    };
    let p = check(&v, &[[0, 1, 2], [3, 4, 5]], &s);
    let (small, big) = (&p.panels[0], &p.panels[1]);
    let (hs, hb) = (small.text.unwrap().1, big.text.unwrap().1);
    assert!(hb > 15.0 * hs && hb < 25.0 * hs, "text {hs} vs {hb}");
    let len =
        |m: &[[f64; 2]; 4]| ((m[2][0] - m[1][0]).powi(2) + (m[2][1] - m[1][1]).powi(2)).sqrt();
    let wid =
        |m: &[[f64; 2]; 4]| ((m[1][0] - m[0][0]).powi(2) + (m[1][1] - m[0][1]).powi(2)).sqrt();
    assert!(
        len(&big.marks[0]) > 15.0 * len(&small.marks[0]),
        "lines don't scale"
    );
    // The line width is the set width on every panel: a single laser line.
    for m in [&big.marks[0], &small.marks[0]] {
        assert!(
            (wid(m) - s.mark_width).abs() < 1e-9,
            "line width {}",
            wid(m)
        );
    }
}

#[test]
fn number_and_lines_on_different_faces() {
    let (v, f) = icosahedron(60.0);
    let mut s = settings();
    s.number_face = Face::Outer;
    s.lines_face = Face::Inner;
    let p = check(&v, &f, &s);
    let mut same = settings();
    same.number_face = Face::Outer;
    same.lines_face = Face::Outer;
    let q = check(&v, &f, &same);
    for (a, b) in p.panels.iter().zip(&q.panels) {
        assert!(!a.same_face() && b.same_face());
        // The lines' face is the mirror image: same y, x measured from the other end of the
        // longest edge, so each line's far end keeps its height above that edge.
        for (ma, mb) in a.marks.iter().zip(&b.marks) {
            assert!((ma[2][1] - mb[2][1]).abs() < 1e-9);
        }
        // Off the number's face, the lines never need to give way to it.
        assert!(a.text.unwrap().1 >= b.text.unwrap().1 - 1e-9);
    }
}

#[test]
fn per_panel_number_height_is_capped() {
    let v = vec![[0.0, 0.0, 0.0], [900.0, 0.0, 0.0], [450.0, 780.0, 0.0]];
    let mut s = settings();
    s.sizing = Sizing::PerPanel {
        number: 0.2,
        line: 0.12,
        min_text: 5.0,
        max_text: 15.0,
    };
    let p = check(&v, &[[0, 1, 2]], &s);
    assert_eq!(p.panels[0].text.unwrap().1, 15.0);
}

#[test]
fn placement_follows_occurrences() {
    use serde_json::json;
    use mesh_to_panels::{placement, transform_point};
    // The mesh's component 1 sits in component 2, which sits in the root (0); the panels go
    // in the root.
    let occ = |id: i64, comp: i64, parent: i64, t: [f64; 3], rot: bool| {
        let r = if rot {
            json!([
                [0.0, 1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t[0], t[1], t[2], 1.0]
            ])
        } else {
            json!([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t[0], t[1], t[2], 1.0]
            ])
        };
        json!({"id": id, "component": comp, "parent": parent, "name": format!("c{comp}"), "transform": r})
    };
    let list = json!({"active": 0, "components": [
        {"id": 0, "parent": null, "occurrences": []},
        {"id": 1, "parent": 2, "occurrences": [occ(5, 1, 2, [7.583, -5.973, 0.0], false)]},
        {"id": 2, "parent": 0, "occurrences": [occ(6, 2, 0, [100.0, 0.0, 0.0], true)]},
    ]});
    let (m, note) = placement(&list, 1).unwrap();
    assert!(note.is_none());
    // (0,0,0) → +(7.583, -5.973, 0) in 2 → rotated 90° about z → (5.973, 7.583, 0) → +100 in x.
    let p = transform_point(&m, [0.0, 0.0, 0.0]);
    assert!(
        (p[0] - 105.973).abs() < 1e-9 && (p[1] - 7.583).abs() < 1e-9 && p[2].abs() < 1e-9,
        "{p:?}"
    );
    // Panels made inside component 2 (active): only the inner placement applies.
    let mut l2 = list.clone();
    l2["active"] = json!(2);
    let p = transform_point(&placement(&l2, 1).unwrap().0, [1.0, 2.0, 3.0]);
    assert!(
        (p[0] - 8.583).abs() < 1e-9 && (p[1] - -3.973).abs() < 1e-9 && (p[2] - 3.0).abs() < 1e-9,
        "{p:?}"
    );
}
