"""Writes crates/marcam-core/profiles/makera/makera-starter.tools.json: every cutter Makera sells,
from the facts in Makera's Fusion 360 tool libraries (dimensions, speeds and feeds).

    python scripts/makera-tools.py <folder with Makera's "*.tools" files>

The files are not kept here (they carry no license): they are in
https://github.com/MakeraInc/CarveraProfiles, CAM_Post_Processors/Fusion360-profiles/Tool Files,
linked from https://www.makera.com/pages/software. What they lack or have wrong is below
(EXTRA, FIX), each with where it comes from. The ids of the 15 tools marcam had first stay.
"""

import json
import re
import sys
import zipfile
from pathlib import Path

OUT = Path(__file__).parent.parent / "crates/marcam-core/profiles/makera/makera-starter.tools.json"
SRC = Path(sys.argv[1])
REPO = "https://github.com/MakeraInc/CarveraProfiles/tree/main/CAM_Post_Processors/Fusion360-profiles/Tool%20Files"
SHOP = "https://www.makera.com/collections/cnc-bits"

# Makera's material -> marcam's (Makera Studio gives the plastics the same values)
MATERIALS = {
    "Aluminum": ["aluminium"],
    "Brass": ["brass"],
    "Copper": ["copper"],
    "Hardwood": ["hardwood"],
    "Softwood": ["softwood"],
    "Plastic": ["acrylic", "polycarbonate", "pom"],
    "PCB": ["pcb/fr4"],
    "Carbon Fiber": ["carbon fiber"],
}


def r(x, n=3):
    x = round(float(x), n)
    return int(x) if x == int(x) else x


def load(name):
    with zipfile.ZipFile(SRC / f"{name}.tools") as z:
        return json.loads(z.read("tools.json"))["data"]


def presets(t):
    out = []
    for p in t["start-values"]["presets"]:
        for m in MATERIALS[p["name"]]:
            # (some are kept as surface speeds: 11962 rpm, 997 mm/min for 12000 and 1000)
            q = {"material": m, "rpm": r(p["n"] / 100, 0) * 100, "feed": r(p.get("v_f", 0) / 10, 0) * 10, "plunge": r(p.get("v_f_plunge", 0) / 10, 0) * 10}
            for k, f in [("stepdown", "stepdown"), ("stepover", "stepover"), ("ramp_angle", "ramp-angle")]:
                # (Fusion keeps a stepdown it is told not to use)
                used = p.get(f"use-{f}", True)
                if used and p.get(f, 0) > 0:
                    q[k] = r(p[f])
            out.append(q)
    order = [m for ms in MATERIALS.values() for m in ms]
    for q in out:
        # (one says 1000 rpm, the same tool's other rows 10000: at 1000 the feed would be scaled up 10 times)
        if q["rpm"] < 5000:
            q["rpm"] *= 10
    return sorted(out, key=lambda q: order.index(q["material"]))


def tool(t, id, name, shape, **over):
    g = t["geometry"]
    out = {"id": id, "name": name, "vendor": "Makera", "shape": shape}
    out["flute_length"] = r(g["LCF"])
    out["overall_length"] = r(g["OAL"])
    out["shank_diameter"] = r(g["SFDM"])
    seg = ((t.get("shaft") or {}).get("segments") or [None])[0]
    if seg and seg["upper-diameter"] > seg["lower-diameter"]:
        out["shank_taper"] = r(seg["height"])
    neck, up_to = g.get("shoulder-diameter"), g.get("shoulder-length")
    if neck and neck < g["DC"] - 1e-9:
        out["neck_diameter"] = r(neck)
        out["neck_length"] = r(up_to)
    out["stickout"] = r(g["LB"])
    out["flutes"] = g["NOF"]
    out["presets"] = presets(t)
    if t.get("product-link"):
        out["product_url"] = t["product-link"].split("?")[0]
    out.update(over)
    return out


def size(t):
    """"... 3.175*12mm" -> ("3.175", "12")."""
    a, b = re.search(r"([\d.]+)\*([\d.]+)", t["description"]).groups()
    return a, b


tools = []

# ---- flat: single flute (spiral O), then corn (PCB, carbon fiber)
for t in load("Makera O Flute Bits"):
    d, l = size(t)
    metal = "Metal" in t["description"]
    over = {}
    if (metal, d, l) == (True, "6", "30"):
        # its flutes say 25; the shop and Makera Studio: 30
        over["flute_length"] = 30
    coat = " DLC" if "DLC" in t["description"] else " bright" if "Bright" in t["description"] else ""
    name = f"Spiral O Metal {d} x {l} mm{coat} (single flute)" if metal else f"Spiral O {d} x {l} mm{coat} (wood/plastic)"
    tools.append(tool(t, f"spiral-o-{'metal-' if metal else ''}{d}x{l}", name, {"kind": "flat", "diameter": float(d)}, **over))
