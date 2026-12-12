"""Survey 26a Z1 check kit: write 01 (hand-made G18 sense test) and 02 (air copies of the
fixture programs), then check every program independently of marcam.

The checker reads G0/G1/G2/G3 with G17/G18 the RS274/NIST way: in G18 the arc is in the Z-X
plane, its first axis Z, its second X, offsets K (Z) and I (X); G3 is counter-clockwise looking
from +Y toward -Y (positive turn about +Y). Nothing of marcam's arc code is used.

    python -I tools/kit26a.py            (from the z1-check folder)
"""
import math
import re
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent
GEN = KIT / "gen"
STOCK_R = 10.5  # the fixture's bar: 21 mm across

# ---------------------------------------------------------------- 01: the direction test
BAR_TOP_01 = 12.5  # 01 is safe on any bar up to 25 mm across
BASE_Z = 30.0
R01 = 10.0


def write_01():
    L = [
        "(26a Z1 check 01: which way a G18 arc turns. In air. Spindle stays OFF. Nothing is cut.)",
        "(Zero: X0 front face of the bar, Y0 and Z0 on the rotation axis. A stays at 0.)",
        "(Any bar up to 25 mm across, at least 45 mm out of the chuck.)",
        "(Right: both arcs rise to Z40. Wrong firmware sense: they dip to Z20, still 7.5 mm over the bar.)",
        "G21 G90 G94",
        "G54",
        "G17",
        "T1 M6 (tool change + tool length measurement)",
        "G0 Z30.000",
        "G0 X-28.000 Y0.000 A0.000",
        "(MARKER 1: one short hop up 3 mm and back, then a 2 s pause)",
        "G1 Z33.000 F300",
        "G1 Z30.000 F300",
        "G4 P2",
        "(TEST 1: G18 G3 left to right. Must RISE to Z40 over X-18 and come back down to Z30 at X-8)",
        "G18 G3 X-8.000 Z30.000 I10.000 K0.000 F300",
        "G4 P2",
        "(MARKER 2: two short hops, then a 2 s pause)",
        "G1 Z33.000 F300",
        "G1 Z30.000 F300",
        "G1 Z33.000 F300",
        "G1 Z30.000 F300",
        "G4 P2",
        "(TEST 2: G2 right to left, still in G18. Must RISE to Z40 again and come back to Z30 at X-28)",
        "G2 X-28.000 Z30.000 I-10.000 K0.000 F300",
        "G4 P2",
        "(TEST 3: back to G17. A half circle flat in X Y at Z30: the tool goes toward the back by 10 mm)",
        "(round the left side, Z must NOT move. Then straight back to Y0 and a short straight X move)",
        "G17",
        "G1 X-18.000 F300",
        "G2 X-18.000 Y10.000 I0.000 J5.000 F300",
        "G1 Y0.000 F300",
        "G1 X-8.000 F300",
        "G4 P2",
        "M5",
        "G0 Z30.000",
        "M30",
    ]
    (KIT / "01_g18_sense_air.nc").write_text("\n".join(L) + "\n")


# ---------------------------------------------------------------- the reader
WORD = re.compile(r"([A-Z])\s*([-+]?\d*\.?\d+)")


def words(line):
    line = line.split(";")[0]
    line = re.sub(r"\([^)]*\)", "", line)
    return [(c, float(v)) for c, v in WORD.findall(line.upper())]


