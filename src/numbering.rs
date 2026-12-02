//! Which edge of each triangle gets 1, 2 or 3 lines.
//!
//! Every triangle carries the counts 1, 2 and 3, one per edge. With matching on, the plugin also
//! tries to give both sides of every shared edge the same count, so a panel's 2-line edge meets
//! its neighbour's 2-line edge. That is a 3-edge-colouring in which every triangle has all three
//! colours; it exists for most real meshes (for any planar triangulation it is equivalent to the
//! four-colour theorem) but not for all, so it is searched for with min-conflicts local search
//! and whatever cannot be matched is reported.

use std::collections::HashMap;

/// counts[t][k]: the number of lines on edge k of triangle t, where edge k runs from corner k to
/// corner (k + 1) % 3. Each row is a permutation of 1, 2, 3.
pub struct Numbering {
    pub counts: Vec<[u8; 3]>,
    /// Shared edges whose two sides carry different counts.
    pub mismatched_edges: usize,
    /// Edges shared by exactly two triangles.
    pub shared_edges: usize,
    /// Edges used by more than two triangles (not matched).
    pub non_manifold_edges: usize,
}

/// Small deterministic generator, so the same mesh always gets the same numbering.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// `longest[t]` is the edge that gets 1 line when matching is off (the text sits on it).
pub fn number_edges(tris: &[[usize; 3]], longest: &[usize], matching: bool) -> Numbering {
    let sides: Vec<[(usize, usize); 3]> = tris
        .iter()
        .map(|t| {
            [0, 1, 2].map(|k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                (a.min(b), a.max(b))
            })
        })
        .collect();
    number_sides(&sides, longest, matching)
}

/// `number_edges` for panels of any outline, given the three edges of each that carry lines,
/// as mesh-vertex keys (smaller first), in winding order.
pub fn number_sides(sides: &[[(usize, usize); 3]], longest: &[usize], matching: bool) -> Numbering {
    let tris = sides;
    // One variable per edge side, merged for edges shared by exactly two panels.
    let mut by_key: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for (t, side) in sides.iter().enumerate() {
        for k in 0..3 {
            by_key.entry(side[k]).or_default().push((t, k));
        }
    }
    let mut var_of = vec![[usize::MAX; 3]; tris.len()];
    let mut var_sides: Vec<Vec<(usize, usize)>> = Vec::new();
    let (mut shared, mut non_manifold) = (0, 0);
    let mut keys: Vec<_> = by_key.into_iter().collect();
    keys.sort_unstable_by_key(|(k, _)| *k);
    for (_, sides) in keys {
        match sides.len() {
            2 => {
                shared += 1;
                for &(t, k) in &sides {
                    var_of[t][k] = var_sides.len();
                }
                var_sides.push(sides);
            }
            n => {
                if n > 2 {
                    non_manifold += 1;
                }
                for &(t, k) in &sides {
                    var_of[t][k] = var_sides.len();
                    var_sides.push(vec![(t, k)]);
                }
            }
        }
    }

    // Start from the plain numbering: 1 on the longest edge, then 2 and 3 in winding order.
    let plain = |t: usize| {
        let mut c = [0u8; 3];
        for i in 0..3 {
            c[(longest[t] + i) % 3] = i as u8 + 1;
        }
        c
    };
    if !matching {
        return Numbering {
            counts: (0..tris.len()).map(plain).collect(),
            mismatched_edges: 0,
            shared_edges: shared,
            non_manifold_edges: non_manifold,
        };
    }

    let mut color = vec![0u8; var_sides.len()];
    for t in 0..tris.len() {
        let p = plain(t);
        for k in 0..3 {
            let v = var_of[t][k];
            if color[v] == 0 {
                color[v] = p[k];
            }
        }
    }
    let bad = |color: &[u8], t: usize| {
        let c = [
            color[var_of[t][0]],
            color[var_of[t][1]],
            color[var_of[t][2]],
        ];
        c[0] == c[1] || c[1] == c[2] || c[0] == c[2]
    };
    // The conflicted triangles, as a list with positions for O(1) add and remove.
    let mut conflicted: Vec<usize> = Vec::new();
    let mut pos = vec![usize::MAX; tris.len()];
    let refresh = |t: usize, color: &[u8], conflicted: &mut Vec<usize>, pos: &mut Vec<usize>| {
        let is_bad = bad(color, t);
        if is_bad && pos[t] == usize::MAX {
            pos[t] = conflicted.len();
            conflicted.push(t);
        } else if !is_bad && pos[t] != usize::MAX {
            let i = pos[t];
            let last = *conflicted.last().unwrap();
            conflicted.swap_remove(i);
            if last != t {
                pos[last] = i;
            }
            pos[t] = usize::MAX;
        }
    };
    for t in 0..tris.len() {
        refresh(t, &color, &mut conflicted, &mut pos);
    }

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let budget = 400 * tris.len() + 20_000;
    let mut steps = 0;
    while !conflicted.is_empty() && steps < budget {
        steps += 1;
        let t = conflicted[rng.below(conflicted.len())];
        // Best single recolouring of one of this triangle's edges.
        let mut best: Vec<(usize, u8)> = Vec::new();
        let mut best_delta = i32::MAX;
        for k in 0..3 {
            let v = var_of[t][k];
            let old = color[v];
            let before: i32 = var_sides[v]
                .iter()
                .map(|&(s, _)| bad(&color, s) as i32)
                .sum();
            for c in 1..=3u8 {
                if c == old {
                    continue;
                }
                color[v] = c;
                let after: i32 = var_sides[v]
                    .iter()
                    .map(|&(s, _)| bad(&color, s) as i32)
                    .sum();
                color[v] = old;
                let d = after - before;
                if d < best_delta {
                    best_delta = d;
                    best.clear();
                }
                if d == best_delta {
                    best.push((v, c));
                }
            }
        }
        // Mostly greedy, sometimes a random move to leave a plateau.
        let (v, c) = if rng.below(100) < 15 {
            let v = var_of[t][rng.below(3)];
            let c = (color[v] + rng.below(2) as u8) % 3 + 1;
            (v, c)
        } else {
            best[rng.below(best.len())]
        };
        color[v] = c;
        for &(s, _) in &var_sides[v] {
            refresh(s, &color, &mut conflicted, &mut pos);
        }
    }

    // Read the counts back. A triangle still in conflict keeps the counts it agrees with and
    // takes a free count on the rest, which leaves that edge unmatched with its neighbour.
    let mut counts = Vec::with_capacity(tris.len());
    for t in 0..tris.len() {
        let want = [
            color[var_of[t][0]],
            color[var_of[t][1]],
            color[var_of[t][2]],
        ];
        let mut best = plain(t);
        let mut best_score = -1;
        for perm in [
            [1, 2, 3],
            [1, 3, 2],
            [2, 1, 3],
            [2, 3, 1],
            [3, 1, 2],
            [3, 2, 1],
        ] {
            let score = (0..3).filter(|&k| perm[k] == want[k]).count() as i32;
            if score > best_score {
                best_score = score;
                best = perm;
            }
        }
        counts.push(best);
    }
    let mismatched = var_sides
        .iter()
        .filter(|s| s.len() == 2 && counts[s[0].0][s[0].1] != counts[s[1].0][s[1].1])
        .count();
    Numbering {
        counts,
        mismatched_edges: mismatched,
        shared_edges: shared,
        non_manifold_edges: non_manifold,
    }
}
