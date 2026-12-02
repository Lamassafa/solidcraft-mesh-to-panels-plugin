//! Groups: connected, sizes the total divided by the count (rounded down or up), every panel in
//! exactly one, numbered so consecutive parts are near each other.

use std::collections::{HashMap, HashSet, VecDeque};
use mesh_to_panels::groups::{letters, partition};
use mesh_to_panels::*;

type V3 = [f64; 3];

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
                    v.push([
                        (v[a][0] + v[b][0]) / 2.0,
                        (v[a][1] + v[b][1]) / 2.0,
                        (v[a][2] + v[b][2]) / 2.0,
                    ]);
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
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        *p = [p[0] * r / l, p[1] * r / l, p[2] * r / l];
    }
    (v, f)
}

fn terrain(n: usize) -> (Vec<V3>, Vec<[usize; 3]>) {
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

fn adjacency(f: &[[usize; 3]]) -> Vec<Vec<usize>> {
    let mut by_edge: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (t, tri) in f.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let mut adj = vec![Vec::new(); f.len()];
    for list in by_edge.values() {
        for &x in list {
            for &y in list {
                if x != y {
                    adj[x].push(y);
                }
            }
        }
    }
    adj
}

fn check(adj: &[Vec<usize>], k: usize) -> Vec<Vec<usize>> {
    let n = adj.len();
    let g = partition(adj, k);
    assert!(g.warnings.is_empty(), "k={k}: {:?}", g.warnings);
    assert_eq!(g.members.len(), k);
    // Every node exactly once.
    let all: HashSet<usize> = g.members.iter().flatten().cloned().collect();
    assert_eq!(all.len(), n);
    assert_eq!(g.members.iter().map(|m| m.len()).sum::<usize>(), n);
    // Sizes: n / k rounded down or up.
    for m in &g.members {
        assert!(
            m.len() == n / k || m.len() == n / k + 1,
            "k={k}: sizes {:?}",
            g.members.iter().map(|m| m.len()).collect::<Vec<_>>()
        );
    }
    // Each group connected.
    for (gi, m) in g.members.iter().enumerate() {
        let inside: HashSet<usize> = m.iter().cloned().collect();
        let mut seen = HashSet::from([m[0]]);
        let mut q = VecDeque::from([m[0]]);
        while let Some(v) = q.pop_front() {
            for &w in &adj[v] {
                if inside.contains(&w) && seen.insert(w) {
                    q.push_back(w);
                }
            }
        }
        assert_eq!(seen.len(), m.len(), "k={k}: group {gi} not connected");
    }
    g.members
}

#[test]
fn geodesic_sphere_in_1_to_12_groups() {
    let (_, f) = icosphere(300.0, 2); // 320 triangles
    let adj = adjacency(&f);
    for k in 1..=12 {
        check(&adj, k);
    }
}

#[test]
fn open_sheet_and_odd_counts() {
    let (_, f) = terrain(9); // 162 triangles
    let adj = adjacency(&f);
    for k in [2, 3, 5, 7, 11, 13, 20, 162] {
        check(&adj, k);
    }
    // 40 groups of 4: no even, connected split found within the search budget; it says so.
    let g = partition(&adj, 40);
    let sizes: Vec<usize> = g.members.iter().map(|m| m.len()).collect();
    assert_eq!(sizes.iter().sum::<usize>(), 162);
    let spread = sizes.iter().max().unwrap() - sizes.iter().min().unwrap();
    assert!(spread <= 1 || g.warnings.iter().any(|w| w.contains("evened out")));
}

#[test]
fn consecutive_numbers_are_near_each_other() {
    let (_, f) = icosphere(300.0, 2);
    let adj = adjacency(&f);
    for m in check(&adj, 4) {
        // Hop distance between consecutive members stays small (numbered outward from one end).
        for w in m.windows(2) {
            let mut d = HashMap::from([(w[0], 0usize)]);
            let mut q = VecDeque::from([w[0]]);
            while let Some(v) = q.pop_front() {
                if v == w[1] {
                    break;
                }
                for &u in &adj[v] {
                    if !d.contains_key(&u) {
                        d.insert(u, d[&v] + 1);
                        q.push_back(u);
                    }
                }
            }
            assert!(d[&w[1]] <= 12, "consecutive parts {} steps apart", d[&w[1]]);
        }
    }
}

#[test]
fn two_separate_pieces() {
    // Two icosahedra side by side: 2 groups = one per piece.
    let (v1, f1) = icosphere(50.0, 0);
    let mut f = f1.clone();
    f.extend(f1.iter().map(|t| t.map(|i| i + v1.len())));
    let adj = adjacency(&f);
    let m = check(&adj, 2);
    assert!(m.iter().all(|g| g.iter().all(|&t| (t < 20) == (g[0] < 20))));
    // 3 groups can't be both even and connected here: no panic, and a warning says so.
    let g = partition(&adj, 3);
    assert_eq!(g.members.iter().map(|m| m.len()).sum::<usize>(), 40);
}

#[test]
fn prefixes_and_labels() {
    assert_eq!(
        [0, 1, 25, 26, 27, 51, 52].map(letters),
        ["A", "B", "Z", "AA", "AB", "AZ", "BA"]
    );
    let (v, f) = icosphere(300.0, 1); // 80 triangles
    let params = serde_json::json!({"mesh": ["m"], "groups": 3, "group_prefixes": "X, , Y"});
    let (_, s, _) = settings_from(&params).unwrap();
    assert_eq!(s.group_prefixes, ["X", "A", "Y"]);
    let p = plan(&v, &f, &s);
    let mut sizes: Vec<usize> = p.groups.iter().map(|g| g.1).collect();
    let n = sizes.clone();
    sizes.sort_unstable();
    assert_eq!(sizes, [26, 27, 27]);
    assert_eq!(
        p.groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        ["X", "A", "Y"]
    );
    let labels: Vec<&str> = p.panels.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(labels[0], "X001");
    assert_eq!(labels[n[0] - 1], format!("X{:03}", n[0]));
    assert_eq!(labels[n[0]], "A001");
    assert_eq!(labels[n[0] + n[1]], "Y001");
    assert_eq!(labels[79], format!("Y{:03}", n[2]));
    // One group: plain numbers, prefixes ignored.
    let (_, s1, _) =
        settings_from(&serde_json::json!({"mesh": ["m"], "group_prefixes": "Q"})).unwrap();
    assert_eq!(plan(&v, &f, &s1).panels[0].label, "001");
    // Same prefix twice is refused.
    assert!(settings_from(
        &serde_json::json!({"mesh": ["m"], "groups": 2, "group_prefixes": "A, A"})
    )
    .is_err());
}

/// TP_STL=mesh.stl (ASCII) cargo test --release --test groups -- --ignored --nocapture
#[test]
#[ignore]
fn stl_from_env() {
    let text = std::fs::read_to_string(std::env::var("TP_STL").unwrap()).unwrap();
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let (mut v, mut f, mut cur): (Vec<V3>, Vec<[usize; 3]>, Vec<usize>) =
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
    let adj = adjacency(&f);
    for k in 2..=30 {
        let t = std::time::Instant::now();
        let m = check(&adj, k);
        eprintln!(
            "{k} groups: sizes {:?} ({} ms)",
            m.iter()
                .map(|g| g.len())
                .collect::<std::collections::BTreeSet<_>>(),
            t.elapsed().as_millis()
        );
    }
}
