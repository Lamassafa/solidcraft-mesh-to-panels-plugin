//! Pure geometry: from a mesh and the user's settings to what to sketch for every panel.
//! No host calls here, so it is tested natively (`cargo test`).


pub type V3 = [f64; 3];
pub type V2 = [f64; 2];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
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
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / len(a))
}
fn len2(a: V2) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

/// A flat panel before it is cut: one mesh triangle, or several neighbouring triangles on one
/// plane joined into one piece.
#[derive(Clone, Debug)]
pub struct Facet {
    /// Indices of its triangles in the list given to `plan`.
    pub tris: Vec<usize>,
    /// Its outline: mesh vertex indices, counter-clockwise about `n` (edge k: corner k to k + 1).
    pub verts: Vec<usize>,
    /// Outward normal (along the triangles' winding).
    pub n: V3,
    /// Its corners, on its plane.
    pub pts: Vec<V3>,
    /// How far its mesh corners were moved to put them on one plane (0 for a triangle).
    pub dev: f64,
}

impl Facet {
    pub fn triangle(positions: &[V3], t: usize, tri: [usize; 3]) -> Facet {
        let p = tri.map(|i| positions[i]);
        Facet {
            tris: vec![t],
            verts: tri.to_vec(),
            n: unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))),
            pts: p.to_vec(),
            dev: 0.0,
        }
    }
    pub fn len(&self) -> usize {
        self.verts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.verts.is_empty()
    }
    /// The edge with mesh vertices (a, b) as a key, either way round.
    pub fn key(&self, k: usize) -> (usize, usize) {
        let (a, b) = (self.verts[k], self.verts[(k + 1) % self.len()]);
        (a.min(b), a.max(b))
    }
    pub fn area(&self) -> f64 {
        let m = self.len();
        let mut s = [0.0; 3];
        for i in 1..m - 1 {
            s = add(s, cross(sub(self.pts[i], self.pts[0]), sub(self.pts[i + 1], self.pts[0])));
        }
        dot(s, self.n) / 2.0
    }
    pub fn centroid(&self) -> V3 {
        let m = self.len();
        let (mut c, mut a) = ([0.0; 3], 0.0);
        for i in 1..m - 1 {
            let w = dot(cross(sub(self.pts[i], self.pts[0]), sub(self.pts[i + 1], self.pts[0])), self.n);
            c = add(c, mul(add(add(self.pts[0], self.pts[i]), self.pts[i + 1]), w / 3.0));
            a += w;
        }
        if a.abs() < 1e-12 {
            return self.pts[0];
        }
        mul(c, 1.0 / a)
    }
}