for t in load("Makera Corn Bits"):
    d, l = size(t)
    tools.append(tool(t, f"corn-{d}x{l}", f"Corn {d} x {l} mm (PCB, carbon fiber)", {"kind": "flat", "diameter": float(d)}))

# ---- ball
for t in load("Makera Ball Endmills"):
    d, l = size(t)
    metal = "Metal" in t["description"]
    over = {}
    if (metal, d) == (True, "1.5"):
        # its flutes say 4; its name, the shop and Makera Studio: 4.5
        over["flute_length"] = 4.5
    if (metal, d, l) == (True, "2", "6"):
        over["shank_taper"] = 3.5
        over["note"] = "cone to the shank 3.5 mm long as measured (Makera's file: 3)"
    name = f"Ball nose {'metal ' if metal else ''}{d} x {l} mm (2 flute)"
    tools.append(tool(t, f"ball-{'metal-' if metal else ''}{d}x{l}", name, {"kind": "ball", "diameter": float(d)}, **over))

# ---- engraving and chamfering
for t in load("Makera Engraving Bits"):
    g = t["geometry"]
    metal, shank, angle, tip = "Metal" in t["description"], r(g["SFDM"]), r(2 * g["TA"]), r(g["tip-diameter"])
    tail = "" if shank == 3.175 else f"-{shank}mm"
    what = f"Engraving {'metal ' if metal else ''}{angle}° x {tip} mm" + ("" if shank == 3.175 else f", {shank} mm shank")
    shape = {"kind": "vbit", "angle": angle, "diameter": r(g["DC"]), "tip_diameter": tip}
    tools.append(tool(t, f"engraving-{'metal-' if metal else ''}{angle}-{tip}{tail}", what, shape))
for t in load("Makera Other Tools"):
    g = t["geometry"]
    if "Chamfering" in t["description"]:
        # (the cutting edges: half the diameter and the tip's own)
        for d, oal in [(3.175, 38), (4, 50), (6, 50)]:
            over = {"flute_length": {3.175: 1.6, 4: 2, 6: 3}[d]}
            if d != 3.175:
                # 4 and 6 mm: the shop and Makera Studio (sizes), the 3.175 mm one's feeds
                over.update(overall_length=oal, shank_diameter=d, stickout=31)
            else:
                over["stickout"] = 21.5
            over["product_url"] = "https://www.makera.com/products/chamfering-bit"
            shape = {"kind": "vbit", "angle": 90, "diameter": d, "tip_diameter": 0.1}
            tools.append(tool(t, f"chamfer-90-{d}", f"Chamfer 90° x {d} mm", shape, **over))
    else:
        # its spring-loaded body (6 mm) is over the tip; 3.175 mm in the collet
        shape = {"kind": "vbit", "angle": r(2 * g["TA"]), "diameter": r(g["DC"]), "tip_diameter": r(g["tip-diameter"])}
        tools.append(tool(t, "solder-mask-30-0.3", "UV solder mask removal 30° x 0.3 mm", shape, shank_diameter=6, note="6 mm body over the tip; a 3.175 mm shank in the collet"))

# ---- ball nose engraving (tapered): not in Makera's files; sizes and angles from the shop, the
# feeds from Makera Studio's library
for tip, angle in [(0.5, 10.3), (1, 9.5), (2, 7.7)]:
    rows = []
    for m, sd in [("hardwood", 1), ("softwood", 2), ("acrylic", 1), ("polycarbonate", 1), ("pom", 1)]:
        rows.append({"material": m, "rpm": 12000, "feed": 800, "plunge": 200, "stepdown": sd, "stepover": r(tip / 10)})
    tools.append(
        {
            "id": f"ball-engraving-{tip}x30.5",
            "name": f"Ball nose engraving {tip} x 30.5 mm, 6 mm shank (2 flute)",
            "vendor": "Makera",
            "shape": {"kind": "tapered_ball", "tip_diameter": tip, "taper_angle": r(angle / 2), "diameter": 6},
            "flute_length": 30.5,
            "overall_length": 60,
            "shank_diameter": 6,
            "stickout": 41,
            "flutes": 2,
            "presets": rows,
            "product_url": "https://www.makera.com/products/two-flute-ball-nose-engraving-bit",
            "note": "not for metal",
        }
    )

