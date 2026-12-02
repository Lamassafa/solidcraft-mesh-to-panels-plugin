//! Splitting the panels into groups for assembly: every group connected (each panel shares an
//! edge with another of its group) and the sizes as even as possible (the total divided by the
//! number of groups, the remainder spread one each).
//!
//! 1. Seeds: well spread panels, each the farthest (in steps across edges) from those before.
//! 2. Growth: all groups grow together, the smallest first, each taking the free neighbour that
//!    touches it most (compact groups).
//! 3. Balance: while two groups differ by more than one, pass panels along a chain of
//!    neighbouring groups from the largest to the smallest, never splitting a group.
//! 4. Order: each group numbered outward from one end, so consecutive numbers are neighbours.

use std::collections::VecDeque;

pub struct Grouping {
    /// The group of each node.
    pub group_of: Vec<usize>,
    /// Each group's nodes in numbering order.
    pub members: Vec<Vec<usize>>,
    pub warnings: Vec<String>,
}

const NONE: usize = usize::MAX;

/// Hop distances from `from` over `adj`, restricted to nodes where `keep` is true.
fn bfs(adj: &[Vec<usize>], from: &[usize], keep: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut dist = vec![NONE; adj.len()];
    let mut queue = VecDeque::new();
    for &f in from {
        if keep(f) {
            dist[f] = 0;
            queue.push_back(f);
        }
    }
    while let Some(v) = queue.pop_front() {
        for &w in &adj[v] {
            if dist[w] == NONE && keep(w) {
                dist[w] = dist[v] + 1;
                queue.push_back(w);
            }
        }
    }
    dist
}

/// Whether the nodes of group `g`, without `skip`, are still all connected.
fn connected_without(
    adj: &[Vec<usize>],
    group_of: &[usize],
    g: usize,
    skip: usize,
    size: usize,
) -> bool {
    let start = match adj[skip].iter().find(|&&w| group_of[w] == g) {
        Some(&s) => s,
        None => return size <= 1,
    };
    let dist = bfs(adj, &[start], |v| v != skip && group_of[v] == g);
    dist.iter().filter(|&&d| d != NONE).count() == size - 1
}

/// The nodes of a group in numbering order: outward from a node at one end of the group.
fn order(adj: &[Vec<usize>], group_of: &[usize], g: usize, nodes: &[usize]) -> Vec<usize> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let inside = |v: usize| group_of[v] == g;
    // A far end: the farthest node from any node, twice.
    let far = |from: usize| {
        let d = bfs(adj, &[from], inside);
        *nodes
            .iter()
            .max_by_key(|&&v| {
                (
                    if d[v] == NONE { 0 } else { d[v] + 1 },
                    std::cmp::Reverse(v),
                )
            })
            .unwrap()
    };
    let end = far(far(nodes[0]));
    let from_end = bfs(adj, &[end], inside);
    // A walk from that end: each next number goes to the nearest panel not yet numbered (the
    // one nearer the start on a tie), so consecutive numbers are neighbours wherever possible.
    let mut numbered = vec![false; adj.len()];
    let mut out = Vec::with_capacity(nodes.len());
    let mut cur = end;
    numbered[cur] = true;
    out.push(cur);
    let mut stranded: Vec<usize> = Vec::new();
    while out.len() < nodes.len() {
        // Breadth-first from the current panel, layer by layer, until a layer holds unnumbered ones.
        let mut seen = vec![cur];
        let mut layer = vec![cur];
        let mut mark = std::collections::HashSet::from([cur]);
        let mut next = None;
        while !layer.is_empty() && next.is_none() {
            let mut grown = Vec::new();
            for &v in &layer {
                for &u in &adj[v] {
                    if inside(u) && mark.insert(u) {
                        grown.push(u);
                    }
                }
            }
            next = grown.iter().copied().filter(|&u| !numbered[u]).min_by_key(|&u| (from_end[u], u));
            seen.extend(grown.iter().copied());
            layer = grown;
        }
        match next {
            Some(u) => {
                numbered[u] = true;
                out.push(u);
                cur = u;
            }
            None => {
                // Not reachable inside the group (a group in pieces): number the rest by distance.
                stranded = nodes.iter().copied().filter(|&u| !numbered[u]).collect();
                stranded.sort_by_key(|&u| (from_end[u], u));
                break;
            }
        }
    }
    out.extend(stranded);
    out
}