/// Joins neighbouring triangles that lie on one plane (within 0.5° and 0.05 mm) into one panel.
/// A group that would not make one simple outline (a hole, or a corner touched twice) stays as
/// separate triangles. Without `merge`, every triangle is its own panel.
pub fn facets(positions: &[V3], tris: &[[usize; 3]], merge: bool) -> Vec<Facet> {
    use std::collections::HashMap;
    let single: Vec<Facet> = tris
        .iter()
        .enumerate()
        .map(|(t, tri)| Facet::triangle(positions, t, *tri))
        .collect();
    if !merge {
        return single;
    }
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut by_edge: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (t, tri) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let cos_max = 0.5f64.to_radians().cos();
    let off_plane = |t: usize, q: V3| dot(sub(q, single[t].pts[0]), single[t].n).abs();
    let mut edges: Vec<_> = by_edge.iter().collect();
    edges.sort_unstable_by_key(|(k, _)| **k);
    for (_, list) in edges {
        if let [a, b] = list[..] {
            if dot(single[a].n, single[b].n) < cos_max {
                continue;
            }
            let far = |x: usize, y: usize| {
                tris[y].iter().map(|&i| off_plane(x, positions[i])).fold(0.0, f64::max)
            };
            if far(a, b) > PLANE_TOL || far(b, a) > PLANE_TOL {
                continue;
            }
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            if ra != rb {
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for t in 0..tris.len() {
        let r = root(&mut parent, t);
        members.entry(r).or_default().push(t);
    }
    let mut roots: Vec<usize> = members.keys().copied().collect();
    roots.sort_unstable();
    let mut out = Vec::new();
    for r in roots {
        let list = &members[&r];
        if list.len() == 1 {
            out.push(single[list[0]].clone());
            continue;
        }
        match join(positions, tris, list, &single) {
            Some(f) => out.push(f),
            None => out.extend(list.iter().map(|&t| single[t].clone())),
        }
    }
    // In order of their first triangle, so the result does not depend on hashing.
    out.sort_by_key(|f| f.tris[0]);
    out
}

/// How far off one plane a joined panel's corners may be, mm.
const PLANE_TOL: f64 = 0.05;

/// One outline for these coplanar triangles, or None (a hole, a pinch, a fold, off the plane).
fn join(positions: &[V3], tris: &[[usize; 3]], list: &[usize], single: &[Facet]) -> Option<Facet> {
    use std::collections::{HashMap, HashSet};
    let inside: HashSet<usize> = list.iter().copied().collect();
    let mut count: HashMap<(usize, usize), usize> = HashMap::new();
    for &t in list {
        for k in 0..3 {
            let (a, b) = (tris[t][k], tris[t][(k + 1) % 3]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let _ = inside;
    // Boundary edges, directed as their triangle winds.
    let mut next: HashMap<usize, usize> = HashMap::new();
    let mut boundary = 0;
    for &t in list {
        for k in 0..3 {
            let (a, b) = (tris[t][k], tris[t][(k + 1) % 3]);
            if count[&(a.min(b), a.max(b))] == 1 {
                if next.insert(a, b).is_some() {
                    return None; // a corner touched twice
                }
                boundary += 1;
            }
        }
    }
    let start = *next.keys().min()?;
    let mut verts = vec![start];
    let mut cur = next[&start];
    while cur != start {
        verts.push(cur);
        cur = *next.get(&cur)?;
        if verts.len() > boundary {
            return None;
        }
    }
    if verts.len() != boundary {
        return None; // more than one loop: a hole
    }
    // The plane: area-weighted normal through the area centroid.
    let mut nsum = [0.0; 3];
    let mut c = [0.0; 3];
    let mut a = 0.0;
    for &t in list {
        let f = &single[t];
        let w = f.area();
        nsum = add(nsum, mul(f.n, w));
        c = add(c, mul(f.centroid(), w));
        a += w;
    }
    let n = unit(nsum);
    let c = mul(c, 1.0 / a);
    let pts: Vec<V3> = verts
        .iter()
        .map(|&i| {
            let q = positions[i];
            sub(q, mul(n, dot(sub(q, c), n)))
        })
        .collect();
    // Every triangle's corners close to that plane.
    let mut dev: f64 = 0.0;
    for &t in list {
        for &i in &tris[t] {
            let off = dot(sub(positions[i], c), n).abs();
            if off > PLANE_TOL {
                return None;
            }
            dev = dev.max(off);
        }
    }
    let mut tris_sorted = list.to_vec();
    tris_sorted.sort_unstable();
    let f = Facet { tris: tris_sorted, verts, n, pts, dev };
    if f.area() <= 0.0 || !simple(&f.pts, n) {
        return None;
    }
    Some(f)
}

/// Whether a closed outline in a plane with normal `n` never crosses itself.
fn simple(p: &[V3], n: V3) -> bool {
    let m = p.len();
    let (x, y) = plane_axes(n);
    let q: Vec<V2> = p.iter().map(|v| [dot(*v, x), dot(*v, y)]).collect();
    let cross2 = |o: V2, a: V2, b: V2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let hit = |a: V2, b: V2, c: V2, d: V2| {
        let (d1, d2) = (cross2(c, d, a), cross2(c, d, b));
        let (d3, d4) = (cross2(a, b, c), cross2(a, b, d));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    };
    for i in 0..m {
        for j in i + 2..m {
            if i == 0 && j == m - 1 {
                continue;
            }
            if hit(q[i], q[(i + 1) % m], q[j], q[(j + 1) % m]) {
                return false;
            }
        }
    }
    true
}

/// Two unit axes in the plane square to `n` (x × y = n).
fn plane_axes(n: V3) -> (V3, V3) {
    let t = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(cross(t, n));
    (x, cross(n, x))
}

/// How far each triangle's edges are pulled back (edge k: corner k to k + 1) so that, at every
/// shared edge, the two square-edged panels only meet along a line: each is cut back to the
/// plane that bisects the joint, its nearer edge corner `gap / 2` from it. At a convex joint the
/// inner corners are the ones that meet, at a concave joint the outer ones. Free edges stay put.
/// `lo..hi` is the panel's slab along its normal.
pub fn joint_insets(
    positions: &[V3],
    tris: &[[usize; 3]],
    lo: f64,
    hi: f64,
    gap: f64,
) -> Vec<[f64; 3]> {
    let f: Vec<Facet> = tris
        .iter()
        .enumerate()
        .map(|(t, tri)| Facet::triangle(positions, t, *tri))
        .collect();
    facet_insets(&f, lo, hi, gap)
        .into_iter()
        .map(|d| [d[0], d[1], d[2]])
        .collect()
}

/// `joint_insets` for panels of any outline: per panel, how far each of its edges is pulled back.
pub fn facet_insets(facets: &[Facet], lo: f64, hi: f64, gap: f64) -> Vec<Vec<f64>> {
    use std::collections::HashMap;
    let mut sides: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for (t, f) in facets.iter().enumerate() {
        for k in 0..f.len() {
            sides.entry(f.key(k)).or_default().push((t, k));
        }
    }
    // A panel's normal and in-plane direction into it, square to edge k.
    let frame = |t: usize, k: usize| -> (V3, V3) {
        let f = &facets[t];
        let e = unit(sub(f.pts[(k + 1) % f.len()], f.pts[k]));
        (f.n, cross(f.n, e))
    };
    let mut out: Vec<Vec<f64>> = facets.iter().map(|f| vec![0.0; f.len()]).collect();
    for list in sides.values() {
        for &(t, k) in list {
            let (na, ua) = frame(t, k);
            let mut d: f64 = 0.0;
            for &(o, ko) in list {
                if o == t {
                    continue;
                }
                let (_, ub) = frame(o, ko);
                let diff = sub(ua, ub);
                if len(diff) < 1e-9 {
                    // Folded flat onto each other: no plane between them. Keep the panel's
                    // thickness away at least; the overlap check in the result reports it.
                    d = d.max(hi - lo + gap);
                    continue;
                }
                let m = unit(diff); // the bisecting plane's normal, towards this panel
                let um = dot(ua, m);
                for w in [lo, hi] {
                    d = d.max((gap / 2.0 - w * dot(na, m)) / um);
                }
                // Corners moved onto a joined panel's plane: keep that much further back.
                let moved = facets[t].dev + facets[o].dev;
                if moved > 0.0 {
                    d += moved / um.abs().max(0.05);
                }
            }
            out[t][k] = d;
        }
    }
    out
}

/// How panels that meet only at a corner are kept apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    /// Cut a small piece off the clashing corner, square to its bisector. Edges keep the gap.
    Clip,
    /// Pull back a whole edge at that corner. Panels stay triangles; that joint's gap grows.
    PullBack,
}

/// A panel's outline in its mesh plane, in winding order.
#[derive(Clone, Debug)]
pub struct Outline {
    pub pts: Vec<V3>,
    /// The corners once the edges are pulled back (before any corner is clipped). A corner
    /// between two edges in line that are pulled back by different amounts is a step: its
    /// two points are the end of one edge and the start of the next.
    pub base: Vec<V3>,
    /// What is left of each edge k (corner k to k + 1) once the corners are clipped.
    pub edges: Vec<[V3; 2]>,
}

/// The triangle with edge k pulled back `d[k]`, then corner c cut `clip[c]` in from its tip,
/// square to its bisector. None when not enough is left (an edge under 1 mm, or no area).
pub fn outline(p: [V3; 3], n: V3, d: [f64; 3], clip: [f64; 3]) -> Option<Outline> {
    outline_poly(&p, n, &d, &clip)
}

/// `outline` for any outline, counter-clockwise about `n`: edge k pulled back `d[k]`, convex
/// corner c clipped `clip[c]`. None when not enough is left: an edge gone (under 1 mm on a
/// triangle), a crossing, or a sliver.
pub fn outline_poly(p: &[V3], n: V3, d: &[f64], clip: &[f64]) -> Option<Outline> {
    let m = p.len();
    let (starts, ends) = shrink_poly(p, n, d)?;
    let dir = |k: usize| unit(sub(p[(k + 1) % m], p[k]));
    // How far along each edge, from corner c, its clip reaches.
    let mut reach = vec![0.0; m];
    for c in 0..m {
        if clip[c] <= 0.0 {
            continue;
        }
        let a = dir(c);
        let b = mul(dir((c + m - 1) % m), -1.0);
        // Only a convex corner, not one in line or turned in, can be clipped.
        if dot(cross(mul(b, -1.0), a), n) <= 1e-6 {
            return None;
        }
        let half_cos = dot(a, unit(add(a, b)));
        reach[c] = clip[c] / half_cos;
    }
    let min_len = if m == 3 { 1.0 } else { 1e-3 };
    let mut edges = Vec::with_capacity(m);
    for k in 0..m {
        let (a, b) = (starts[k], ends[k]);
        let l = len(sub(b, a));
        if l - reach[k] - reach[(k + 1) % m] < min_len {
            return None;
        }
        let e = mul(sub(b, a), 1.0 / l);
        edges.push([add(a, mul(e, reach[k])), sub(b, mul(e, reach[(k + 1) % m]))]);
    }
    let mut pts: Vec<V3> = Vec::new();
    for e in &edges {
        for q in e {
            if pts.last().map_or(true, |l| len(sub(*l, *q)) > 1e-9) {
                pts.push(*q);
            }
        }
    }
    if len(sub(pts[0], *pts.last().unwrap())) <= 1e-9 {
        pts.pop();
    }
    if m > 3 && !simple(&pts, n) {
        return None;
    }
    let mut base: Vec<V3> = Vec::new();
    for k in 0..m {
        for q in [starts[k], ends[k]] {
            if base.last().map_or(true, |l| len(sub(*l, q)) > 1e-9) {
                base.push(q);
            }
        }
    }
    if len(sub(base[0], *base.last().unwrap())) <= 1e-9 {
        base.pop();
    }
    Some(Outline { pts, base, edges })
}

/// Each edge k of the outline moved `d[k]` inward in its plane: where each edge now starts and
/// ends. None when an edge turns round (pulled back past its neighbours) or it leaves a sliver.
fn shrink_poly(p: &[V3], n: V3, d: &[f64]) -> Option<(Vec<V3>, Vec<V3>)> {
    let m = p.len();
    let dir = |k: usize| unit(sub(p[(k + 1) % m], p[k]));
    // Each edge as a line: a point on it and its direction; inward is n × direction.
    let line = |k: usize| -> (V3, V3, V3) {
        let e = dir(k);
        let u = cross(n, e);
        (add(p[k], mul(u, d[k])), e, u)
    };
    let (mut starts, mut ends) = (vec![[0.0; 3]; m], vec![[0.0; 3]; m]);
    for c in 0..m {
        // Corner c is where edge c - 1 and edge c meet.
        let (a, ea, ua) = line((c + m - 1) % m);
        let (b, eb, ub) = line(c);
        let sin = dot(cross(ea, eb), n);
        if sin.abs() < 1e-9 && dot(ea, eb) > 0.0 {
            // In line: the same point, or a step between two pull-backs.
            ends[(c + m - 1) % m] = add(p[c], mul(ua, d[(c + m - 1) % m]));
            starts[c] = add(p[c], mul(ub, d[c]));
            continue;
        }
        // a + s·ea lies on line c: (a + s·ea − b)·ub = 0.
        let den = dot(ea, ub);
        if den.abs() < 1e-12 {
            return None;
        }
        let s = dot(sub(b, a), ub) / den;
        let q = add(a, mul(ea, s));
        ends[(c + m - 1) % m] = q;
        starts[c] = q;
    }
    // Pulled back past each other, the lines meet again turned round: check every edge still
    // runs the original way.
    for k in 0..m {
        if dot(sub(ends[k], starts[k]), sub(p[(k + 1) % m], p[k])) <= 0.0 {
            return None;
        }
    }
    // Not a sliver under 0.5 mm across.
    let mut pts = Vec::with_capacity(2 * m);
    for k in 0..m {
        pts.push(starts[k]);
        pts.push(ends[k]);
    }
    let mut area2 = 0.0;
    for i in 1..pts.len() - 1 {
        area2 += dot(cross(sub(pts[i], pts[0]), sub(pts[i + 1], pts[0])), n);
    }
    let longest = (0..m)
        .map(|k| len(sub(ends[k], starts[k])))
        .fold(0.0, f64::max);
    if area2 <= 0.0 || area2 / longest < 0.5 {
        return None;
    }
    Some((starts, ends))
}

/// A panel as convex pieces (one when its outline is convex): its outline split into
/// triangles where it turns inward.
pub fn pieces(outline: &[V3], n: V3, lo: f64, hi: f64) -> Vec<Solid> {
    let m = outline.len();
    let convex = (0..m).all(|i| {
        let (a, b, c) = (outline[i], outline[(i + 1) % m], outline[(i + 2) % m]);
        dot(cross(sub(b, a), sub(c, b)), n) >= -1e-9
    });
    if convex {
        return vec![prism(outline, n, lo, hi)];
    }
    ear_clip(outline, n)
        .into_iter()
        .map(|t| prism(&[outline[t[0]], outline[t[1]], outline[t[2]]], n, lo, hi))
        .collect()
}

/// Triangles covering a simple outline, counter-clockwise about `n` (ear clipping).
pub fn ear_clip(p: &[V3], n: V3) -> Vec<[usize; 3]> {
    let (x, y) = plane_axes(n);
    let q: Vec<V2> = p.iter().map(|v| [dot(*v, x), dot(*v, y)]).collect();
    let cross2 = |o: V2, a: V2, b: V2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut idx: Vec<usize> = (0..p.len()).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * p.len() * p.len() {
        guard += 1;
        let m = idx.len();
        let mut cut = None;
        for i in 0..m {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            if cross2(q[a], q[b], q[c]) <= 1e-12 {
                continue; // not convex here
            }
            let inside = idx.iter().any(|&j| {
                j != a && j != b && j != c && {
                    let (d1, d2, d3) = (cross2(q[a], q[b], q[j]), cross2(q[b], q[c], q[j]), cross2(q[c], q[a], q[j]));
                    d1 >= -1e-12 && d2 >= -1e-12 && d3 >= -1e-12
                }
            });
            if !inside {
                cut = Some(i);
                break;
            }
        }
        let i = match cut {
            Some(i) => i,
            None => 0, // degenerate: clip anyway
        };
        let m = idx.len();
        out.push([idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]]);
        idx.remove(i);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The distance between two panels given as convex pieces (minus their overlap when they do).
pub fn pieces_distance(a: &[Solid], b: &[Solid]) -> f64 {
    let mut best = f64::INFINITY;
    for x in a {
        for y in b {
            best = best.min(distance(x, y));
        }
    }
    best
}

/// A panel as a solid: its outline at both sides of its slab (bottom, then top).
#[derive(Clone, Debug)]
pub struct Solid {
    pub bottom: Vec<V3>,
    pub top: Vec<V3>,
}

pub fn prism(outline: &[V3], n: V3, lo: f64, hi: f64) -> Solid {
    Solid {
        bottom: outline.iter().map(|p| add(*p, mul(n, lo))).collect(),
        top: outline.iter().map(|p| add(*p, mul(n, hi))).collect(),
    }
}

impl Solid {
    fn points(&self) -> impl Iterator<Item = &V3> {
        self.bottom.iter().chain(self.top.iter())
    }
    fn edges(&self) -> Vec<[V3; 2]> {
        let m = self.bottom.len();
        let mut out = Vec::with_capacity(3 * m);
        for i in 0..m {
            let j = (i + 1) % m;
            out.push([self.bottom[i], self.bottom[j]]);
            out.push([self.top[i], self.top[j]]);
            out.push([self.bottom[i], self.top[i]]);
        }
        out
    }
    fn triangles(&self) -> Vec<[V3; 3]> {
        let m = self.bottom.len();
        let mut out = Vec::new();
        for i in 1..m - 1 {
            out.push([self.bottom[0], self.bottom[i], self.bottom[i + 1]]);
            out.push([self.top[0], self.top[i], self.top[i + 1]]);
        }
        for i in 0..m {
            let j = (i + 1) % m;
            out.push([self.bottom[i], self.bottom[j], self.top[j]]);
            out.push([self.bottom[i], self.top[j], self.top[i]]);
        }
        out
    }
    /// Face normals and edge directions, for separating axes.
    fn axes(&self) -> (Vec<V3>, Vec<V3>) {
        let b = &self.bottom;
        let up = sub(self.top[0], b[0]);
        let n = if len(up) > 1e-12 {
            up
        } else {
            cross(sub(b[1], b[0]), sub(b[2], b[0]))
        };
        let mut faces = vec![n];
        let mut dirs = vec![n];
        for i in 0..b.len() {
            let e = sub(b[(i + 1) % b.len()], b[i]);
            faces.push(cross(e, n));
            dirs.push(e);
        }
        (faces, dirs)
    }
}

/// How far apart two panels are along their best separating axis: a lower bound on their
/// distance when positive, minus their overlap when negative (exact for convex solids).
pub fn separation(a: &Solid, b: &Solid) -> f64 {
    let (fa, ea) = a.axes();
    let (fb, eb) = b.axes();
    let mut best = f64::NEG_INFINITY;
    let mut try_axis = |ax: V3| {
        let l = len(ax);
        if l < 1e-9 {
            return;
        }
        let ax = mul(ax, 1.0 / l);
        let range = |s: &Solid| {
            s.points()
                .map(|v| dot(*v, ax))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x), hi.max(x))
                })
        };
        let ((a0, a1), (b0, b1)) = (range(a), range(b));
        best = best.max((b0 - a1).max(a0 - b1));
    };
    for ax in fa.iter().chain(fb.iter()) {
        try_axis(*ax);
    }
    for x in &ea {
        for y in &eb {
            try_axis(cross(*x, *y));
        }
    }
    best
}

/// Distance from point p to triangle abc (Ericson, Real-Time Collision Detection 5.1.5).
fn point_triangle(p: V3, a: V3, b: V3, c: V3) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return len(ap);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return len(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return len(sub(p, add(a, mul(ab, d1 / (d1 - d3)))));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return len(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return len(sub(p, add(a, mul(ac, d2 / (d2 - d6)))));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return len(sub(p, add(b, mul(sub(c, b), w))));
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    len(sub(p, add(a, add(mul(ab, v), mul(ac, w)))))
}

/// Distance between segments ab and cd.
fn segment_segment(a: V3, b: V3, c: V3, d: V3) -> f64 {
    let (d1, d2, r) = (sub(b, a), sub(d, c), sub(a, c));
    let (aa, ee, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let (s, t);
    if aa < 1e-30 && ee < 1e-30 {
        return len(r);
    }
    if aa < 1e-30 {
        s = 0.0;
        t = (f / ee).clamp(0.0, 1.0);
    } else {
        let cc = dot(d1, r);
        if ee < 1e-30 {
            t = 0.0;
            s = (-cc / aa).clamp(0.0, 1.0);
        } else {
            let bb = dot(d1, d2);
            let den = aa * ee - bb * bb;
            let mut s0 = if den > 1e-30 {
                ((bb * f - cc * ee) / den).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (bb * s0 + f) / ee;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-cc / aa).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((bb - cc) / aa).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    len(sub(add(a, mul(d1, s)), add(c, mul(d2, t))))
}

/// The distance between two panels, or minus their overlap when they overlap.
pub fn distance(a: &Solid, b: &Solid) -> f64 {
    let sep = separation(a, b);
    if sep <= 0.0 {
        return sep;
    }
    // Apart: the closest points are a corner on a face, or two edges.
    let mut best = f64::INFINITY;
    for (p, q) in [(a, b), (b, a)] {
        let faces = q.triangles();
        for v in p.points() {
            for f in &faces {
                best = best.min(point_triangle(*v, f[0], f[1], f[2]));
            }
        }
    }
    let (ea, eb) = (a.edges(), b.edges());
    for e in &ea {
        for g in &eb {
            best = best.min(segment_segment(e[0], e[1], g[0], g[1]));
        }
    }
    best.max(sep)
}

/// Panels that share only a corner can still collide where several converge (the inner corners
/// at a pointed convex vertex). Until every such pair is at least `gap` apart, take the single
/// change that clears the pair best: clip that corner off one of the two panels, or pull back
/// one of the two edges meeting there. Returns how many corners or edges were changed, and how
/// many pairs are still too close.
#[allow(clippy::too_many_arguments)]
pub fn clear_corners(
    facets: &[Facet],
    insets: &mut [Vec<f64>],
    clips: &mut [Vec<f64>],
    lo: f64,
    hi: f64,
    gap: f64,
    mode: Corners,
) -> (usize, usize) {
    use std::collections::{HashMap, HashSet};
    let solid = |t: usize, d: &[f64], c: &[f64]| {
        let f = &facets[t];
        outline_poly(&f.pts, f.n, d, c).map(|o| pieces(&o.pts, f.n, lo, hi))
    };
    let mut at_vertex: HashMap<usize, Vec<usize>> = HashMap::new();
    for (t, f) in facets.iter().enumerate() {
        for &c in &f.verts {
            at_vertex.entry(c).or_default().push(t);
        }
    }
    let keys: Vec<HashSet<(usize, usize)>> = facets
        .iter()
        .map(|f| (0..f.len()).map(|k| f.key(k)).collect())
        .collect();
    // Pairs sharing a corner but no edge, with that corner.
    let mut pairs = Vec::new();
    for (&c, list) in &at_vertex {
        for (i, &a) in list.iter().enumerate() {
            for &b in &list[i + 1..] {
                if keys[a].is_disjoint(&keys[b]) {
                    pairs.push((a.min(b), a.max(b), c));
                }
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let mut solids: Vec<Option<Vec<Solid>>> = (0..facets.len())
        .map(|t| solid(t, &insets[t], &clips[t]))
        .collect();
    let mut changed_parts: HashSet<(usize, usize)> = HashSet::new();
    for _round in 0..300 {
        let mut changed = false;
        for &(a, b, c) in &pairs {
            let (Some(pa), Some(pb)) = (&solids[a], &solids[b]) else {
                continue;
            };
            let sep = pieces_distance(pa, pb);
            if sep >= gap - 1e-7 {
                continue;
            }
            // For each candidate change (clip this corner off one of the panels, or pull back
            // one of the edges meeting there), find the smallest amount that clears the pair:
            // double until clear, then halve the bracket. Take the candidate needing least;
            // clips first in Clip mode. If nothing clears it, take the one that helps most and
            // go round again.
            let target = gap + 1e-5;
            let shortfall = target - sep;
            // (needed amount or MAX when not cleared, distance reached, panel, part, is clip,
            // insets, clips, solid)
            type Cand = (f64, f64, usize, usize, bool, Vec<f64>, Vec<f64>, Vec<Solid>);
            let mut best: Option<Cand> = None;
            let passes: &[Corners] = match mode {
                Corners::Clip => &[Corners::Clip, Corners::PullBack],
                Corners::PullBack => &[Corners::PullBack],
            };
            for &how in passes {
                if best.as_ref().map_or(false, |b| b.0 < f64::MAX) {
                    break;
                }
                for t in [a, b] {
                    let m = facets[t].len();
                    let k = facets[t].verts.iter().position(|&x| x == c).unwrap();
                    let other = if t == a { pb } else { pa };
                    let parts: Vec<usize> = match how {
                        Corners::Clip => vec![k],
                        Corners::PullBack => vec![k, (k + m - 1) % m],
                    };
                    for part in parts {
                        let apply = |amount: f64| -> (Vec<f64>, Vec<f64>) {
                            let (mut d, mut cl) = (insets[t].clone(), clips[t].clone());
                            match how {
                                Corners::Clip => cl[part] += amount,
                                Corners::PullBack => d[part] += amount,
                            }
                            (d, cl)
                        };
                        let eval = |amount: f64| -> Option<(f64, Vec<Solid>)> {
                            let (d, cl) = apply(amount);
                            solid(t, &d, &cl).map(|so| (pieces_distance(&so, other), so))
                        };
                        // Bracket: double from the shortfall.
                        let (mut lo_a, mut hi_a) = (0.0, shortfall.max(1e-4));
                        let mut partial: Option<(f64, f64)> = None; // (amount, distance)
                        let mut cleared = false;
                        for _ in 0..12 {
                            match eval(hi_a) {
                                Some((dist, _)) if dist >= target => {
                                    cleared = true;
                                    break;
                                }
                                Some((dist, _)) => {
                                    if partial.map_or(true, |p| dist > p.1) {
                                        partial = Some((hi_a, dist));
                                    }
                                    lo_a = hi_a;
                                    hi_a *= 2.0;
                                }
                                None => break, // the panel would vanish
                            }
                        }
                        let is_clip = how == Corners::Clip;
                        if cleared {
                            for _ in 0..25 {
                                let mid = (lo_a + hi_a) / 2.0;
                                match eval(mid) {
                                    Some((dist, _)) if dist >= target => hi_a = mid,
                                    _ => lo_a = mid,
                                }
                            }
                            let (dist, so) = eval(hi_a).unwrap();
                            let (d, cl) = apply(hi_a);
                            if best.as_ref().map_or(true, |b| hi_a < b.0) {
                                best = Some((hi_a, dist, t, part, is_clip, d, cl, so));
                            }
                        } else if let Some((amount, dist)) = partial {
                            if best
                                .as_ref()
                                .map_or(true, |b| b.0 == f64::MAX && dist > b.1)
                            {
                                let (d, cl) = apply(amount);
                                let so = eval(amount).unwrap().1;
                                best = Some((f64::MAX, dist, t, part, is_clip, d, cl, so));
                            }
                        }
                    }
                }
            }
            if let Some((_, _, t, part, is_clip, d, cl, sol)) = best {
                insets[t] = d;
                clips[t] = cl;
                solids[t] = Some(sol);
                let _ = is_clip;
                changed_parts.insert((t, part));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let unresolved = pairs
        .iter()
        .filter(|&&(a, b, _)| match (&solids[a], &solids[b]) {
            (Some(pa), Some(pb)) => pieces_distance(pa, pb) < gap - 1e-5,
            _ => false,
        })
        .count();
    (changed_parts.len(), unresolved)
}

/// How far a ray from `o` along unit `d` goes before it first crosses polygon `poly`.
fn ray_exit_poly(o: V2, d: V2, poly: &[V2]) -> f64 {
    (0..poly.len())
        .map(|i| {
            ray_exit(
                o,
                d,
                [poly[i], poly[(i + 1) % poly.len()]],
                [poly[i], poly[i]],
            )
        })
        .fold(f64::INFINITY, f64::min)
}

/// How far `p` is inside polygon `poly` (any simple outline; negative outside): its distance
/// to the outline, signed.
pub fn inset_poly(poly: &[V2], p: V2) -> f64 {
    let m = poly.len();
    let mut inside = false;
    let mut best = f64::INFINITY;
    for i in 0..m {
        let (a, b) = (poly[i], poly[(i + 1) % m]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
        let e = [b[0] - a[0], b[1] - a[1]];
        let l2 = e[0] * e[0] + e[1] * e[1];
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + e[0] * t - p[0], a[1] + e[1] * t - p[1]];
        best = best.min(len2(q));
    }
    if inside {
        best
    } else {
        -best
    }
}

/// How far a ray from `o` along unit `d` goes before it leaves through segment `s1` or `s2`.
fn ray_exit(o: V2, d: V2, s1: [V2; 2], s2: [V2; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for [a, b] in [s1, s2] {
        let e = [b[0] - a[0], b[1] - a[1]];
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-12 {
            continue;
        }
        let w = [a[0] - o[0], a[1] - o[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let u = (w[0] * d[1] - w[1] * d[0]) / den;
        if t > 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) {
            best = best.min(t);
        }
    }
    best
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    /// The mesh is the panels' outside face; they grow against the triangle normal.
    Outside,
    /// The mesh is the panels' inside face; they grow along the normal.
    Inside,
    Middle,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Face {
    Outer,
    Inner,
}

/// The engraving sizes of one panel.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub text_height: f64,
    pub mark_length: f64,
    pub mark_spacing: f64,
    pub mark_width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sizing {
    /// The same millimetre sizes on every panel (`text_height`, `mark_*` in Settings).
    Fixed,
    /// Number height as a fraction of the panel's incircle diameter and line length as a
    /// fraction of three times its inradius (a triangle's height, when equilateral). Line width
    /// and gap follow the length.
    PerPanel {
        number: f64,
        line: f64,
        min_text: f64,
        max_text: f64,
    },
}

impl Settings {
    pub fn sizes_for(&self, inradius: f64) -> Sizes {
        match self.sizing {
            Sizing::Fixed => Sizes {
                text_height: self.text_height,
                mark_length: self.mark_length,
                mark_spacing: self.mark_spacing,
                mark_width: self.mark_width,
            },
            Sizing::PerPanel {
                number,
                line,
                min_text,
                max_text,
            } => {
                // Never under 4 mm long (still clipped to the panel). The width stays the set
                // line width (a single laser line); the gap between a group's lines grows with
                // the length, but is at least 3 widths.
                let mark_length = (line * 3.0 * inradius).max(4.0);
                let mark_width = self.mark_width;
                Sizes {
                    // At least the minimum: the placement still shrinks it where it can't fit.
                    text_height: (number * 2.0 * inradius).max(min_text).min(max_text),
                    mark_length,
                    mark_spacing: (mark_length / 6.0).max(3.0 * mark_width),
                    mark_width,
                }
            }
        }
    }
}

pub struct Settings {
    pub sizing: Sizing,
    pub thickness: f64,
    /// Clearance between neighbouring panels at their closest point, mm.
    pub gap: f64,
    pub corners: Corners,
    pub side: Side,
    pub prefix: String,
    pub start: u64,
    /// How many groups of neighbouring panels to make (1: no groups).
    pub groups: usize,
    /// One prefix per group (used when `groups` > 1).
    pub group_prefixes: Vec<String>,
    pub digits: usize,
    pub text_height: f64,
    pub mark_length: f64,
    pub mark_spacing: f64,
    pub mark_width: f64,
    pub matching: bool,
    pub engrave_depth: f64,
    pub number_face: Face,
    pub lines_face: Face,
    /// Join neighbouring triangles on one plane into one panel.
    pub merge_coplanar: bool,
}

/// A sketch plane: origin and axes in world mm. Its normal is x × y.
#[derive(Debug, Clone)]
pub struct Frame {
    pub origin: V3,
    pub x: V3,
    pub y: V3,
}

#[derive(Debug, Clone)]
pub struct Panel {
    pub label: String,
    /// Mesh triangle index (the first, when the panel joins several).
    pub triangle: usize,
    /// Every mesh triangle the panel covers (several when flat neighbours were joined).
    pub triangles: Vec<usize>,
    /// The panel's group (0 when not grouped).
    pub group: usize,
    /// Plane of the mesh triangle, normal outward (along the triangle's winding).
    pub body_frame: Frame,
    /// The panel's outline in `body_frame`: its corners, more where corners are clipped.
    pub body_outline: Vec<V2>,
    /// "negative", "positive" or "symmetric" along the body frame's normal.
    pub body_direction: &'static str,
    /// Plane of the engraved face, normal pointing out of the panel.
    /// Plane of the face the number is on, normal pointing out of the panel, x along the longest
    /// edge so the number reads upright with that edge at the bottom.
    pub number_frame: Frame,
    /// Plane of the face the lines are on (the same as `number_frame` when both are on one face).
    pub lines_frame: Frame,
    /// Text centre and height, None when the triangle is too small for legible text.
    pub text: Option<(V2, f64)>,
    /// Engraved lines in `lines_frame`, as closed rectangles of the line width. Each starts a
    /// little outside its edge, so the cut never has a face lying on the panel's side face.
    pub marks: Vec<[V2; 4]>,
    /// Lines on each edge of the panel's outline (edge k: corner k to corner k + 1): 1, 2 and 3
    /// on three of its edges (all of a triangle's), 0 on the others.
    pub counts: Vec<u8>,
}

impl Panel {
    /// Whether the number and the lines are on the same face.
    pub fn same_face(&self) -> bool {
        self.number_frame.origin == self.lines_frame.origin
            && self.number_frame.x == self.lines_frame.x
    }
}

pub struct Plan {
    /// Corner-sharing pairs still closer than the gap after clearing (should be 0).
    pub corner_unresolved: usize,
    /// Edges pulled back further to clear panels that meet only at a corner.
    pub corner_fixes: usize,
    /// Panels left out because pulling their edges back for the joints left nothing.
    pub skipped_too_small: Vec<usize>,
    /// Each group's full prefix and number of panels.
    pub groups: Vec<(String, usize)>,
    /// The largest pull-back of an edge, mm.
    pub max_inset: f64,
    pub panels: Vec<Panel>,
    pub skipped_degenerate: Vec<usize>,
    pub warnings: Vec<String>,
    pub mismatched_edges: usize,
    pub shared_edges: usize,
    pub non_manifold_edges: usize,
}

/// The box a label takes when SolidCraft writes it centred at `c` with cap height `h`, in the
/// text's frame (x along the baseline). Widths are measured on Liberation Sans in SolidCraft
/// (digits 0.78 h, W 1.37 h, i 0.27 h) and padded by 10 % for other fonts.
pub fn text_box(label: &str, c: V2, h: f64) -> [V2; 4] {
    let w: f64 = label
        .chars()
        .map(|ch| match ch {
            'W' | 'M' | 'm' | 'w' | '@' => 1.37,
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => 0.40,
            'f' | 't' | 'r' | ' ' | '-' | '(' | ')' | '/' => 0.55,
            c if c.is_ascii_digit() => 0.80,
            c if c.is_uppercase() => 1.00,
            _ => 0.85,
        })
        .sum::<f64>()
        * h
        * 1.10;
    let up = 0.58 * h;
    let down = if label.chars().any(|c| "gjpqy,;".contains(c)) {
        0.85 * h
    } else {
        0.58 * h
    };
    [
        [c[0] - w / 2.0, c[1] - down],
        [c[0] + w / 2.0, c[1] - down],
        [c[0] + w / 2.0, c[1] + up],
        [c[0] - w / 2.0, c[1] + up],
    ]
}

/// How far `p` is inside triangle `q` (negative outside).
pub fn inset(q: [V2; 3], p: V2) -> f64 {
    let area2 =
        (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
    let sign = area2.signum();
    (0..3)
        .map(|k| {
            let (a, b) = (q[k], q[(k + 1) % 3]);
            let e = [b[0] - a[0], b[1] - a[1]];
            sign * (e[0] * (p[1] - a[1]) - e[1] * (p[0] - a[0])) / len2(e)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether two convex quadrilaterals come closer than `gap` (separating axis test).
pub fn overlaps(a: &[V2; 4], b: &[V2; 4], gap: f64) -> bool {
    for poly in [a, b] {
        for k in 0..4 {
            let (p, q) = (poly[k], poly[(k + 1) % 4]);
            let e = [q[0] - p[0], q[1] - p[1]];
            let l = len2(e);
            if l < 1e-12 {
                continue;
            }
            let n = [-e[1] / l, e[0] / l];
            let proj = |s: &[V2; 4]| {
                s.iter()
                    .map(|v| v[0] * n[0] + v[1] * n[1])
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    })
            };
            let (a0, a1) = proj(a);
            let (b0, b1) = proj(b);
            if a1 + gap <= b0 || b1 + gap <= a0 {
                return false;
            }
        }
    }
    true
}

/// Whether marks `a` and `b` (indices into the panel's marks, grouped edge by edge in `counts`
/// order) belong to the same edge's group.
fn same_group(counts: &[u8], a: usize, b: usize) -> bool {
    let group = |i: usize| {
        let mut end = 0;
        for (k, &c) in counts.iter().enumerate() {
            end += c as usize;
            if i < end {
                return k;
            }
        }
        counts.len()
    };
    group(a) == group(b)
}
/// How far each engraved line starts outside its edge.
const MARK_OVERHANG: f64 = 0.3;
/// Below this the text would not survive the cut legibly; the triangle gets lines only.
const MIN_TEXT_HEIGHT: f64 = 1.0;

pub fn plan(positions: &[V3], tris: &[[usize; 3]], s: &Settings) -> Plan {
    let mut warnings = Vec::new();
    let mut good: Vec<[usize; 3]> = Vec::new();
    let mut good_index = Vec::new();
    let mut skipped = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let (a, b, c) = (positions[t[0]], positions[t[1]], positions[t[2]]);
        let n = cross(sub(b, a), sub(c, a));
        let longest = len(sub(b, a)).max(len(sub(c, b))).max(len(sub(a, c)));
        // Area against the longest edge squared: rejects slivers and repeated corners.
        if len(n) < 1e-6 * longest * longest || longest < 1e-6 {
            skipped.push(i);
        } else {
            good.push(*t);
            good_index.push(i);
        }
    }
    if !skipped.is_empty() {
        warnings.push(format!(
            "{} degenerate triangle(s) skipped (no area)",
            skipped.len()
        ));
    }

    // The panels: single triangles, or flat neighbours joined.
    let facets = facets(positions, &good, s.merge_coplanar);
    let joined: usize = facets.iter().filter(|f| f.tris.len() > 1).map(|f| f.tris.len()).sum();
    let mesh_tris = |j: usize| -> Vec<usize> { facets[j].tris.iter().map(|&t| good_index[t]).collect() };
    let edge_len = |f: &Facet, k: usize| len(sub(f.pts[(k + 1) % f.len()], f.pts[k]));
    // Each panel's longest edge, and the three edges that carry 1, 2 and 3 lines (all of a
    // triangle's; a larger panel's three longest, in winding order).
    let longest: Vec<usize> = facets
        .iter()
        .map(|f| (0..f.len()).max_by(|&i, &j| edge_len(f, i).total_cmp(&edge_len(f, j)).then(j.cmp(&i))).unwrap())
        .collect();
    let marked: Vec<[usize; 3]> = facets
        .iter()
        .map(|f| {
            let mut order: Vec<usize> = (0..f.len()).collect();
            order.sort_by(|&i, &j| edge_len(f, j).total_cmp(&edge_len(f, i)).then(i.cmp(&j)));
            let mut three = [order[0], order[1], order[2]];
            three.sort_unstable();
            three
        })
        .collect();
    let sides: Vec<[(usize, usize); 3]> = (0..facets.len())
        .map(|j| marked[j].map(|k| facets[j].key(k)))
        .collect();
    let longest_marked: Vec<usize> = (0..facets.len())
        .map(|j| marked[j].iter().position(|&k| k == longest[j]).unwrap_or(0))
        .collect();
    let numbering = crate::numbering::number_sides(&sides, &longest_marked, s.matching);

    let (lo, hi, dir) = match s.side {
        Side::Outside => (-s.thickness, 0.0, "negative"),
        Side::Inside => (0.0, s.thickness, "positive"),
        Side::Middle => (-s.thickness / 2.0, s.thickness / 2.0, "symmetric"),
    };

    let mut insets = facet_insets(&facets, lo, hi, s.gap);
    let mut clips: Vec<Vec<f64>> = facets.iter().map(|f| vec![0.0; f.len()]).collect();
    let (corner_fixes, corner_unresolved) =
        clear_corners(&facets, &mut insets, &mut clips, lo, hi, s.gap, s.corners);
    let max_inset = insets.iter().flatten().cloned().fold(0.0, f64::max);
    // Which panels are left once pulled back (and clipped).
    let outlines: Vec<Option<Outline>> = (0..facets.len())
        .map(|j| outline_poly(&facets[j].pts, facets[j].n, &insets[j], &clips[j]))
        .collect();
    let skipped_too_small: Vec<usize> = (0..facets.len())
        .filter(|&j| outlines[j].is_none())
        .flat_map(mesh_tris)
        .collect();

    // Groups of neighbouring panels, numbered group by group.
    let kept: Vec<usize> = (0..facets.len()).filter(|&j| outlines[j].is_some()).collect();
    let mut node_of = vec![usize::MAX; facets.len()];
    for (i, &j) in kept.iter().enumerate() {
        node_of[j] = i;
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); kept.len()];
    // The length of the boundary each pair shares, so groups keep their boundaries short.
    let mut adj_len: Vec<Vec<f64>> = vec![Vec::new(); kept.len()];
    // Every edge of the panels: (panel, edge index) by mesh edge.
    let mut by_edge: std::collections::HashMap<(usize, usize), Vec<(usize, usize)>> =
        Default::default();
    for (j, f) in facets.iter().enumerate() {
        for k in 0..f.len() {
            by_edge.entry(f.key(k)).or_default().push((j, k));
        }
    }
    let mut edge_keys: Vec<(usize, usize)> = by_edge.keys().copied().collect();
    edge_keys.sort_unstable();
    for key in &edge_keys {
        let list: Vec<usize> = by_edge[key]
            .iter()
            .map(|&(j, _)| node_of[j])
            .filter(|&x| x != usize::MAX)
            .collect();
        let length = len(sub(positions[key.0], positions[key.1]));
        for &x in &list {
            for &y in &list {
                if x == y {
                    continue;
                }
                match adj[x].iter().position(|&z| z == y) {
                    Some(i) => adj_len[x][i] += length,
                    None => {
                        adj[x].push(y);
                        adj_len[x].push(length);
                    }
                }
            }
        }
    }
    let node_area: Vec<f64> = kept.iter().map(|&j| facets[j].area()).collect();
    let node_centre: Vec<V3> = kept.iter().map(|&j| facets[j].centroid()).collect();
    let grouping = crate::groups::partition_weighted(
        &adj,
        &adj_len,
        &node_area,
        Some(&node_centre),
        s.groups.max(1),
    );
    warnings.extend(grouping.warnings.iter().cloned());
    if s.groups > 1 && grouping.members.len() < s.groups {
        warnings.push(format!(
            "only {} panels: made {} groups",
            kept.len(),
            grouping.members.len()
        ));
    }
    let group_prefix = |g: usize| {
        if s.groups > 1 {
            s.group_prefixes[g].clone()
        } else {
            String::new()
        }
    };
    let mut labels = vec![String::new(); facets.len()];
    let mut group_of = vec![0usize; facets.len()];
    let mut build_order: Vec<usize> = Vec::new();
    let mut groups: Vec<(String, usize)> = Vec::new();
    for (g, members) in grouping.members.iter().enumerate() {
        groups.push((format!("{}{}", s.prefix, group_prefix(g)), members.len()));
        for (i, &node) in members.iter().enumerate() {
            let j = kept[node];
            labels[j] = format!(
                "{}{}{:0width$}",
                s.prefix,
                group_prefix(g),
                s.start + i as u64,
                width = s.digits
            );
            group_of[j] = g;
            build_order.push(j);
        }
    }
    let label_of = |j: usize| {
        if labels[j].is_empty() {
            format!("(triangle {})", good_index[facets[j].tris[0]])
        } else {
            labels[j].clone()
        }
    };
    // Joints folded so sharply that square-edged panels need a big pull-back to meet.
    let mut sharp: Vec<(f64, String)> = Vec::new();
    for key in &edge_keys {
        if let [(a, ka), (b, kb)] = by_edge[key][..] {
            let fold = dot(facets[a].n, facets[b].n)
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees();
            let pull = insets[a][ka].max(insets[b][kb]);
            if pull > 2.0 * s.thickness {
                sharp.push((
                    fold,
                    format!("{}/{} ({fold:.0}°, {pull:.0} mm)", label_of(a), label_of(b)),
                ));
            }
        }
    }
    sharp.sort_by(|x, y| y.0.total_cmp(&x.0));
    sharp.dedup_by(|x, y| x.1 == y.1);
    let mut panels = Vec::new();
    let (mut small_text, mut short_marks, mut no_text) = (0, 0, 0);
    for &j in &build_order {
        let f = &facets[j];
        let m = f.len();
        let p = &f.pts;
        let n = f.n;
        // The panel's real outline: each edge pulled back for its joint, corners maybe clipped.
        let ol = outlines[j].clone().unwrap();
        let label = labels[j].clone();
        let group = group_of[j];

        // Body: sketched on the mesh plane, x along the longest edge in winding order.
        let e = longest[j];
        let body_frame = {
            let a = p[e];
            let x = unit(sub(p[(e + 1) % m], a));
            Frame {
                origin: a,
                x,
                y: cross(n, x),
            }
        };
        let to2 = |f: &Frame, q: V3| -> V2 {
            let d = sub(q, f.origin);
            [dot(d, f.x), dot(d, f.y)]
        };
        let body_outline: Vec<V2> = ol.pts.iter().map(|v| to2(&body_frame, *v)).collect();

        // An engraved face: its outward normal, x along the longest edge so that the panel
        // lies on +y and text reads upright with that edge at the bottom.
        let face_frame = |face: Face| -> (Frame, V3) {
            let (mm, h) = match face {
                Face::Outer => (n, hi),
                Face::Inner => (mul(n, -1.0), lo),
            };
            let shift = mul(n, h);
            let (a, b) = if face == Face::Outer {
                (p[e], p[(e + 1) % m])
            } else {
                (p[(e + 1) % m], p[e])
            };
            let x = unit(sub(b, a));
            (
                Frame {
                    origin: add(a, shift),
                    x,
                    y: cross(mm, x),
                },
                shift,
            )
        };
        let (number_frame, number_shift) = face_frame(s.number_face);
        let (lines_frame, lines_shift) = face_frame(s.lines_face);
        let same_face = s.number_face == s.lines_face;
        // The outline once pulled back (before clips), the real outline and what's left of
        // each edge, in the number's frame.
        let qb: Vec<V2> = ol
            .base
            .iter()
            .map(|v| to2(&number_frame, add(*v, number_shift)))
            .collect();
        let qp: Vec<V2> = ol
            .pts
            .iter()
            .map(|v| to2(&number_frame, add(*v, number_shift)))
            .collect();
        let qe: Vec<[V2; 2]> = ol
            .edges
            .iter()
            .map(|e| {
                [
                    to2(&number_frame, add(e[0], number_shift)),
                    to2(&number_frame, add(e[1], number_shift)),
                ]
            })
            .collect();
        // Which way the outline turns in this frame (the inner face sees it mirrored).
        let turn = {
            let mut a2 = 0.0;
            for i in 0..qp.len() {
                let (a, b) = (qp[i], qp[(i + 1) % qp.len()]);
                a2 += a[0] * b[1] - b[0] * a[1];
            }
            a2.signum()
        };

        // From the number's face to the lines' face (a mirror image when they differ).
        let to_lines = |u: V2| -> V2 {
            let f = &number_frame;
            let w = add(
                sub(
                    add(f.origin, add(mul(f.x, u[0]), mul(f.y, u[1]))),
                    number_shift,
                ),
                lines_shift,
            );
            to2(&lines_frame, w)
        };

        // Where the number goes, and the panel's size for its engravings: a triangle's incircle;
        // for a larger outline the widest circle that fits, found on a grid.
        let (incenter, inradius) = if qb.len() == 3 {
            let q = [qb[0], qb[1], qb[2]];
            let side_len = |k: usize| {
                len2([
                    q[(k + 2) % 3][0] - q[(k + 1) % 3][0],
                    q[(k + 2) % 3][1] - q[(k + 1) % 3][1],
                ])
            };
            let (la, lb, lc) = (side_len(0), side_len(1), side_len(2));
            let perim = la + lb + lc;
            let c = [
                (la * q[0][0] + lb * q[1][0] + lc * q[2][0]) / perim,
                (la * q[0][1] + lb * q[1][1] + lc * q[2][1]) / perim,
            ];
            let area2q = ((q[1][0] - q[0][0]) * (q[2][1] - q[0][1])
                - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]))
                .abs();
            (c, area2q / perim)
        } else {
            widest_circle(&qb)
        };
        let centroid = poly_centroid(&qb);
        let sz = s.sizes_for(inradius);

        // Lines: k of them from the middle of edge k, square to it, into the panel.
        let mut counts = vec![0u8; m];
        for (i, &k) in marked[j].iter().enumerate() {
            counts[k] = numbering.counts[j][i];
        }
        // The number matters more than long lines: when it can't be read, shorten this
        // panel's lines and try again.
        let wanted = sz.text_height.min(2.5f64.max(0.6 * sz.text_height));
        let mut chosen: Option<(Vec<[V2; 4]>, Option<(V2, f64)>, bool)> = None;
        for first_scale in [1.0, 0.75, 0.55, 0.4] {
            // On small panels lines from two edges could meet: shorten them all until they don't.
            let mut scale = first_scale;
            let mut marks = Vec::new();
            let mut shortened = false;
            for _ in 0..12 {
                marks.clear();
                shortened = false;
                for k in 0..m {
                    let c = counts[k] as usize;
                    if c == 0 {
                        continue;
                    }
                    // Edge k as it appears in the engrave frame, and inward square to it.
                    let (s0, s1) = (qe[k][0], qe[k][1]);
                    let el = len2([s1[0] - s0[0], s1[1] - s0[1]]);
                    let d = [(s1[0] - s0[0]) / el, (s1[1] - s0[1]) / el];
                    let inward = [-d[1] * turn, d[0] * turn];
                    // The middle of the panel's own (pulled-back) edge.
                    let mid = [(s0[0] + s1[0]) / 2.0, (s0[1] + s1[1]) / 2.0];
                    // Keep the group within the middle 60 % of the edge.
                    let spacing = sz.mark_spacing.min(0.6 * el / (c.max(2) - 1) as f64);
                    // Don't run past the panel: each line stops at 45 % of the way to the far
                    // side (and the group shares the shortest length, so it reads as one group).
                    let starts: Vec<V2> = (0..c)
                        .map(|i| {
                            let off = (i as f64 - (c as f64 - 1.0) / 2.0) * spacing;
                            [mid[0] + d[0] * off, mid[1] + d[1] * off]
                        })
                        .collect();
                    let room = starts
                        .iter()
                        .map(|&st| ray_exit_poly(st, inward, &qp))
                        .fold(f64::INFINITY, f64::min);
                    let mut length = sz.mark_length * scale;
                    if length > 0.45 * room {
                        length = 0.45 * room;
                        shortened = true;
                    }
                    let (hw, out) = (sz.mark_width / 2.0, MARK_OVERHANG.max(sz.mark_width));
                    // Keep the lines of one group apart when a short edge squeezed the gap.
                    let hw = hw.min(0.35 * spacing.max(1e-9)).min(0.2 * el);
                    for st in starts {
                        let at = |along: f64, into: f64| -> V2 {
                            [
                                st[0] + d[0] * along + inward[0] * into,
                                st[1] + d[1] * along + inward[1] * into,
                            ]
                        };
                        marks.push([at(-hw, -out), at(hw, -out), at(hw, length), at(-hw, length)]);
                    }
                }
                let groups_clear = (0..marks.len()).all(|a| {
                    (a + 1..marks.len()).all(|b| {
                        same_group(&counts, a, b) || !overlaps(&marks[a], &marks[b], 0.3)
                    })
                });
                if groups_clear {
                    break;
                }
                scale *= 0.8;
                shortened = true;
            }

            // The number: centred at the incentre (or the centroid, whichever fits it larger), as
            // large as allowed while its box, plus a margin, stays on the panel and off the lines.
            let box_of = |c: V2, h: f64| text_box(&label, c, h);
            let gap = 0.5f64.max(sz.mark_width);
            let fits = |c: V2, h: f64| {
                let b = box_of(c, h);
                b.iter().all(|&pt| inset_poly(&qp, pt) >= gap)
                    && box_inside(&qp, &b)
                    && (!same_face || marks.iter().all(|m| !overlaps(&b, m, gap)))
            };
            // Candidates: incentre, centroid, then a 9 × 9 grid over the panel's box.
            let (x0, x1) = (
                qb.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
                qb.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
            );
            let (y0, y1) = (
                qb.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
                qb.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
            );
            let mut candidates = vec![incenter, centroid];
            for a in 1..10 {
                for b in 1..10 {
                    let c = [
                        x0 + (x1 - x0) * a as f64 / 10.0,
                        y0 + (y1 - y0) * b as f64 / 10.0,
                    ];
                    if inset_poly(&qp, c) > gap {
                        candidates.push(c);
                    }
                }
            }
            let mut best: Option<(V2, f64)> = None;
            for c in candidates {
                // Only worth a search if it beats the best so far.
                let floor = best.map_or(MIN_TEXT_HEIGHT, |b| b.1 * 1.02);
                if floor > sz.text_height || !fits(c, floor) {
                    continue;
                }
                let h = if fits(c, sz.text_height) {
                    sz.text_height
                } else {
                    let (mut lo, mut hi) = (floor, sz.text_height);
                    for _ in 0..14 {
                        let mid = (lo + hi) / 2.0;
                        if fits(c, mid) {
                            lo = mid
                        } else {
                            hi = mid
                        }
                    }
                    lo
                };
                best = Some((c, h));
                if h >= sz.text_height {
                    break;
                }
            }
            let got = best.map_or(0.0, |b| b.1);
            let better = chosen
                .as_ref()
                .map_or(true, |c| got > c.1.map_or(0.0, |b| b.1) + 1e-9);
            if better {
                chosen = Some((marks.clone(), best, shortened || first_scale < 1.0));
            }
            // Lines on the other face don't compete with the number: no need to shorten them.
            if got >= wanted || !same_face {
                break;
            }
        }
        let (marks, best, shortened) = chosen.unwrap();
        let marks: Vec<[V2; 4]> = marks
            .iter()
            .map(|m| {
                [
                    to_lines(m[0]),
                    to_lines(m[1]),
                    to_lines(m[2]),
                    to_lines(m[3]),
                ]
            })
            .collect();
        if shortened {
            short_marks += 1;
        }
        let text = match best {
            Some((c, h)) => {
                if h < sz.text_height {
                    small_text += 1;
                }
                Some((c, (h * 1e3).floor() / 1e3))
            }
            None => {
                no_text += 1;
                None
            }
        };

        let triangles = mesh_tris(j);
        panels.push(Panel {
            label,
            triangle: triangles[0],
            triangles,
            group,
            body_frame,
            body_outline,
            body_direction: dir,
            number_frame,
            lines_frame,
            text,
            marks,
            counts,
        });
    }
    if joined > 0 {
        let pieces = facets.iter().filter(|f| f.tris.len() > 1).count();
        warnings.push(format!(
            "{joined} triangles lying flat with their neighbours joined into {pieces} panel(s), each cut as one piece"
        ));
    }
    if !sharp.is_empty() {
        let list: Vec<&str> = sharp.iter().take(8).map(|x| x.1.as_str()).collect();
        warnings.push(format!(
            "{} joint(s) fold so sharply that their edges are pulled back more than twice the thickness: {}{}",
            sharp.len(),
            list.join(", "),
            if sharp.len() > 8 { ", …" } else { "" }
        ));
    }
    if corner_unresolved > 0 {
        warnings.push(format!(
            "{corner_unresolved} pair(s) of panels meeting at a corner are still closer than the gap: check them before cutting"
        ));
    }
    if corner_fixes > 0 {
        warnings.push(format!(
            "{corner_fixes} corner(s) clipped or edge(s) pulled back where panels meeting only at a corner came closer than the gap"
        ));
    }
    if !skipped_too_small.is_empty() {
        warnings.push(format!(
            "{} triangle(s) left out: nothing remains once their edges are pulled back for the joints",
            skipped_too_small.len()
        ));
    }
    if small_text > 0 {
        warnings.push(format!(
            "text made smaller than the max height on {small_text} small panel(s)"
        ));
    }
    if no_text > 0 {
        warnings.push(format!(
            "{no_text} panel(s) too small for a {MIN_TEXT_HEIGHT} mm number: engraved with lines only"
        ));
    }
    if short_marks > 0 {
        warnings.push(format!(
            "lines shortened on {short_marks} panel(s), to stay inside the panel or leave room for the number"
        ));
    }
    if numbering.mismatched_edges > 0 {
        warnings.push(format!(
            "{} shared edge(s) could not get the same line count on both sides",
            numbering.mismatched_edges
        ));
    }
    if numbering.non_manifold_edges > 0 {
        warnings.push(format!(
            "{} edge(s) are shared by more than two triangles and were not matched",
            numbering.non_manifold_edges
        ));
    }
    Plan {
        corner_unresolved,
        corner_fixes,
        skipped_too_small,
        groups,
        max_inset,
        panels,
        skipped_degenerate: skipped,
        warnings,
        mismatched_edges: numbering.mismatched_edges,
        shared_edges: numbering.shared_edges,
        non_manifold_edges: numbering.non_manifold_edges,
    }
}

/// The widest circle inside a polygon (its centre and radius), found on a grid then refined.
fn widest_circle(poly: &[V2]) -> (V2, f64) {
    let (x0, x1) = (
        poly.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
        poly.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
    );
    let (y0, y1) = (
        poly.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
        poly.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
    );
    let mut best = (poly_centroid(poly), inset_poly(poly, poly_centroid(poly)));
    let steps = 24;
    for a in 0..=steps {
        for b in 0..=steps {
            let c = [
                x0 + (x1 - x0) * a as f64 / steps as f64,
                y0 + (y1 - y0) * b as f64 / steps as f64,
            ];
            let r = inset_poly(poly, c);
            if r > best.1 {
                best = (c, r);
            }
        }
    }
    // Refine: step around the best point, halving.
    let mut h = ((x1 - x0).max(y1 - y0)) / steps as f64;
    for _ in 0..30 {
        let mut moved = false;
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)] {
            let c = [best.0[0] + dx * h, best.0[1] + dy * h];
            let r = inset_poly(poly, c);
            if r > best.1 {
                best = (c, r);
                moved = true;
            }
        }
        if !moved {
            h /= 2.0;
        }
    }
    (best.0, best.1.max(0.0))
}

/// A polygon's area centroid.
fn poly_centroid(poly: &[V2]) -> V2 {
    let m = poly.len();
    let (mut cx, mut cy, mut a) = (0.0, 0.0, 0.0);
    for i in 0..m {
        let (p, q) = (poly[i], poly[(i + 1) % m]);
        let w = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * w;
        cy += (p[1] + q[1]) * w;
        a += w;
    }
    if a.abs() < 1e-12 {
        let n = m as f64;
        return [poly.iter().map(|v| v[0]).sum::<f64>() / n, poly.iter().map(|v| v[1]).sum::<f64>() / n];
    }
    [cx / (3.0 * a), cy / (3.0 * a)]
}

/// Whether no corner of the outline lies inside box `b` (a box with its corners inside a
/// non-convex outline can still have a notch of the outline cut into it).
fn box_inside(poly: &[V2], b: &[V2; 4]) -> bool {
    let (x0, x1) = (b[0][0].min(b[2][0]), b[0][0].max(b[2][0]));
    let (y0, y1) = (b[0][1].min(b[2][1]), b[0][1].max(b[2][1]));
    poly.iter()
        .all(|p| !(p[0] > x0 && p[0] < x1 && p[1] > y0 && p[1] < y1))
}
