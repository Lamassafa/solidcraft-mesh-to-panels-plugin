"""Clean a triangle mesh for Mesh to Panels: re-pair badly shaped triangles by edge flips.

Vertices never move: only which triangles join them. A flip of edge (a, b), shared by triangles
(a, b, c) and (b, a, d), replaces them with (c, d, b)... across the other diagonal c-d. A flip is
kept only if it
  - makes the worse of the two triangles better shaped (larger smallest angle),
  - does not fold the surface more sharply than before at any of the five edges involved,
  - moves the surface by at most MAX_DEVIATION mm (the height of the tetrahedron a, b, c, d over
    its larger face pair, which bounds how far the new pair lies from the old one),
  - keeps the mesh manifold (c-d is not already an edge).

Usage: python3 cleanup.py in.stl out.stl [max_deviation_mm (default 10)]
"""

import struct
import sys
from collections import defaultdict

import numpy as np

MIN_ANGLE_TARGET = 20.0  # degrees: triangles with a smaller angle are candidates
MAX_ANGLE_TARGET = 120.0  # degrees: and those with a larger one
MAX_REL = 0.05  # a flip may move the surface by at most 5 % of the flipped edge's length


def read_stl(path):
    data = open(path, "rb").read()
    n = struct.unpack("<I", data[80:84])[0]
    if 84 + 50 * n == len(data):
        tris = np.frombuffer(data[84:], dtype=np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")]))["v"]
        tris = tris.astype(float)
    else:  # ASCII
        pts = [list(map(float, l.split()[1:4])) for l in data.decode().splitlines() if l.strip().startswith("vertex")]
        tris = np.array(pts).reshape(-1, 3, 3)
    index, verts, faces = {}, [], []
    for t in tris:
        f = []
        for p in t:
            k = tuple(np.round(p, 5))
            if k not in index:
                index[k] = len(verts)
                verts.append(p)
            f.append(index[k])
        faces.append(f)
    return np.array(verts), [list(f) for f in faces]


def write_stl(path, V, F, name=b"cleaned"):
    out = bytearray(name.ljust(80, b" ")[:80])
    out += struct.pack("<I", len(F))
    for f in F:
        a, b, c = V[f[0]], V[f[1]], V[f[2]]
        n = np.cross(b - a, c - a)
        n = n / (np.linalg.norm(n) or 1.0)
        out += struct.pack("<12fH", *n, *a, *b, *c, 0)
    open(path, "wb").write(bytes(out))


def angles(V, f):
    out = []
    for k in range(3):
        a, b, c = V[f[k]], V[f[(k + 1) % 3]], V[f[(k + 2) % 3]]
        u, w = b - a, c - a
        cos = u @ w / (np.linalg.norm(u) * np.linalg.norm(w))
        out.append(np.degrees(np.arccos(np.clip(cos, -1, 1))))
    return out


def normal(V, f):
    n = np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]])
    return n / np.linalg.norm(n)


def fold(V, f, g):
    return np.degrees(np.arccos(np.clip(normal(V, f) @ normal(V, g), -1, 1)))


def edge_map(F):
    E = defaultdict(list)
    for t, f in enumerate(F):
        for k in range(3):
            a, b = f[k], f[(k + 1) % 3]
            E[(min(a, b), max(a, b))].append((t, k))
    return E


def quality(V, f):
    """Worse of: smallest angle, and 180 - largest angle (a cap is as bad as a needle)."""
    a = angles(V, f)
    return min(min(a), 180.0 - max(a))


def try_flip(V, F, E, key, max_dev):
    sides = E[key]
    if len(sides) != 2:
        return None
    (t1, k1), (t2, k2) = sides
    f1, f2 = F[t1], F[t2]
    a, b = f1[k1], f1[(k1 + 1) % 3]  # edge a→b in t1, b→a in t2
    c = f1[(k1 + 2) % 3]
    d = f2[(k2 + 2) % 3]
    if c == d or (min(c, d), max(c, d)) in E:
        return None
    n1, n2 = [c, a, d], [d, b, c]  # same orientation as the pair
    for n in (n1, n2):
        if np.linalg.norm(np.cross(V[n[1]] - V[n[0]], V[n[2]] - V[n[0]])) < 1e-9:
            return None
    # New triangles must face the same way as the old ones (no turning inside out).
    old_n = normal(V, f1) + normal(V, f2)
    if normal(V, n1) @ old_n <= 0 or normal(V, n2) @ old_n <= 0:
        return None
    before = min(quality(V, f1), quality(V, f2))
    after = min(quality(V, n1), quality(V, n2))
    if after <= before + 1.0:
        return None
    # How far the surface moves: the tetrahedron's volume over its largest face pair.
    vol = abs(np.dot(V[b] - V[a], np.cross(V[c] - V[a], V[d] - V[a]))) / 6.0
    areas = [np.linalg.norm(np.cross(V[q] - V[p], V[r] - V[p])) / 2 for p, q, r in (n1, n2, f1, f2)]
    dev = 3.0 * vol / max(max(areas), 1e-9)
    # At most MAX_REL of the edge being flipped, and never more than max_dev mm.
    if dev > min(max_dev, MAX_REL * np.linalg.norm(V[b] - V[a])):
        return None
    # Folds at the four outer edges and the new middle edge: no sharper than the sharpest before.
    def outer_folds(pair, new_faces):
        out = []
        for f in new_faces:
            for k in range(3):
                p, q = f[k], f[(k + 1) % 3]
                kk = (min(p, q), max(p, q))
                for (t, _) in E.get(kk, []):
                    if t not in pair:
                        out.append(fold(V, f, F[t]))
        return out

    old_folds = outer_folds((t1, t2), [f1, f2]) + [fold(V, f1, f2)]
    new_folds = outer_folds((t1, t2), [n1, n2]) + [fold(V, n1, n2)]
    if max(new_folds) > max(old_folds) + 1e-6:
        return None
    return (t1, t2, n1, n2, before, after, dev, max(old_folds), max(new_folds))


