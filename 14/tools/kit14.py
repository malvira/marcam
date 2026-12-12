"""Survey 14 Z1 check kit: the before/after rings programs as air runs (spindle off, no stock),
and their times under the feed rule Mar measured on the Z1 (survey 12, 2026-12-11):

- A alone: F is degrees per minute.
- A with X (or Y, Z): the move takes the longer of the linear travel and A's arc at the tip's
  true distance from the axis, over F (mm/min).
- No G93.

Also how fast A turns on each move under that rule, against the cap (3600 deg/min) item 14 is
for, and what marcam's estimate (degrees_as_length: sqrt(dx2+dz2+da2)/F) says.

    python -I tools/kit14.py            (from the z1-check folder)
"""
import math
import re
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent
GEN = KIT / "gen"
CAP = 3600.0  # item 14's max_a_rate
FMAX = 4000.0  # the Z1's feed clamp (marcam's profile)
A_MAX = 21600.0  # the A axis's top rate in marcam's Z1 profile (deg/min): not measured


def air(src, dst, title):
    out = [f"({title})",
           "(Run with NO stock in the chuck: the tip passes 3 to 4.2 mm from the axis, as in the real job.)",
           "(Zero: X0 at least 40 mm in front of the jaw faces, Y0 and Z0 on the rotation axis. Spindle stays OFF.)"]
    for line in src.read_text().splitlines():
        if line.startswith("M3 "):
            out.append("(M3 S12000 taken out: the spindle stays off in this air run)")
            continue
        out.append(line)
    dst.write_text("\n".join(out) + "\n")


def moves(text):
    p = {"X": None, "Y": 0.0, "Z": None, "A": None}
    motion, feed = None, None
    for n, line in enumerate(text.splitlines(), 1):
        code = re.sub(r"\([^)]*\)", "", line).upper()
        w = dict((c, float(v)) for c, v in re.findall(r"([A-Z])\s*([-+]?\d*\.?\d+)", code))
        gs = [int(round(float(v))) for v in re.findall(r"G\s*([-+]?\d*\.?\d+)", code)]
        for g in gs:
            if g in (0, 1):
                motion = g
        if 92 in gs:
            if "A" in w:
                p["A"] = w["A"]
            continue
        if "F" in w:
            feed = w["F"]
        q = dict(p)
        for k in "XYZA":
            if k in w:
                q[k] = w[k]
        if any(k in w for k in "XYZA") and motion == 1 and None not in p.values():
            yield n, p, q, feed
        p = q


def analyse(text):
    est = z1 = z1_nomax = 0.0
    deg_mixed = t_rest = 0.0
    n = over = over_pure = mixed = 0
    worst = 0.0
    for line, p, q, f in moves(text):
        dx, dy, dz, da = (q[k] - p[k] for k in "XYZA")
        lin = math.sqrt(dx * dx + dy * dy + dz * dz)
        if lin < 1e-9 and abs(da) < 1e-9:
            continue
        n += 1
        # marcam's estimate: degrees_as_length, F clamped
        fe = min(f, FMAX)
        est += math.sqrt(lin * lin + da * da) / fe
        # the Z1 rule
        if abs(da) < 1e-9:
            t = lin / fe
            t_rest += t
        elif lin < 1e-9:
            t = abs(da) / fe
            t_rest += t
        else:
            deg_mixed += abs(da)
            mixed += 1
            r = (math.hypot(p["Y"], p["Z"]) + math.hypot(q["Y"], q["Z"])) / 2
            arc = r * math.radians(abs(da))
            t = max(lin, arc) / fe
        z1_nomax += t
        rate = abs(da) / t if t > 0 else 0.0
        if rate > CAP * 1.001:
            over += 1
            if lin < 1e-9:
                over_pure += 1
        worst = max(worst, rate)
        z1 += max(t, abs(da) / A_MAX)
    return dict(moves=n, mixed=mixed, est=est * 60, z1=z1 * 60, z1_nomax=z1_nomax * 60,
                over=over, over_pure=over_pure, worst=worst,
                deg_mixed=deg_mixed, t_rest=t_rest * 60)


def mmss(s):
    return f"{int(s // 60)}:{s % 60:04.1f}"


def main():
    air(GEN / "before" / "rings.nc", KIT / "01_before_air.nc",
        "14 Z1 check 01: rings BEFORE the A-rate cap, in air")
    air(GEN / "after" / "rings.nc", KIT / "02_after_air.nc",
        "14 Z1 check 02: rings AFTER the A-rate cap, max_a_rate 3600, in air")
    rep = ["# Independent check (tools/kit14.py)", "",
           f"Feed moves only (the tool change and dwells, about 1:03, come on top). F clamped at {FMAX:.0f}. "
           f"'Z1 rule' with A limited to {A_MAX:.0f} deg/min (the profile's figure, not measured) and with no "
           "A limit at all. 'A over the cap': moves on which A would turn faster than 3600 deg/min under "
           "the Z1 rule.", "",
           "| file | feed moves | moves with Z and A | marcam's estimate | Z1 rule | Z1 rule, A unlimited | A over the cap | of them pure A | fastest A (deg/min) |",
           "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    rep2 = []
    for f in ["01_before_air.nc", "02_after_air.nc"]:
        a = analyse((KIT / f).read_text())
        rep.append(f"| {f} | {a['moves']} | {a['mixed']} | {mmss(a['est'])} | {mmss(a['z1'])} | "
                   f"{mmss(a['z1_nomax'])} | {a['over']} | {a['over_pure']} | {a['worst']:.0f} |")
        rep2.append(f"- {f}: A turns {a['deg_mixed']:.0f} degrees on moves with Z and A; the other moves take "
                    f"{mmss(a['t_rest'])}. If those moves run at A's top rate, Studio's time less 1:03 less "
                    f"{mmss(a['t_rest'])} is {a['deg_mixed']:.0f} degrees over that rate.")
    rep += ["", "To read A's top rate from Studio's run time:"] + rep2
    (KIT / "check_report.md").write_text("\n".join(rep) + "\n")
    print("\n".join(rep))


if __name__ == "__main__":
    sys.exit(main())