def run(text, step=0.02, flip=False):
    """Every point the controller passes through: (x, y, z, a, line, feed?, motion).
    flip: read G2 as G3 and G3 as G2 (a firmware that turns the wrong way)."""
    p = {"X": None, "Y": None, "Z": None, "A": None}
    plane, motion = 17, None
    pts, arcs, issues = [], [], []
    for n, line in enumerate(text.splitlines(), 1):
        w = words(line)
        gs = [int(round(v)) for c, v in w if c == "G"]
        for g in gs:
            if g in (0, 1, 2, 3):
                motion = g
            elif g in (17, 18, 19):
                plane = g
        if 4 in gs or 10 in gs or 92 in gs:
            if 92 in gs:
                for c, v in w:
                    if c == "A":
                        p["A"] = v
            continue
        t = {c: v for c, v in w if c in "XYZA"}
        if not t:
            continue
        q = dict(p)
        q.update(t)
        if motion in (0, 1):
            a0 = [p[k] if p[k] is not None else q[k] for k in "XYZA"]
            a1 = [q[k] for k in "XYZA"]
            if None in a0 or None in a1:
                # (first positioning moves: just take the target)
                pts.append((*[v if v is not None else math.nan for v in a1], n, motion == 1, motion))
            else:
                d = math.dist(a0[:3], a1[:3])
                k = max(1, int(d / step))
                for i in range(1, k + 1):
                    s = i / k
                    pts.append((*[u + (v - u) * s for u, v in zip(a0, a1)], n, motion == 1, motion))
        elif motion in (2, 3):
            off = {c: v for c, v in w if c in "IJK"}
            if plane == 17:
                ua, va, uo, vo = "X", "Y", "I", "J"
            elif plane == 18:
                ua, va, uo, vo = "Z", "X", "K", "I"  # RS274: the Z-X plane
            else:
                ua, va, uo, vo = "Y", "Z", "J", "K"
            u0, v0 = p[ua], p[va]
            cu, cv = u0 + off.get(uo, 0.0), v0 + off.get(vo, 0.0)
            u1, v1 = q[ua], q[va]
            r0 = math.hypot(u0 - cu, v0 - cv)
            r1 = math.hypot(u1 - cu, v1 - cv)
            if abs(r0 - r1) > 0.005:
                issues.append(f"line {n}: arc radius at start {r0:.4f} vs end {r1:.4f}")
            if "A" in t and abs(t["A"] - (p["A"] or 0)) > 1e-9:
                issues.append(f"line {n}: A moves on an arc line")
            ccw = (motion == 3) != flip
            th0 = math.atan2(v0 - cv, u0 - cu)
            th1 = math.atan2(v1 - cv, u1 - cu)
            sw = th1 - th0
            if ccw and sw <= 0:
                sw += 2 * math.pi
            if not ccw and sw >= 0:
                sw -= 2 * math.pi
            arcs.append((n, plane, motion, r0, sw))
            k = max(2, int(abs(sw) * r0 / step))
            lin = [k_ for k_ in "XYZ" if k_ not in (ua, va)][0]
            l0, l1 = p[lin], q[lin]
            for i in range(1, k + 1):
                s = i / k
                th = th0 + sw * s
                pt = dict(q)
                pt[ua] = cu + r0 * math.cos(th)
                pt[va] = cv + r0 * math.sin(th)
                pt[lin] = l0 + (l1 - l0) * s
                pts.append((pt["X"], pt["Y"], pt["Z"], pt["A"] if pt["A"] is not None else 0.0, n, True, motion))
        p = q
    return pts, arcs, issues


def near_path(test, ref, tol_a=1e-6):
    """The largest distance (X-Z, at the same A) from a feed point of `test` to `ref`'s feed path."""
    by_a = {}
    prev = None
    for x, y, z, a, n, feed, m in ref:
        if prev and feed and abs(prev[3] - a) < tol_a and not math.isnan(prev[0]):
            by_a.setdefault(round(a, 4), []).append((prev[0], prev[2], x, z))
        prev = (x, y, z, a)
    worst, where = 0.0, None
    for i, (x, y, z, a, n, feed, m) in enumerate(test):
        if not feed or i % 3:
            continue
        segs = by_a.get(round(a, 4))
        if not segs:
            continue
        best = math.inf
        for ax, az, bx, bz in segs:
            if min(ax, bx) - 1 > x or max(ax, bx) + 1 < x:
                continue
            dx, dz = bx - ax, bz - az
            l2 = dx * dx + dz * dz
            t = 0.0 if l2 == 0 else max(0.0, min(1.0, ((x - ax) * dx + (z - az) * dz) / l2))
            best = min(best, math.hypot(x - ax - t * dx, z - az - t * dz))
        if best > worst and best < math.inf:
            worst, where = best, (n, x, z, a)
    return worst, where


def min_z(pts, feed_only=False):
    zs = [(z, n) for x, y, z, a, n, f, m in pts if not math.isnan(z) and (f or not feed_only)]
    return min(zs) if zs else (math.nan, 0)


# ---------------------------------------------------------------- 02: the fixture in air
def air_copy(src, dst, shift, title):
    out = [f"({title})",
           f"(Every Z of the original program raised by {shift:.3f} mm: Z0 stays on the rotation axis.)",
           "(Spindle stays OFF. Nothing is cut. Same moves, same feeds, same order as the fixture program.)"]
    for line in src.read_text().splitlines():
        if line.startswith("M3 "):
            out.append("(M3 S12000 taken out: the spindle stays off in this air run)")
            continue
        code, sep, com = line.partition("(")
        code = re.sub(r"Z([-+]?\d*\.?\d+)", lambda m_: f"Z{float(m_.group(1)) + shift:.3f}", code)
        out.append(code + sep + com)
    dst.write_text("\n".join(out) + "\n")


