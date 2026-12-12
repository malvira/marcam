"""Survey 44p Z1 check kit: write the staged probe files from the branch's exported program
(gen/after.nc), then run each one in a small independent simulator, twice: G38 words read as
absolute targets (LinuxCNC, grbl: what marcam writes for) and as relative distances (what the
Carvera firmware does: ZProbe::probe_XYZ -> Robot::delta_move).

    python -I tools/kit44p.py            (from the z1-check folder)
"""
import math
import re
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent
GEN = KIT / "gen"
BLOCK = ((0.0, 0.0, -15.0), (50.0, 40.0, 0.0))  # the turned-over block in G55 (fixture)
R = 0.985  # the probe ball's radius (fixture)
STOPS = {"M0": "M0", "M600": "M600"}

HDR = [
    "G21 G90 G94",
]


def stop(kind, text):
    return [f"({text})", kind]


# ---------------------------------------------------------------- stage files
def stage0():
    return [
        "(44p Z1 check 00: do M0 and M600 stop a program on the Z1. In air, spindle OFF, no probing.)",
        "(Before: jog the tool or probe to a spot at least 20 mm above anything. All moves are relative.)",
        "G21 G94",
        "G91",
        "(MARKER 1: one hop up 3 mm and back down)",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "(STOP A: M0 next. If the machine waits here, M0 works: press cycle start or resume)",
        "M0",
        "(MARKER 2: two hops)",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "(STOP B: M600 next. If the machine waits here, M600 works: do not jog, press resume)",
        "M600",
        "(MARKER 3: three hops, then the end)",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "G1 Z3.000 F300",
        "G1 Z-3.000 F300",
        "G90",
        "M5",
        "M30",
    ]


def macro_block(after):
    """The probing block of the exported program: from its first comment to the stop before T1 M6."""
    lines = after.splitlines()
    a = next(i for i, l in enumerate(lines) if "probing the work zero" in l)
    b = next(i for i, l in enumerate(lines) if re.match(r"T\d+ M6", l) and i > a)
    head = [l for l in lines[:a] if re.match(r"G(21|55|17)", l)]
    return head, lines[a:b]


def dry_run(after, kind, lift=20.0):
    """The macro's moves from the jogged spot, all relative (G91), probe moves as G1 at the same
    X Y, every Z `lift` higher, no G10 (no offset is written), the stops kept."""
    _, block = macro_block(after)
    out = [
        f"(44p Z1 check 01: dry run of the probing macro. Nothing is probed, no offset is written.)",
        f"(Before: probe or tool in the spindle, spindle OFF. Jog the tip to {5 + lift:.0f} mm above the block's low X low Y corner.)",
        f"(Every move is relative to that spot: the same path as the macro, {lift:.0f} mm higher. Hand on the stop.)",
        "G21 G94",
    ]
    pos = [0.0, 0.0, 5.0]  # where the macro thinks the jogged spot is (G55)
    for l in block:
        code = l.split("(")[0].strip()
        if not code:
            out.append(l)
            continue
        if code in ("M0",):
            out.append(kind)
            continue
        if code.startswith("G90"):
            continue
        if code.startswith("G10"):
            out.append("(dry run: here the macro writes " + code.replace("(", "").replace(")", "") + ", left out)")
            continue
        m = re.match(r"G(0|1|38\.2|38\.3)\s+(.*)", code)
        if not m:
            out.append(l)
            continue
        g = m.group(1)
        t = {c: float(v) for c, v in re.findall(r"([XYZF])([-+]?\d*\.?\d+)", m.group(2))}
        f = t.pop("F", None)
        d = []
        for k, c in enumerate("XYZ"):
            if c in t:
                d.append(f"{c}{t[c] - pos[k]:.3f}")
                pos[k] = t[c]
        word = "G0" if g == "0" else "G1"
        if g.startswith("38"):
            out.append(f"(dry run: the macro's G{g} {m.group(2)} as a plain move)")
        if not d:
            out.append(f"(dry run: {code} is no move from here)")
            continue
        line = f"G91 {word} {' '.join(d)}"
        if word == "G1":
            line += f" F{f if f is not None else 100:.0f}"
        out.append(line)
    out += [
        "(back to the jogged spot)",
        f"G91 G0 Z{0:.3f}",
        f"G91 G0 X{-pos[0]:.3f} Y{-pos[1]:.3f}",
        f"G91 G0 Z{5.0 - pos[2]:.3f}",
        "G90",
        "M5",
        "M30",
    ]
    return [x for x in out if x != "G91 G0 Z0.000"]