# ---- (Mar) HOZLY tapered ball nose, carbide, 2 flutes, 1/8" shank, 38 mm long, 15 mm of flute: tip
# radius and half-angle as HOZLY gives them; cutting data that of Makera's carbide ball nose with the
# same tip (the 0.5 mm tip: the 1 mm one's, its depths halved), the stepover a seventh of the tip as theirs
def hozly_presets(tip):
    base = next(t for t in tools if t["id"] == f"ball-metal-{r(max(tip, 1))}x{r(3 * max(tip, 1))}")
    k = 0.5 if tip < 1 else 1
    return [{**p, "stepdown": r(p["stepdown"] * k), "stepover": r(tip / 7)} for p in base["presets"]]


for rt, half in [(0.25, 5.173), (0.5, 4.28), (0.75, 3.348), (1.0, 2.386)]:
    tools.append(
        {
            "id": f"hozly-tapered-ball-r{rt}",
            "name": f"HOZLY tapered ball R{rt} x {half}° (2 flute)",
            "vendor": "HOZLY",
            "shape": {"kind": "tapered_ball", "tip_diameter": r(2 * rt), "taper_angle": half, "diameter": 3.175},
            "flute_length": 15,
            "overall_length": 38,
            "shank_diameter": 3.175,
            "flutes": 2,
            "presets": hozly_presets(r(2 * rt)),
            "note": "carbide, 1/8 in shank; cutting data: Makera's carbide ball nose with the same tip",
        }
    )

# ---- drills and thread mills
for t in sorted(load("Makera Drill Bits"), key=lambda t: t["geometry"]["DC"]):
    g = t["geometry"]
    d = r(g["DC"])
    shape = {"kind": "drill", "diameter": d, "point_angle": r(g["SIG"])}
    tools.append(tool(t, f"drill-{d}", f"Drill {d} x {r(g['LCF'])} mm", shape))
for t in load("Makera Thread Mills"):
    g = t["geometry"]
    m = re.search(r"M([\d.]+)", t["description"]).group(1)
    pitch = [r(g["TPN"]), r(g["TPX"])]
    if m == "8":
        # its file: 1 only; Makera Studio: 1.25 (M8's own)
        pitch = [1, 1.25]
    shape = {"kind": "thread_mill", "diameter": r(g["DC"]), "angle": r(g["thread-profile-angle"]), "pitch": pitch}
    tools.append(tool(t, f"thread-m{m}", f"Thread mill M{m} ({r(g['DC'])} x {r(g['shoulder-length'])} mm)", shape))

# the T numbers the first tools have always had
# (and the knob's T2, Mar's own)
tools.append(
    {
        "id": "vbit-90-3.175",
        "name": "90 deg V-bit, 3.175 mm",
        "vendor": "generic",
        "shape": {"kind": "vbit", "angle": 90, "diameter": 3.175},
        "flute_length": 1.6,
        "shank_diameter": 3.175,
        "flutes": 1,
        "presets": [{"material": "aluminium", "rpm": 12000, "feed": 200, "plunge": 60}],
        "note": "the knob's T2 (cutting diameter 3.175 mm, from Mar)",
    }
)
for id, n, note in [("spiral-o-metal-3.175x12", 1, "the knob's T1"), ("vbit-90-3.175", 2, None), ("ball-metal-3.175x10", 3, None)]:
    t = next(t for t in tools if t["id"] == id)
    t["number"] = n
    if note:
        t["note"] = note

lib = {
    "format": "marcam-tools",
    "version": 1,
    "id": "makera-starter",
    "name": "Makera tools",
    "vendor": "Makera",
    "sources": [
        {"url": REPO, "note": "dimensions (flutes, neck, cone, shank, stickout in a Carvera tool holder) and starting speeds/feeds from Makera's Fusion 360 libraries, checked 2026-11-29 (no license file: facts, not copied files)"},
        {"url": SHOP, "note": "the list of cutters sold, the sizes of the 4 and 6 mm chamfers and the ball engraving bits"},
        {"url": "https://www.makera.com/pages/software", "note": "Makera software/profile downloads page (Makera Studio: the ball engraving bits' feeds, M8's pitch)"},
    ],
}
rows = []
for t in tools:
    head = {k: v for k, v in t.items() if k != "presets"}
    body = ",\n".join("      " + json.dumps(p, ensure_ascii=False) for p in t["presets"])
    rows.append("    " + json.dumps(head, ensure_ascii=False)[:-1] + ', "presets": [\n' + body + "\n    ]}")
text = json.dumps(lib, indent=2, ensure_ascii=False)[:-2] + ',\n  "tools": [\n' + ",\n".join(rows) + "\n  ]\n}\n"
json.loads(text)
OUT.write_text(text, encoding="utf-8", newline="\n")
print(f"{len(tools)} tools, {sum(len(t['presets']) for t in tools)} rows of cutting data, {len(text) // 1024} KB")