def main():
    write_01()
    after, before = (GEN / "after.nc").read_text(), (GEN / "before.nc").read_text()
    # the shift: the lowest point 10 mm over the bar, and, should the firmware turn the arcs the
    # wrong way, the lowest point of the reversed arcs still 5 mm over it
    lo = min(min_z(run(after)[0])[0], min_z(run(before)[0])[0])
    lo_flip = min_z(run(after, flip=True)[0])[0]
    shift = math.ceil(max(STOCK_R + 10 - lo, STOCK_R + 5 - lo_flip) * 2) / 2
    air_copy(GEN / "after.nc", KIT / "02_arcfit_air.nc", shift,
             "26a Z1 check 02: the fixture finish WITH arcs, in air")
    air_copy(GEN / "before.nc", KIT / "02_lines_air.nc", shift,
             "26a Z1 check 02: the fixture finish as straight moves, in air")
    for f in ["03a_rough_cut", "03b_arcfit_cut", "03c_lines_cut"]:
        (KIT / f"{f}.nc").write_text((GEN / f"{f}.nc").read_text())

    rep = ["# Independent check (tools/kit26a.py)", "",
           "RS274 G18 reading (Z-X plane, G3 = counter-clockwise seen from +Y). "
           "Deviation: largest X-Z distance, at the same A, from a point on the arc program to the "
           "straight-move program's path. 'If reversed': the same, reading G2 as G3 and G3 as G2.", "",
           f"02 Z shift: +{shift:.3f} mm.", "",
           "| file | lines | arcs | issues | lowest Z (any move) | lowest Z if arcs reversed | bar top | deviation vs lines | deviation if reversed |",
           "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    pairs = {"02_arcfit_air.nc": "02_lines_air.nc", "03b_arcfit_cut.nc": "gen/ref/ref_03b_as_lines.nc"}
    tops = {"01_g18_sense_air.nc": BAR_TOP_01}
    ok = True
    for f in ["01_g18_sense_air.nc", "02_arcfit_air.nc", "02_lines_air.nc", "03a_rough_cut.nc",
              "03b_arcfit_cut.nc", "03c_lines_cut.nc"]:
        text = (KIT / f).read_text()
        pts, arcs, issues = run(text)
        fpts = run(text, flip=True)[0]
        z, zn = min_z(pts)
        zf, _ = min_z(fpts)
        top = tops.get(f, STOCK_R)
        dev = devf = "-"
        if f in pairs:
            ref = run((KIT / pairs[f]).read_text())[0]
            d, where = near_path(pts, ref)
            df, _ = near_path(fpts, ref)
            dev, devf = f"{d:.4f} mm", f"{df:.2f} mm"
            if d > 0.01:
                ok = False
                issues.append(f"deviation {d:.4f} at {where}")
        if f.startswith("01") or "air" in f:
            if z < top + (15 if f.startswith("01") else 10) - 1e-6 or zf < top + 5 - 1e-6:
                ok = False
                issues.append("clearance below the target")
        if issues:
            ok = False
        rep.append(f"| {f} | {len(text.splitlines())} | {len(arcs)} | {len(issues)} | {z:.3f} (line {zn}) | "
                   f"{zf:.3f} | {top:.1f} | {dev} | {devf} |")
        for i in issues[:5]:
            rep.append(f"|  | {i} | | | | | | | |")
    # 01: where each arc goes, as read
    pts, arcs, _ = run((KIT / "01_g18_sense_air.nc").read_text())
    rep += ["", "01 as read (RS274):"]
    for n, plane, motion, r, sw in arcs:
        seg = [p for p in pts if p[4] == n]
        rep.append(f"- line {n}: G{plane} G{motion} radius {r:.1f}, sweep {math.degrees(sw):+.0f} deg, "
                   f"Z from {min(p[2] for p in seg):.2f} to {max(p[2] for p in seg):.2f}, "
                   f"Y from {min(p[1] for p in seg):.2f} to {max(p[1] for p in seg):.2f}")
    pts, arcs, _ = run((KIT / "01_g18_sense_air.nc").read_text(), flip=True)
    rep += ["", "01 if the firmware turned G18 arcs the wrong way:"]
    for n, plane, motion, r, sw in arcs:
        seg = [p for p in pts if p[4] == n]
        rep.append(f"- line {n}: Z from {min(p[2] for p in seg):.2f} to {max(p[2] for p in seg):.2f}")
    rep += ["", "RESULT: " + ("all checks pass" if ok else "SOME CHECKS FAIL")]
    (KIT / "check_report.md").write_text("\n".join(rep) + "\n")
    print("\n".join(rep))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