def stage2a():
    return [
        "(44p Z1 check 02a: G38.3 in free air, sideways. Does the firmware read G38 words as a target or as a distance.)",
        "(Before: the 3D probe in, its length measured, spindle OFF. Jog it to a spot with at least 15 mm free on +X and below.)",
        "(This spot becomes G55 X-5 Y0. G55 Z is not touched, so the tool length reference is not touched.)",
        "G21 G90 G94",
        "G55",
        "G10 L20 P2 X-5.000 Y0.000",
        "G4 P2",
        "(G38.3 X5: as a DISTANCE it moves 5 mm and stops at G55 X0. As a TARGET it moves 10 mm to G55 X5.)",
        "(No touch expected and no alarm. Read the DRO and the PRB line: PRB is in machine coordinates.)",
        "G38.3 X5.000 F100",
        "G4 P5",
        "(back 5 mm, relative)",
        "G91",
        "G0 X-5.000",
        "G90",
        "M5",
        "M30",
    ]


def stage2b():
    return [
        "(44p Z1 check 02b: run only if 02a moved 5 mm. Free air descents: G38.3 then G38.2, no touch.)",
        "(Before: the 3D probe in, spindle OFF, jogged to a spot with at least 15 mm free below it.)",
        "G21 G94",
        "(G38.3 Z-5: down 5 mm, no touch, NO alarm expected, a PRB line ending :0)",
        "G38.3 Z-5.000 F100",
        "G4 P3",
        "G91",
        "G0 Z5.000",
        "G90",
        "G4 P3",
        "(G38.2 Z-5: down 5 mm, no touch: ALARM Probe fail expected here, the program halts. Clear the alarm after.)",
        "G38.2 Z-5.000 F100",
        "(if you read this line run, G38.2 did NOT alarm: report it)",
        "G91",
        "G0 Z5.000",
        "G90",
        "M5",
        "M30",
    ]


def stage2c():
    return [
        "(44p Z1 check 02c: one deliberate touch on a flat, twice, slowly. Run only after 02a and 02b.)",
        "(Before: the 3D probe in, spindle OFF, jogged to about 3 mm above the middle of the block's top.)",
        "G21 G94",
        "(touch 1: searches up to 6 mm down at 60 mm per minute. Expect a stop on the top and a PRB line ending :1)",
        "G38.2 Z-6.000 F60",
        "G4 P2",
        "G91",
        "G0 Z3.000",
        "G90",
        "G4 P2",
        "(touch 2: the same, slower, for repeatability. The two PRB Z values should agree within 0.01 mm)",
        "G38.2 Z-6.000 F30",
        "G4 P2",
        "G91",
        "G0 Z3.000",
        "G90",
        "M5",
        "M30",
    ]