/// Shortest distances over the panel graph (edge lengths `elen`), from `from`, restricted to
/// nodes where `keep` is true; unreachable: infinity.
fn dijkstra(adj: &[Vec<usize>], elen: &[Vec<f64>], from: usize, keep: impl Fn(usize) -> bool) -> Vec<f64> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut dist = vec![f64::INFINITY; adj.len()];
    if !keep(from) {
        return dist;
    }
    dist[from] = 0.0;
    // Non-negative floats order like their bit patterns.
    let mut heap = BinaryHeap::from([(Reverse(0u64), from)]);
    while let Some((Reverse(bits), v)) = heap.pop() {
        let d = f64::from_bits(bits);
        if d > dist[v] {
            continue;
        }
        for (i, &u) in adj[v].iter().enumerate() {
            let nd = d + elen[v][i];
            if nd < dist[u] && keep(u) {
                dist[u] = nd;
                heap.push((Reverse(nd.to_bits()), u));
            }
        }
    }
    dist
}

/// Splits the panels into `k` connected groups of even size by surface distance, like k-means:
/// centres spread far apart, each panel to its nearest centre (weighted so the sizes come out
/// even), each centre moved to the middle of its group, a few rounds. Distances are measured
/// across the surface (`elen`: between neighbouring panels' centres), so a leg and the belly
/// beside it are far apart. Compact groups, without strips; `refine` then polishes them.
fn geodesic_partition(adj: &[Vec<usize>], elen: &[Vec<f64>], k: usize, first: usize) -> Grouping {
    let n = adj.len();
    let any = |_: usize| true;
    // 1. Centres: the farthest from those already chosen, across the surface.
    let mut centres = vec![first.min(n - 1)];
    let mut nearest = dijkstra(adj, elen, centres[0], any);
    while centres.len() < k {
        let next = (0..n)
            .filter(|v| !centres.contains(v))
            .max_by(|&a, &b| nearest[a].total_cmp(&nearest[b]).then(b.cmp(&a)))
            .unwrap();
        centres.push(next);
        let d = dijkstra(adj, elen, next, any);
        for v in 0..n {
            nearest[v] = nearest[v].min(d[v]);
        }
    }
    let target = n as f64 / k as f64;
    let mut group_of = vec![0usize; n];
    let mut dist: Vec<Vec<f64>> = Vec::new();
    for _round in 0..12 {
        dist = centres.iter().map(|&c| dijkstra(adj, elen, c, any)).collect();
        // Squared distances, scaled to about 1, unreachable far away.
        let mut scale = 0.0;
        for v in 0..n {
            let m = (0..k).map(|g| dist[g][v]).fold(f64::INFINITY, f64::min);
            if m.is_finite() {
                scale += m * m;
            }
        }
        let scale = (scale / n as f64).max(1e-12);
        let cost = |g: usize, v: usize| {
            let d = dist[g][v];
            if d.is_finite() {
                d * d / scale
            } else {
                1e12
            }
        };
        // 2. Nearest centre, with a price per group raised while it is too big.
        let mut price = vec![0.0f64; k];
        let mut eta = 0.5;
        for _ in 0..400 {
            let mut size = vec![0usize; k];
            for v in 0..n {
                let g = (0..k)
                    .min_by(|&a, &b| (cost(a, v) + price[a]).total_cmp(&(cost(b, v) + price[b])))
                    .unwrap();
                group_of[v] = g;
                size[g] += 1;
            }
            let (lo, hi) = (*size.iter().min().unwrap(), *size.iter().max().unwrap());
            if hi - lo <= 1 {
                break;
            }
            for g in 0..k {
                price[g] += eta * (size[g] as f64 - target) / target;
            }
            eta *= 0.985;
        }
        // 3. Each centre to the middle of its group: of a few members near the middle of the
        // group's longest stretch, the one with the least sum of squared distances to the rest.
        let mut moved = false;
        for g in 0..k {
            let inside = |v: usize| group_of[v] == g;
            if !inside(centres[g]) {
                if let Some(v) = (0..n).find(|&v| inside(v)) {
                    centres[g] = v;
                } else {
                    continue;
                }
            }
            let d0 = dijkstra(adj, elen, centres[g], inside);
            let far = |d: &[f64]| {
                (0..n)
                    .filter(|&v| d[v].is_finite())
                    .max_by(|&a, &b| d[a].total_cmp(&d[b]))
                    .unwrap()
            };
            let a = far(&d0);
            let da = dijkstra(adj, elen, a, inside);
            let b = far(&da);
            let db = dijkstra(adj, elen, b, inside);
            let mut cands: Vec<usize> = (0..n).filter(|&v| da[v].is_finite()).collect();
            cands.sort_by(|&x, &y| {
                let key = |v: usize| da[v].max(db[v]);
                key(x).total_cmp(&key(y))
            });
            cands.truncate(6);
            if !cands.contains(&centres[g]) {
                cands.push(centres[g]);
            }
            let best = cands
                .into_iter()
                .map(|c| {
                    let d = dijkstra(adj, elen, c, inside);
                    let s: f64 = (0..n).filter(|&v| d[v].is_finite()).map(|v| d[v] * d[v]).sum();
                    (s, c)
                })
                .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
                .unwrap()
                .1;
            if best != centres[g] {
                centres[g] = best;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    // 4. One piece per group: a stray piece goes to the neighbouring group whose centre is nearest.
    for g in 0..k {
        let members: Vec<usize> = (0..n).filter(|&v| group_of[v] == g).collect();
        if members.is_empty() {
            continue;
        }
        let mut piece = vec![NONE; n];
        let mut pieces: Vec<Vec<usize>> = Vec::new();
        for &v in &members {
            if piece[v] != NONE {
                continue;
            }
            let d = bfs(adj, &[v], |u| group_of[u] == g);
            let p: Vec<usize> = (0..n).filter(|&u| d[u] != NONE).collect();
            for &u in &p {
                piece[u] = pieces.len();
            }
            pieces.push(p);
        }
        if pieces.len() > 1 {
            let keep = (0..pieces.len()).max_by_key(|&i| pieces[i].len()).unwrap();
            for (i, p) in pieces.iter().enumerate() {
                if i != keep {
                    for &v in p {
                        group_of[v] = NONE;
                    }
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for v in 0..n {
            if group_of[v] != NONE {
                continue;
            }
            let g = adj[v]
                .iter()
                .map(|&u| group_of[u])
                .filter(|&g| g != NONE)
                .min_by(|&a, &b| dist[a][v].total_cmp(&dist[b][v]).then(a.cmp(&b)));
            if let Some(g) = g {
                group_of[v] = g;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for v in 0..n {
        if group_of[v] == NONE {
            group_of[v] = 0;
        }
    }
    // 5. Exact sizes.
    let warnings = balance(adj, &mut group_of, k);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    for v in 0..n {
        members[group_of[v]].push(v);
    }
    Grouping {
        group_of,
        members,
        warnings,
    }
}

/// Groups with every shared edge counted as length 1 (see `partition_weighted`).
pub fn partition(adj: &[Vec<usize>], k: usize) -> Grouping {
    let w: Vec<Vec<f64>> = adj.iter().map(|a| vec![1.0; a.len()]).collect();
    partition_weighted(adj, &w, &vec![1.0; adj.len()], None, k)
}

/// The total length of the boundaries between groups: `w[v][i]` is the length of the edge
/// between `v` and `adj[v][i]`.
pub fn cut_length(adj: &[Vec<usize>], w: &[Vec<f64>], group_of: &[usize]) -> f64 {
    let mut total = 0.0;
    for v in 0..adj.len() {
        for (i, &u) in adj[v].iter().enumerate() {
            if v < u && group_of[v] != group_of[u] {
                total += w[v][i];
            }
        }
    }
    total
}

/// Connected groups of even size (± 1), as compact as possible: the sum over groups of
/// boundary² / area (a disc scores lowest, a strip high) is minimised. `w[v][i]` is the length
/// of the edge between `v` and `adj[v][i]`, `area[v]` the node's area. Several starts, each
/// grown compactly and then refined; the best kept.
pub fn partition_weighted(
    adj: &[Vec<usize>],
    w: &[Vec<f64>],
    area: &[f64],
    centres: Option<&[[f64; 3]]>,
    k: usize,
) -> Grouping {
    let n = adj.len();
    let spread_of = |g: &Grouping| {
        let sizes: Vec<usize> = g.members.iter().map(|m| m.len()).collect();
        sizes.iter().max().unwrap_or(&0) - sizes.iter().min().unwrap_or(&0)
    };
    let finish = |mut g: Grouping| -> (usize, f64, Grouping) {
        if g.members.len() > 1 {
            refine(adj, w, area, &mut g.group_of, g.members.len());
            let mut members: Vec<Vec<usize>> = vec![Vec::new(); g.members.len()];
            for v in 0..n {
                members[g.group_of[v]].push(v);
            }
            g.members = members
                .iter()
                .enumerate()
                .map(|(i, m)| order(adj, &g.group_of, i, m))
                .collect();
        }
        let score = compactness(adj, w, area, &g.group_of, g.members.len());
        (spread_of(&g), score, g)
    };
    let mut best: Option<(usize, f64, Grouping)> = None;
    let consider = |cand: (usize, f64, Grouping), best: &mut Option<(usize, f64, Grouping)>| {
        if best
            .as_ref()
            .map_or(true, |b| (cand.0, cand.1) < (b.0, b.1) || (cand.0 < b.0))
        {
            *best = Some(cand);
        }
    };
    let only = std::env::var("TP_GROUPS_ONLY").unwrap_or_default();
    let starts = if k <= 1 { 1 } else if only == "geo" { 0 } else { 32 };
    for attempt in 0..starts {
        let start = if n == 0 { 0 } else { attempt * n / starts };
        consider(finish(partition_from(adj, w, k, start)), &mut best);
    }
    // Groups by surface distance (k-means), from several first centres, when the panels'
    // positions are known: usually the most compact.
    if let (Some(pos), true) = (centres, k > 1 && n > k && only != "old") {
        let elen: Vec<Vec<f64>> = (0..n)
            .map(|v| {
                adj[v]
                    .iter()
                    .map(|&u| {
                        let d = [pos[v][0] - pos[u][0], pos[v][1] - pos[u][1], pos[v][2] - pos[u][2]];
                        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9)
                    })
                    .collect()
            })
            .collect();
        let geo_starts = 12;
        for attempt in 0..geo_starts {
            let first = attempt * n / geo_starts;
            consider(finish(geodesic_partition(adj, &elen, k, first)), &mut best);
        }
    }
    // Still uneven (tiny groups, awkward shapes): peel exact-size groups off one at a time.
    if best.as_ref().map_or(false, |b| b.0 > 1) {
        for attempt in 0..12 {
            if let Some(g) = peel(adj, k, attempt * n / 12) {
                return finish(g).2;
            }
        }
    }
    if best.is_none() {
        return finish(partition_from(adj, w, k, 0)).2;
    }
    best.unwrap().2
}

/// Each group's boundary length and area.
fn perimeters(
    adj: &[Vec<usize>],
    w: &[Vec<f64>],
    area: &[f64],
    group_of: &[usize],
    k: usize,
) -> (Vec<f64>, Vec<f64>) {
    let (mut per, mut ar) = (vec![0.0; k], vec![0.0; k]);
    for v in 0..adj.len() {
        ar[group_of[v]] += area[v];
        for (i, &u) in adj[v].iter().enumerate() {
            if group_of[u] != group_of[v] {
                per[group_of[v]] += w[v][i];
            }
        }
    }
    (per, ar)
}

/// The sum over groups of boundary² / area.
pub fn compactness(
    adj: &[Vec<usize>],
    w: &[Vec<f64>],
    area: &[f64],
    group_of: &[usize],
    k: usize,
) -> f64 {
    let (per, ar) = perimeters(adj, w, area, group_of, k);
    (0..k)
        .map(|g| {
            if ar[g] > 0.0 {
                per[g] * per[g] / ar[g]
            } else {
                0.0
            }
        })
        .sum()
}

/// Makes the groups more compact without changing how many panels each has (beyond the ± 1
/// allowed) or splitting one: moves a boundary panel to the neighbouring group when sizes allow,
/// or swaps a pair between two neighbouring groups, whenever the sum of boundary² / area drops.
fn refine(adj: &[Vec<usize>], w: &[Vec<f64>], area: &[f64], group_of: &mut [usize], k: usize) {
    let n = adj.len();
    let mut size = vec![0usize; k];
    for &g in group_of.iter() {
        size[g] += 1;
    }
    let (mut per, mut ar) = perimeters(adj, w, area, group_of, k);
    let score = |p: f64, a: f64| if a > 0.0 { p * p / a } else { 0.0 };
    // Boundary changes of groups `from` and `to` if v moved from one to the other.
    let shift = |group_of: &[usize], v: usize, from: usize, to: usize| -> (f64, f64) {
        let (mut d_from, mut d_to) = (0.0, 0.0);
        for (i, &u) in adj[v].iter().enumerate() {
            let c = group_of[u];
            if c == from {
                d_from += w[v][i]
            } else {
                d_from -= w[v][i]
            }
            if c == to {
                d_to -= w[v][i]
            } else {
                d_to += w[v][i]
            }
        }
        (d_from, d_to)
    };
    let connected = |group_of: &[usize], g: usize, size: usize| -> bool {
        let Some(start) = (0..n).find(|&v| group_of[v] == g) else {
            return size == 0;
        };
        bfs(adj, &[start], |v| group_of[v] == g)
            .iter()
            .filter(|&&d| d != NONE)
            .count()
            == size
    };
    for _pass in 0..400 {
        let mut improved = false;
        // Single moves, from a larger group to a smaller one.
        for v in 0..n {
            let from = group_of[v];
            if size[from] <= 1 {
                continue;
            }
            let mut targets: Vec<usize> = adj[v]
                .iter()
                .map(|&u| group_of[u])
                .filter(|&g| g != from)
                .collect();
            targets.sort_unstable();
            targets.dedup();
            for to in targets {
                if size[from] <= size[to] {
                    continue;
                }
                let (df, dt) = shift(group_of, v, from, to);
                let before = score(per[from], ar[from]) + score(per[to], ar[to]);
                let after = score(per[from] + df, ar[from] - area[v])
                    + score(per[to] + dt, ar[to] + area[v]);
                if after >= before - 1e-9 * before.max(1.0) {
                    continue;
                }
                if connected_without(adj, group_of, from, v, size[from]) {
                    group_of[v] = to;
                    size[from] -= 1;
                    size[to] += 1;
                    per[from] += df;
                    per[to] += dt;
                    ar[from] -= area[v];
                    ar[to] += area[v];
                    improved = true;
                    break;
                }
            }
        }
        // Swaps between neighbouring groups: the most promising few on each side.
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for v in 0..n {
            for &u in &adj[v] {
                let (a, b) = (group_of[v], group_of[u]);
                if a < b {
                    pairs.push((a, b));
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        for (a, b) in pairs {
            let side = |group_of: &[usize], from: usize, to: usize| -> Vec<(f64, usize)> {
                let mut c: Vec<(f64, usize)> = (0..n)
                    .filter(|&v| group_of[v] == from && adj[v].iter().any(|&u| group_of[u] == to))
                    .map(|v| {
                        let (df, dt) = shift(group_of, v, from, to);
                        (df + dt, v)
                    })
                    .collect();
                c.sort_by(|x, y| x.0.total_cmp(&y.0));
                c.truncate(10);
                c
            };
            let (ca, cb) = (side(group_of, a, b), side(group_of, b, a));
            let before = score(per[a], ar[a]) + score(per[b], ar[b]);
            'pair: for &(_, v) in &ca {
                for &(_, u) in &cb {
                    // Apply both moves, measure, keep if better and both groups stay whole.
                    let (d1a, d1b) = shift(group_of, v, a, b);
                    group_of[v] = b;
                    let (d2b, d2a) = shift(group_of, u, b, a);
                    group_of[u] = a;
                    let (pa, pb) = (per[a] + d1a + d2a, per[b] + d1b + d2b);
                    let (aa, ab) = (ar[a] - area[v] + area[u], ar[b] + area[v] - area[u]);
                    let after = score(pa, aa) + score(pb, ab);
                    if after < before - 1e-9 * before.max(1.0)
                        && connected(group_of, a, size[a])
                        && connected(group_of, b, size[b])
                    {
                        per[a] = pa;
                        per[b] = pb;
                        ar[a] = aa;
                        ar[b] = ab;
                        improved = true;
                        break 'pair;
                    }
                    group_of[v] = a;
                    group_of[u] = b;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// Articulation points of the subgraph of nodes where `alive` is true (iterative Tarjan).
fn articulation(adj: &[Vec<usize>], alive: &[bool]) -> Vec<bool> {
    let n = adj.len();
    let (mut disc, mut low) = (vec![NONE; n], vec![0usize; n]);
    let mut cut = vec![false; n];
    let mut time = 0;
    for root in 0..n {
        if !alive[root] || disc[root] != NONE {
            continue;
        }
        // Stack of (node, parent, next neighbour index).
        let mut stack = vec![(root, NONE, 0usize)];
        disc[root] = time;
        low[root] = time;
        time += 1;
        let mut root_children = 0;
        while let Some(&mut (v, parent, ref mut i)) = stack.last_mut() {
            if *i < adj[v].len() {
                let w = adj[v][*i];
                *i += 1;
                if !alive[w] || w == parent {
                    continue;
                }
                if disc[w] == NONE {
                    disc[w] = time;
                    low[w] = time;
                    time += 1;
                    if v == root {
                        root_children += 1;
                    }
                    stack.push((w, v, 0));
                } else {
                    low[v] = low[v].min(disc[w]);
                }
            } else {
                stack.pop();
                if let Some(&(u, _, _)) = stack.last() {
                    low[u] = low[u].min(low[v]);
                    if u != root && low[v] >= disc[u] {
                        cut[u] = true;
                    }
                }
            }
        }
        if root_children > 1 {
            cut[root] = true;
        }
    }
    cut
}

/// Groups of exact size, one after another, each taking only panels whose removal leaves the
/// rest connected (or a bridge together with the small pieces it cuts off), sweeping from one end
/// of the mesh. When a group can't be formed, the previous one is redone from its next seed.
/// None if the search budget runs out or the mesh is in several pieces.
fn peel(adj: &[Vec<usize>], k: usize, start: usize) -> Option<Grouping> {
    let n = adj.len();
    let k = k.max(1).min(n);
    let any = |_: usize| true;
    if bfs(adj, &[0], any).iter().any(|&d| d == NONE) {
        return None;
    }
    let d0 = bfs(adj, &[start.min(n - 1)], any);
    let end = (0..n)
        .max_by_key(|&v| (d0[v], std::cmp::Reverse(v)))
        .unwrap();
    let from_end = bfs(adj, &[end], any);
    let mut group_of = vec![NONE; n];
    let mut alive = vec![true; n];
    let mut budget = 4000usize;
    if !peel_group(adj, k, 0, &from_end, &mut group_of, &mut alive, &mut budget) {
        if std::env::var("TP_DEBUG").is_ok() {
            eprintln!("peel gave up (budget left {budget})");
        }
        return None;
    }
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    for v in 0..n {
        members[group_of[v]].push(v);
    }
    let members = members
        .iter()
        .enumerate()
        .map(|(g, m)| order(adj, &group_of, g, m))
        .collect();
    Some(Grouping {
        group_of,
        members,
        warnings: Vec::new(),
    })
}

fn partition_from(adj: &[Vec<usize>], w: &[Vec<f64>], k: usize, start: usize) -> Grouping {
    let n = adj.len();
    let mut warnings = Vec::new();
    let k = k.max(1).min(n.max(1));
    if n == 0 {
        return Grouping {
            group_of: Vec::new(),
            members: vec![Vec::new(); k],
            warnings,
        };
    }
    if k == 1 {
        let group_of = vec![0; n];
        let all: Vec<usize> = (0..n).collect();
        let members = vec![order(adj, &group_of, 0, &all)];
        return Grouping {
            group_of,
            members,
            warnings,
        };
    }

    // 1. Seeds, spread out.
    let any = |_: usize| true;
    // The first start seeds at a far end of the mesh; the others right at `start`, spread
    // over the mesh, so each start grows different groups.
    let d0 = bfs(adj, &[start.min(n - 1)], any);
    let first = if start == 0 {
        (0..n)
            .max_by_key(|&v| (if d0[v] == NONE { 0 } else { d0[v] }, std::cmp::Reverse(v)))
            .unwrap()
    } else {
        start.min(n - 1)
    };
    let mut seeds = vec![first];
    let mut nearest = bfs(adj, &[first], any);
    while seeds.len() < k {
        // Unreached nodes (another piece of the mesh) come first.
        let next = (0..n)
            .filter(|v| !seeds.contains(v))
            .max_by_key(|&v| (nearest[v], std::cmp::Reverse(v)))
            .unwrap();
        seeds.push(next);
        let d = bfs(adj, &[next], any);
        for v in 0..n {
            nearest[v] = nearest[v].min(d[v]);
        }
    }

    // 2. Growth, smallest group first, up to the larger target size.
    let (q, r) = (n / k, n % k);
    let cap = q + usize::from(r > 0);
    let mut group_of = vec![NONE; n];
    let mut size = vec![0usize; k];
    let mut seed_dist: Vec<Vec<usize>> = Vec::with_capacity(k);
    for (g, &s) in seeds.iter().enumerate() {
        group_of[s] = g;
        size[g] = 1;
        seed_dist.push(bfs(adj, &[s], any));
    }
    let mut frontier: Vec<Vec<usize>> = seeds.iter().map(|&s| adj[s].clone()).collect();
    let grow = |g: usize,
                limit: usize,
                group_of: &mut Vec<usize>,
                size: &mut Vec<usize>,
                frontier: &mut Vec<Vec<usize>>|
     -> bool {
        if size[g] >= limit {
            return false;
        }
        frontier[g].retain(|&v| group_of[v] == NONE);
        frontier[g].sort_unstable();
        frontier[g].dedup();
        // The free neighbour adding the least boundary (its edges not shared with the group,
        // minus those it covers), then the nearest its seed.
        let added = |v: usize| -> f64 {
            adj[v]
                .iter()
                .enumerate()
                .map(|(i, &u)| if group_of[u] == g { -w[v][i] } else { w[v][i] })
                .sum()
        };
        let best = frontier[g].iter().copied().min_by(|&x, &y| {
            added(x)
                .total_cmp(&added(y))
                .then(seed_dist[g][x].cmp(&seed_dist[g][y]))
                .then(x.cmp(&y))
        });
        match best {
            Some(v) => {
                group_of[v] = g;
                size[g] += 1;
                frontier[g].extend(adj[v].iter().copied().filter(|&w| group_of[w] == NONE));
                true
            }
            None => false,
        }
    };
    for limit in [cap, n] {
        loop {
            let mut by_size: Vec<usize> = (0..k).collect();
            by_size.sort_by_key(|&g| (size[g], g));
            if !by_size
                .into_iter()
                .any(|g| grow(g, limit, &mut group_of, &mut size, &mut frontier))
            {
                break;
            }
        }
    }
    // Pieces of the mesh no seed reached: give them to the smallest group (not adjacent).
    let mut stranded = 0;
    for v in 0..n {
        if group_of[v] == NONE {
            let g = (0..k).min_by_key(|&g| (size[g], g)).unwrap();
            group_of[v] = g;
            size[g] += 1;
            stranded += 1;
        }
    }
    if stranded > 0 {
        warnings.push(format!(
            "the mesh is in more pieces than there are groups: {stranded} panel(s) put in a group they don't touch"
        ));
    }

    // 3. Balance: pass panels from the largest group to the smallest along neighbouring groups.
    warnings.extend(balance(adj, &mut group_of, k));

    // 4. Numbering order inside each group.
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    for v in 0..n {
        members[group_of[v]].push(v);
    }
    let members = members
        .iter()
        .enumerate()
        .map(|(g, m)| order(adj, &group_of, g, m))
        .collect();
    Grouping {
        group_of,
        members,
        warnings,
    }
}


/// Evens out the group sizes (to within one): passes panels from the largest group to the
/// smallest along a chain of neighbouring groups, never splitting a group.
fn balance(adj: &[Vec<usize>], group_of: &mut [usize], k: usize) -> Vec<String> {
    let n = adj.len();
    let mut warnings = Vec::new();
    let mut size = vec![0usize; k];
    for &g in group_of.iter() {
        size[g] += 1;
    }
    let mut blocked: std::collections::HashSet<(usize, usize)> = Default::default();
    let mut guard = 0;
    loop {
        guard += 1;
        let big = (0..k)
            .max_by_key(|&g| (size[g], std::cmp::Reverse(g)))
            .unwrap();
        let small = (0..k).min_by_key(|&g| (size[g], g)).unwrap();
        if size[big] <= size[small] + 1 || guard > 20 * n + 100 {
            break;
        }
        // Group adjacency, without pairs that couldn't pass a panel.
        let mut gadj = vec![std::collections::BTreeSet::new(); k];
        for v in 0..n {
            for &w in &adj[v] {
                let (a, b) = (group_of[v], group_of[w]);
                if a != b && !blocked.contains(&(a, b)) {
                    gadj[a].insert(b);
                }
            }
        }
        // Shortest chain big → … → small; failing that, from big to any smaller-than-q+1 group.
        let mut prev = vec![NONE; k];
        let mut seen = vec![false; k];
        let mut queue = VecDeque::from([big]);
        seen[big] = true;
        let mut target = NONE;
        while let Some(g) = queue.pop_front() {
            if g != big && size[g] + 1 < size[big] && (g == small || size[g] <= size[small]) {
                target = g;
                break;
            }
            for &h in &gadj[g] {
                if !seen[h] {
                    seen[h] = true;
                    prev[h] = g;
                    queue.push_back(h);
                }
            }
        }
        if target == NONE {
            // Nothing reachable to give to: try with the next pair later, or stop.
            if blocked.is_empty() {
                break;
            }
            blocked.clear();
            if guard > 10 * n {
                break;
            }
            continue;
        }
        let mut chain = vec![target];
        while chain.last() != Some(&big) {
            chain.push(prev[*chain.last().unwrap()]);
        }
        chain.reverse();
        // Pass one panel along each link, from the far end back, so no group is ever emptied.
        for w in chain.windows(2).rev() {
            let (x, y) = (w[0], w[1]);
            // Panels of x touching y, those touching y most (and x least) first.
            let mut cands: Vec<usize> = (0..n)
                .filter(|&v| group_of[v] == x && adj[v].iter().any(|&u| group_of[u] == y))
                .collect();
            cands.sort_by_key(|&v| {
                let to_y = adj[v].iter().filter(|&&u| group_of[u] == y).count() as i64;
                let to_x = adj[v].iter().filter(|&&u| group_of[u] == x).count() as i64;
                (to_x - to_y, v)
            });
            let moved = cands
                .into_iter()
                .find(|&v| size[x] > 1 && connected_without(adj, group_of, x, v, size[x]));
            match moved {
                Some(v) => {
                    group_of[v] = y;
                    size[x] -= 1;
                    size[y] += 1;
                }
                None => {
                    blocked.insert((x, y));
                    break;
                }
            }
        }
    }
    let (lo, hi) = (size.iter().min().unwrap(), size.iter().max().unwrap());
    if hi - lo > 1 {
        warnings.push(format!(
            "groups could not be evened out: from {lo} to {hi} panels"
        ));
    }
    warnings

}

/// Grows group `g` (and, recursively, the ones after it); false to make the caller try again.
#[allow(clippy::too_many_arguments)]
fn peel_group(
    adj: &[Vec<usize>],
    k: usize,
    g: usize,
    from_end: &[usize],
    group_of: &mut Vec<usize>,
    alive: &mut Vec<bool>,
    budget: &mut usize,
) -> bool {
    let n = adj.len();
    let (q, r) = (n / k, n % k);
    let want = q + usize::from(g < r);
    if g == k - 1 {
        // The rest: connected by construction, and the right size by arithmetic.
        for v in 0..n {
            if alive[v] {
                group_of[v] = g;
            }
        }
        return true;
    }
    let cut0 = articulation(adj, alive);
    let mut seeds: Vec<usize> = (0..n).filter(|&v| alive[v] && !cut0[v]).collect();
    seeds.sort_by_key(|&v| (from_end[v], v));
    for &seed in seeds.iter().take(12) {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let (saved_group, saved_alive) = (group_of.clone(), alive.clone());
        if grow_exact(adj, g, want, seed, from_end, group_of, alive)
            && peel_group(adj, k, g + 1, from_end, group_of, alive, budget)
        {
            return true;
        }
        *group_of = saved_group;
        *alive = saved_alive;
    }
    false
}

/// Grows group `g` from `seed` to exactly `want` nodes, keeping the rest connected.
fn grow_exact(
    adj: &[Vec<usize>],
    g: usize,
    want: usize,
    seed: usize,
    from_end: &[usize],
    group_of: &mut [usize],
    alive: &mut [bool],
) -> bool {
    let n = adj.len();
    group_of[seed] = g;
    alive[seed] = false;
    let mut size = 1;
    let mut frontier: Vec<usize> = adj[seed].iter().copied().filter(|&w| alive[w]).collect();
    while size < want {
        let cut = articulation(adj, alive);
        frontier.retain(|&v| alive[v]);
        let pick = frontier
            .iter()
            .copied()
            .filter(|&v| !cut[v])
            .max_by_key(|&v| {
                let touching = adj[v].iter().filter(|&&w| group_of[w] == g).count();
                (
                    touching,
                    std::cmp::Reverse(from_end[v]),
                    std::cmp::Reverse(v),
                )
            });
        let take: Vec<usize> = match pick {
            Some(v) => vec![v],
            None => {
                // Only bridges left: take one with the small pieces it would cut off, if they
                // fit; the rest stays one piece.
                let mut best: Option<Vec<usize>> = None;
                for &v in frontier.iter().filter(|&&v| cut[v]) {
                    let mut pieces: Vec<Vec<usize>> = Vec::new();
                    let mut seen = vec![false; n];
                    seen[v] = true;
                    for &w in &adj[v] {
                        if !alive[w] || seen[w] {
                            continue;
                        }
                        let d = bfs(adj, &[w], |u| alive[u] && u != v);
                        let piece: Vec<usize> = (0..n).filter(|&u| d[u] != NONE).collect();
                        for &u in &piece {
                            seen[u] = true;
                        }
                        pieces.push(piece);
                    }
                    pieces.sort_by_key(|p| std::cmp::Reverse(p.len()));
                    let small: Vec<usize> = pieces.iter().skip(1).flatten().copied().collect();
                    if size + 1 + small.len() <= want
                        && best.as_ref().map_or(true, |b| small.len() + 1 < b.len())
                    {
                        let mut t = vec![v];
                        t.extend(small);
                        best = Some(t);
                    }
                }
                match best {
                    Some(t) => t,
                    None => return false,
                }
            }
        };
        for v in take {
            group_of[v] = g;
            alive[v] = false;
            size += 1;
            frontier.extend(adj[v].iter().copied().filter(|&w| alive[w]));
        }
    }
    true
}

/// The automatic group prefixes: A, B, …, Z, AA, AB, …
pub fn letters(i: usize) -> String {
    let mut i = i;
    let mut out = Vec::new();
    loop {
        out.push((b'A' + (i % 26) as u8) as char);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    out.iter().rev().collect()
}

/// A distinct colour per group: a fixed palette, then evenly spread hues.
pub fn color(i: usize) -> String {
    const PALETTE: [&str; 12] = [
        "#E69F00", "#56B4E9", "#009E73", "#F0E442", "#0072B2", "#D55E00", "#CC79A7", "#8C564B",
        "#7F7F7F", "#BCBD22", "#17BECF", "#9467BD",
    ];
    if i < PALETTE.len() {
        return PALETTE[i].to_string();
    }
    // Golden-angle hues, alternating lightness.
    let h = (i as f64 * 137.508) % 360.0;
    let (s, l) = (0.65, if i % 2 == 0 { 0.5 } else { 0.68 });
    let c = (1.0 - (2.0 * l - 1.0f64).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", to(r), to(g), to(b))
}
