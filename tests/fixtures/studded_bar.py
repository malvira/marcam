"""A 12 mm bar studded with square bosses all round (the toolpath survey's item 7, studded_bar.scad):
6 rings of 8 bosses, 3 x 3 mm, 1.5 mm off the bar, every other ring turned half a pitch; the
rings 2 mm apart along X. Rotary adaptive finishing with a 2 mm ball fell off a boss's edge
there, the straight move under it (tests/studded_bar.rs)."""
import math, struct, sys
tris = []
def quad(a, b, c, d):
    tris.append((a, b, c)); tris.append((a, c, d))
# (OpenSCAD's rotate([0, 90, 0]): its Z along X, its X down Z)
def rot(p):
    x, y, z = p
    return (z, y, -x)
# the bar: a 96-gon prism, r 6, X 0..40, closed at its ends
n, r, L = 96, 6.0, 40.0
for k in range(n):
    a0, a1 = 2 * math.pi * k / n, 2 * math.pi * (k + 1) / n
    p = lambda z, a: rot((r * math.cos(a), r * math.sin(a), z))
    quad(p(0, a1), p(0, a0), p(L, a0), p(L, a1))
    tris.append((rot((0, 0, 0)), p(0, a0), p(0, a1)))
    tris.append((rot((0, 0, L)), p(L, a1), p(L, a0)))
# the bosses: cubes [2, 3, 3] from (5.5, -1.5, z - 1.5), turned about the bar's axis
def cube(o, s, ang):
    c, sn = math.cos(ang), math.sin(ang)
    def v(i, j, k):
        x, y, z = o[0] + s[0] * i, o[1] + s[1] * j, o[2] + s[2] * k
        return rot((x * c - y * sn, x * sn + y * c, z))
    for f in [((0,0,0),(0,1,0),(1,1,0),(1,0,0)), ((0,0,1),(1,0,1),(1,1,1),(0,1,1)),
              ((0,0,0),(1,0,0),(1,0,1),(0,0,1)), ((0,1,0),(0,1,1),(1,1,1),(1,1,0)),
              ((0,0,0),(0,0,1),(0,1,1),(0,1,0)), ((1,0,0),(1,1,0),(1,1,1),(1,0,1))]:
        quad(*[v(*q) for q in f])
for i in range(6):
    for j in range(8):
        ang = math.radians((j + (0.5 if i % 2 == 1 else 0)) * 360 / 8)
        cube((5.5, -1.5, 6 + 5 * i - 1.5), (2.0, 3.0, 3.0), ang)
with open(sys.argv[1], "wb") as f:
    f.write(b"marcam test: studded bar".ljust(80, b" "))
    f.write(struct.pack("<I", len(tris)))
    for t in tris:
        f.write(struct.pack("<3f", 0, 0, 0))
        for v in t:
            f.write(struct.pack("<3f", *v))
        f.write(b"\0\0")