def stage3(after, kind, relative):
    """The exported macro, a stop before every G10, the cutting replaced by a slow move to 1 mm
    over the new corner. relative: the G38 words rewritten as distances (hand-corrected)."""
    head, block = macro_block(after)
    title = ("44p Z1 check 03b: the macro with its G38 words as DISTANCES, hand-corrected for the Carvera firmware"
             if relative else "44p Z1 check 03a: the macro exactly as the branch exports it")
    out = [f"({title})",
           "(Before: block turned over in the vise, at least 6 mm of it above the jaws. The 3D probe in, its length measured.)"]
    out += HDR[:1] + head[1:] if head and head[0].startswith("G21") else HDR + head
    pos = [0.0, 0.0, 5.0]
    seen_g10 = False
    for l in block:
        code = l.split("(")[0].strip()
        if code == "M0":
            out.append(kind)
            continue
        if code.startswith("G10"):
            if seen_g10:
                out += stop(kind, "STOP before the offset is written: note the last PRB line and the DRO, then resume")
            seen_g10 = True
            out.append(l)
            for c, v in re.findall(r"([XYZ])([-+]?\d*\.?\d+)", code):
                pos["XYZ".index(c)] = float(v)
            continue
        m = re.match(r"G(0|1|38\.2|38\.3)\s+(.*)", code)
        if m:
            t = dict(re.findall(r"([XYZF])([-+]?\d*\.?\d+)", m.group(2)))
            if m.group(1).startswith("38") and relative:
                words = []
                for c in "XYZ":
                    if c in t:
                        words.append(f"{c}{float(t[c]) - pos['XYZ'.index(c)]:.3f}")
                out.append(f"G{m.group(1)} {' '.join(words)} F{t['F']}  (marcam wrote {m.group(2)})")
                # (the probe stops at the face: where the macro then writes the offset)
            else:
                out.append(l)
            for c in "XYZ":
                if c in t:
                    pos["XYZ".index(c)] = float(t[c])
            continue
        if code.startswith("(") or not code:
            out.append(l)
            continue
        out.append(l)
    # (no "take the probe out" stop: nothing is cut here)
    while out and (out[-1] in STOPS.values() or "take the probe out" in out[-1] or "probing done" in out[-1]):
        out.pop()
    out += [
        "(probing done. Now a slow move to 1 mm over the new corner G55 X0 Y0: the ball should sit just over the corner)",
        "G0 Z5.000",
        "G0 X0.000 Y0.000",
        "G1 Z1.000 F100",
        *stop(kind, "STOP: look at the ball over the corner, photo, then resume"),
        "G0 Z10.000",
        "M5",
        "M30",
    ]
    return out


# ---------------------------------------------------------------- the simulator
def gap(c):
    """The ball's gap to the block (its centre c): negative inside."""
    lo, hi = BLOCK
    q = [min(max(c[k], lo[k]), hi[k]) for k in range(3)]
    d = math.dist(c, q)
    if d == 0:
        d = -min(min(c[k] - lo[k], hi[k] - c[k]) for k in range(3))
    return d - R


def touch_dist(p, d, length, step=0.005, probe=True):
    """Probe: how far the ball (tip p, centre p + R up) goes along unit d before it meets the
    block (0 when it touches already). Plain move: where it would dig in more than 0.01 mm."""
    n = int(length / step)
    for i in range(n + 1):
        s = min(i * step, length)
        c = [p[k] + d[k] * s for k in range(3)]
        c[2] += R
        g = gap(c)
        if probe and g <= 1e-9:
            return s
        if not probe and g < -0.01:
            return s
    return None