def clean(V, F, max_dev):
    log = []
    for _round in range(50):
        E = edge_map(F)
        # Worst triangles first; for each, its edges longest first.
        bad = sorted(range(len(F)), key=lambda t: quality(V, F[t]))
        changed = False
        for t in bad:
            f = F[t]
            a = angles(V, f)
            if min(a) >= MIN_ANGLE_TARGET and max(a) <= MAX_ANGLE_TARGET:
                break
            edges = sorted(range(3), key=lambda k: -np.linalg.norm(V[f[(k + 1) % 3]] - V[f[k]]))
            for k in edges:
                p, q = f[k], f[(k + 1) % 3]
                r = try_flip(V, F, E, (min(p, q), max(p, q)), max_dev)
                if r:
                    t1, t2, n1, n2, before, after, dev, of, nf = r
                    log.append((t1, t2, before, after, dev, of, nf))
                    F[t1], F[t2] = n1, n2
                    changed = True
                    break
            if changed:
                break
        if not changed:
            break
    return F, log


def check(V, F):
    E = edge_map(F)
    bad = [k for k, s in E.items() if len(s) != 2]
    same_dir = 0
    for k, s in E.items():
        if len(s) == 2:
            (t1, k1), (t2, k2) = s
            if F[t1][k1] == F[t2][k2]:
                same_dir += 1
    vol = sum(np.dot(V[f[0]], np.cross(V[f[1]], V[f[2]])) for f in F) / 6.0
    return len(bad), same_dir, vol


def surface_distance(V, F_old, F_new, samples=6):
    """Largest distance from points on the new surface to the old one (mm)."""
    T = np.array([[V[i] for i in f] for f in F_old])
    a, b, c = T[:, 0], T[:, 1], T[:, 2]

    def dist_to_old(p):
        # Point-to-triangle distance against every old triangle (vectorised Ericson).
        ab, ac, ap = b - a, c - a, p - a
        d1, d2 = (ab * ap).sum(1), (ac * ap).sum(1)
        bp = p - b
        d3, d4 = (ab * bp).sum(1), (ac * bp).sum(1)
        cp = p - c
        d5, d6 = (ab * cp).sum(1), (ac * cp).sum(1)
        va = d3 * d6 - d5 * d4
        vb = d5 * d2 - d1 * d6
        vc = d1 * d4 - d3 * d2
        den = va + vb + vc
        den[den == 0] = 1e-30
        v, w = vb / den, vc / den
        q = a + ab * v[:, None] + ac * w[:, None]
        # Outside the triangle: fall back to the three edges.
        inside = (va >= 0) & (vb >= 0) & (vc >= 0)
        best = np.where(inside, np.linalg.norm(p - q, axis=1), np.inf)
        for s0, s1 in ((a, b), (b, c), (c, a)):
            e = s1 - s0
            tt = np.clip(((p - s0) * e).sum(1) / (e * e).sum(1), 0, 1)
            best = np.minimum(best, np.linalg.norm(p - (s0 + e * tt[:, None]), axis=1))
        return best.min()

    worst = 0.0
    for f in F_new:
        if f in F_old:
            continue
        P = [V[i] for i in f]
        for i in range(samples + 1):
            for j in range(samples + 1 - i):
                u, v = i / samples, j / samples
                p = P[0] + (P[1] - P[0]) * u + (P[2] - P[0]) * v
                worst = max(worst, dist_to_old(p))
    return worst


if __name__ == "__main__":
    src, dst = sys.argv[1], sys.argv[2]
    max_dev = float(sys.argv[3]) if len(sys.argv) > 3 else 10.0
    V, F = read_stl(src)
    F0 = [list(f) for f in F]
    print(f"{src}: {len(V)} vertices, {len(F)} triangles")
    F, log = clean(V, [list(f) for f in F], max_dev)
    for t1, t2, before, after, dev, of, nf in log:
        print(f"  flipped between triangles {t1} and {t2}: worst angle {before:.1f}° -> {after:.1f}°, "
              f"surface moves <= {dev:.1f} mm, sharpest fold {of:.0f}° -> {nf:.0f}°")
    open_edges, wrong, vol0 = check(V, F0)
    open_edges2, wrong2, vol = check(V, F)
    print(f"flips: {len(log)}; closed/manifold: {open_edges2 == 0} (was {open_edges == 0}); "
          f"consistent winding: {wrong2 == 0}; volume {vol0/1e9:.5f} -> {vol/1e9:.5f} m3 ({(vol-vol0)/vol0*100:+.3f} %)")
    print(f"largest distance from the new surface to the original: {surface_distance(V, F0, F):.2f} mm")
    write_stl(dst, V, F)
    print("written", dst)
