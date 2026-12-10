# Survey item 33: the rest finish's toolpath (the program's second operation) from before.nc and
# after.nc, same views and scale: top and isometric, cutting / slowed descents / rapids.
import sys, struct
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.collections import LineCollection, PolyCollection
from mpl_toolkits.mplot3d.art3d import Line3DCollection, Poly3DCollection

def load_stl(p):
    b = open(p, "rb").read()
    if b[:5] == b"solid" and b"facet" in b[:400]:
        v = [tuple(map(float, l.split()[1:4])) for l in b.decode().splitlines() if l.strip().startswith("vertex")]
    else:
        n = struct.unpack("<I", b[80:84])[0]; v = []
        for i in range(n):
            f = struct.unpack("<12f", b[84 + 50 * i: 84 + 50 * i + 48]); v += [f[3:6], f[6:9], f[9:12]]
    return [v[i:i + 3] for i in range(0, len(v), 3)]

def segs(nc, feed):
    lines = open(nc).read().splitlines()
    starts = [i for i, l in enumerate(lines) if l.startswith("(--- 3D ")]
    p = [0.0, 0.0, 0.0]; mode = 0; f = feed
    out = {"cut": [], "slow": [], "rapid": []}
    for i, l in enumerate(lines):
        code = l.split("(")[0].split(";")[0]
        q = p[:]
        for w in code.split():
            c = w[0]
            try: v = float(w[1:])
            except ValueError: continue
            if c in "XYZ": q["XYZ".index(c)] = v
            elif c == "G" and v in (0, 1): mode = int(v)
            elif c == "F": f = v
        if q != p and i > starts[1]:
            k = "rapid" if mode == 0 else ("slow" if f < 0.9 * feed else "cut")
            out[k].append((tuple(p), tuple(q)))
        p = q
    return out

tris = load_stl(sys.argv[1])
runs = [("before", "Before: rest finish in rows", "2 h 29 min, most left 0.022 mm"),
        ("after", "After: along the corners", "11 min 16 s, most left 0.011 mm")]
col = {"cut": "#1f6fd1", "slow": "#e0601b", "rapid": "#2aa84a"}
lab = {"cut": "cutting F600", "slow": "descents slowed toward the plunge feed", "rapid": "rapids"}
for name, title, sub in runs:
    s = segs(f"{sys.argv[2]}/{name}.nc", 600.0)
    # top view
    fig, ax = plt.subplots(figsize=(10, 7), dpi=150)
    ax.add_collection(PolyCollection([[(a[0], a[1]) for a in t] for t in tris if t[0][2] + t[1][2] + t[2][2] < -0.3],
                                     facecolor="#dddddd", edgecolor="none", zorder=0))
    for k in ("cut", "slow", "rapid"):
        if s[k]:
            ax.add_collection(LineCollection([[(a[0], a[1]), (b[0], b[1])] for a, b in s[k]], colors=col[k],
                                             linewidths=0.35 if k == "cut" else 0.6, label=f"{lab[k]} ({len(s[k])} moves)", zorder=2 if k != "rapid" else 3))
    ax.set_xlim(12, 48); ax.set_ylim(7, 33); ax.set_aspect("equal")
    ax.set_title(f"{title}: rest finish, 1 mm ball, top view\n{sub}")
    ax.set_xlabel("X mm"); ax.set_ylabel("Y mm"); ax.legend(loc="upper right", fontsize=8)
    fig.tight_layout(); fig.savefig(f"{sys.argv[3]}/{name}_rest_top.png"); plt.close(fig)
    # isometric
    fig = plt.figure(figsize=(10, 7), dpi=150); ax = fig.add_subplot(projection="3d")
    ax.add_collection3d(Poly3DCollection([t for t in tris if all(12 <= v[0] <= 48 and 7 <= v[1] <= 33 for v in t)],
                                         facecolor="#cccccc", edgecolor="none", alpha=0.35))
    for k in ("cut", "slow", "rapid"):
        if s[k]:
            ax.add_collection3d(Line3DCollection(s[k], colors=col[k], linewidths=0.3 if k == "cut" else 0.5, label=lab[k]))
    ax.set_xlim(12, 48); ax.set_ylim(7, 33); ax.set_zlim(-8, 4)
    ax.set_box_aspect((36, 26, 12)); ax.view_init(elev=35, azim=-60)
    ax.set_title(f"{title}: rest finish, 1 mm ball\n{sub}"); ax.legend(loc="upper left", fontsize=8)
    fig.tight_layout(); fig.savefig(f"{sys.argv[3]}/{name}_rest_iso.png"); plt.close(fig)
    print(name, {k: len(v) for k, v in s.items()})
