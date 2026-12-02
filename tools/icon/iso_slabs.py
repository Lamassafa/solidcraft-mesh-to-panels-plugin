"""Isometric triangular-slab icons in SolidCraft's icon style (canonical projection, palette roles,
2.55 outlines, round joins). A big triangle in some plane is split into four slabs with gaps; the
middle slab is blue and lifted along the plane's normal."""
import math, sys, json
import numpy as np
INK, P1, P2, P3, A1, A2, A3 = "#34465b", "#e2e8ef", "#b8c3cf", "#8e9faf", "#b9ddf8", "#328bd3", "#236ead"
VIEW = np.array([1.0, 1.0, 1.0]) / math.sqrt(3)

def make(cfg):
    K = cfg.get("K", 1.0)
    tilt = math.radians(cfg.get("tilt", 0.0))      # plane tilted about the screen-horizontal axis
    spin = math.radians(cfg.get("spin", 0.0))      # big triangle turned in its plane
    T, LIFT, GAP, R = cfg["T"], cfg["LIFT"], cfg["GAP"], cfg["R"]
    # Plane axes: e1 along the screen-horizontal direction (x - y), e2 along (x + y) tilted up.
    h = np.array([1.0, -1.0, 0.0]) / math.sqrt(2)            # screen horizontal
    d = np.array([-1.0, -1.0, 0.0]) / math.sqrt(2)           # away from the viewer (screen up)
    e2 = d * math.cos(tilt) + np.array([0, 0, 1.0]) * math.sin(tilt)
    e1 = h
    n = np.cross(e1, e2); n = n / np.linalg.norm(n)
    if n @ VIEW < 0: n = -n
    # Big triangle (equilateral, circumradius R), apex along +e2 (spin 0) in plane coords.
    big = [(R * math.sin(spin + k * 2 * math.pi / 3), R * math.cos(spin + k * 2 * math.pi / 3)) for k in range(3)]
    A, B, C = big
    mid = lambda p, q: ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)
    AB, BC, CA = mid(A, B), mid(B, C), mid(C, A)
    def shrink(tri, g):
        a = [math.dist(tri[(k + 1) % 3], tri[(k + 2) % 3]) for k in range(3)]
        s = sum(a); ix = sum(a[k] * tri[k][0] for k in range(3)) / s; iy = sum(a[k] * tri[k][1] for k in range(3)) / s
        area2 = abs((tri[1][0]-tri[0][0])*(tri[2][1]-tri[0][1]) - (tri[2][0]-tri[0][0])*(tri[1][1]-tri[0][1]))
        r = area2 / s; f = (r - g) / r
        return [(ix + (p[0] - ix) * f, iy + (p[1] - iy) * f) for p in tri]
    centre = np.array(cfg.get("centre", [0, 0, 0.0]))
    def P(u, v, w):
        return centre + e1 * u + e2 * v + n * w
    slabs = []
    for tri, blue in (([A, AB, CA], False), ([AB, B, BC], False), ([CA, BC, C], False), ([AB, BC, CA], True)):
        t = shrink(tri, GAP)
        if not blue and cfg.get("PULL"):
            cx_, cy_ = sum(p[0] for p in t) / 3, sum(p[1] for p in t) / 3; d_ = math.hypot(cx_, cy_)
            t = [(p[0] - cx_ / d_ * cfg["PULL"], p[1] - cy_ / d_ * cfg["PULL"]) for p in t]
        z0 = LIFT if blue else 0.0
        th = cfg.get("CT", T) if blue else (0.0 if cfg.get("outer_flat") else T)
        lo = [P(u, v, z0) for u, v in t]; hi = [P(u, v, z0 + th) for u, v in t]
        if th == 0.0:
            slabs.append((blue, [(hi, n)], np.mean(hi, axis=0)))
            continue
        faces = [(hi, n)]
        cx = np.mean([p for p in hi], axis=0)
        for k in range(3):
            q = [lo[k], lo[(k + 1) % 3], hi[(k + 1) % 3], hi[k]]
            fn = np.cross(q[1] - q[0], q[3] - q[0]); fn = fn / np.linalg.norm(fn)
            if fn @ (np.mean(q, axis=0) - np.mean(lo + hi, axis=0)) < 0: fn = -fn
            faces.append((q, fn))
        slabs.append((blue, faces, np.mean(lo + hi, axis=0)))
    # Project (canonical: x/y/z, screen_x = cx + (x-y)√3/2·K, screen_y = cy + (x+y)/2·K - z·K).
    def proj(p, cx, cy): return (cx + (p[0] - p[1]) * math.sqrt(3) / 2 * K, cy + (p[0] + p[1]) / 2 * K - p[2] * K)
    pts = [proj(p, 0, 0) for _, faces, _ in slabs for f, _ in faces for p in f]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    cx, cy = 32 - (min(xs) + max(xs)) / 2, 32 - (min(ys) + max(ys)) / 2   # centre the artwork
    out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', "  <title>Mesh to panels</title>"]
    def path(face): return "M" + "L".join("%.2f %.2f" % proj(p, cx, cy) for p in face) + "Z"
    # Far slabs first; each slab: visible side faces, then its top.
    for blue, faces, c in sorted(slabs, key=lambda s: (s[2] @ VIEW)):
        vis = [(f, fn) for f, fn in faces if fn @ VIEW > 1e-6]
        for f, fn in sorted(vis, key=lambda x: x[1] @ VIEW):
            if abs(fn @ n) > 0.99:  # the slab's main face
                col = A1 if blue else P1
            else:   # side faces: screen-left vs screen-right shading
                left = (fn[1] - fn[0]) > 0
                if blue and cfg.get("center_side"):
                    col = A2
                else:
                    col = (A2 if left else A3) if blue else (P2 if left else P3)
            out.append('  <path d="%s" fill="%s"/>' % (path(f), col))
        for f, fn in vis:
            out.append('  <path d="%s" fill="none" stroke="%s" stroke-width="%s" stroke-linejoin="round" stroke-linecap="round"/>' % (path(f), (INK if cfg.get("center_ink") else A3) if blue else INK, cfg.get("center_stroke", cfg.get("stroke", 2.55)) if blue else cfg.get("stroke", 2.55)))
    out.append("</svg>")
    ext = (min(xs) + cx, max(xs) + cx, min(ys) + cy, max(ys) + cy)
    return "\n".join(out) + "\n", ext

if __name__ == "__main__":
    variants = json.load(open(sys.argv[1]))
    for name, cfg in variants.items():
        svg, ext = make(cfg)
        open(name + ".svg", "w").write(svg)
        print(name, "x %.1f..%.1f  y %.1f..%.1f" % ext)