def simulate(lines, mode, jog=(0.0, 0.0, 5.0)):
    """Run a probe file. `jog`: where the tip truly is at the first G10 (block corner = 0, 0, 0).
    mode 'abs' or 'rel' (G38 words). Returns events and the G55 offset error."""
    pos = list(jog)  # true position, block frame
    off = [0.0, 0.0, 0.0]  # G55 offset: work = true - off
    rel = False
    ev = []
    lowest = math.inf
    for n, l in enumerate(lines, 1):
        code = l.split("(")[0].strip()
        if not code:
            continue
        if re.search(r"\bG91\b", code):
            rel = True
        if re.search(r"\bG90\b", code):
            rel = False
        if code.startswith("G10"):
            for c, v in re.findall(r"([XYZ])([-+]?\d*\.?\d+)", code):
                k = "XYZ".index(c)
                off[k] = pos[k] - float(v)
            continue
        m = re.search(r"G(0|1|38\.2|38\.3)\b(.*)", code)
        if not m:
            continue
        t = {c: float(v) for c, v in re.findall(r"([XYZ])([-+]?\d*\.?\d+)", m.group(2))}
        if not t:
            continue
        g = m.group(1)
        tgt = list(pos)
        for c, v in t.items():
            k = "XYZ".index(c)
            if g.startswith("38"):
                tgt[k] = pos[k] + v if mode == "rel" else v + off[k]
            else:
                tgt[k] = pos[k] + v if rel else v + off[k]
        dv = [tgt[k] - pos[k] for k in range(3)]
        L = math.sqrt(sum(x * x for x in dv))
        if L == 0:
            continue
        u = [x / L for x in dv]
        s = touch_dist(pos, u, L, probe=g.startswith('38'))
        if g.startswith("38"):
            if s is None:
                pos = tgt
                ev.append(f"line {n} G{g}: {L:.2f} mm, no touch" + (": ALARM Probe fail" if g == "38.2" else ""))
                if g == "38.2":
                    return ev, None, lowest
            else:
                pos = [pos[k] + u[k] * s for k in range(3)]
                if s == 0:
                    ev.append(f"line {n} G{g}: the probe touches before the move: firmware halts")
                    return ev, None, lowest
                ev.append(f"line {n} G{g}: touch after {s:.2f} mm")
        else:
            if s is not None and s < L:
                ev.append(f"line {n}: CRASH, a plain move meets the block after {s:.2f} mm")
                return ev, None, lowest
            pos = tgt
        lowest = min(lowest, pos[2])
    err = [round(-off[k], 3) for k in range(3)]  # G55 zero should be the corner (0 0 0)
    # (X, Y set to the face less the ball's radius: the corner exactly when the faces were touched)
    return ev, err, lowest


def main():
    after = (GEN / "after.nc").read_text()
    files = {
        "00_stop_test_air.nc": stage0(),
        "01_dry_run_air.nc": dry_run(after, "M0"),
        "01_dry_run_air_m600.nc": dry_run(after, "M600"),
        "02a_g383_free_air_x.nc": stage2a(),
        "02b_g38_free_air_z.nc": stage2b(),
        "02c_touch_flat.nc": stage2c(),
        "03a_macro_as_exported.nc": stage3(after, "M0", False),
        "03a_macro_as_exported_m600.nc": stage3(after, "M600", False),
        "03b_macro_relative_g38.nc": stage3(after, "M0", True),
        "03b_macro_relative_g38_m600.nc": stage3(after, "M600", True),
    }
    for f, lines in files.items():
        (KIT / f).write_text("\n".join(lines) + "\n")

    rep = ["# Independent check (tools/kit44p.py)", "",
           "A small simulator: the turned-over block X0..50 Y0..40 Z-15..0 in G55, the probe's ball "
           f"radius {R}, the tip jogged to the spot the macro asks for (and 1 mm off it). Each G38 runs "
           "both ways: 'abs' = the words as targets (what marcam writes for), 'rel' = as distances "
           "(the Carvera firmware: ZProbe::probe_XYZ calls Robot::delta_move).", ""]
    # the dry run: lowest Z over the block's top
    ev, err, lowest = simulate(files["01_dry_run_air.nc"], "rel", jog=(0.0, 0.0, 25.0))
    rep.append(f"01 dry run (jogged 25 mm over the corner): lowest tip Z {lowest:.3f} (15 over the top: "
               f"{'yes' if lowest >= 15 - 1e-6 else 'NO'}); {'; '.join(ev) or 'no probe moves'}")
    rep.append("")
    for f in ["03a_macro_as_exported.nc", "03b_macro_relative_g38.nc"]:
        for mode in ["abs", "rel"]:
            for jog in [(0.0, 0.0, 5.0), (0.0, 0.0, 6.0), (1.0, 1.0, 4.0)]:
                ev, err, lowest = simulate(files[f], mode, jog)
                res = f"G55 zero off the corner by {err}" if err else "stops (alarm)"
                rep.append(f"- {f}, G38 {mode}, jogged at {jog}: {res}")
                for e in ev:
                    rep.append(f"    - {e}")
    rep.append("")
    (KIT / "check_report.md").write_text("\n".join(rep) + "\n")
    print("\n".join(rep))


if __name__ == "__main__":
    sys.exit(main())
