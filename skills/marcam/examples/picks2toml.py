"""Print marcam pickables (marcam pickables <project> --setup <id> --json) as TOML fields to
paste into operations: a hole's point and depth, a pocket's paths, the part's outline.
    marcam pickables work/part.marcam.toml --setup s1 --json > picks.json
    python picks2toml.py picks.json
"""
import json
import sys

pts = lambda p: "[" + ", ".join(f"[{x:.4f}, {y:.4f}]" for x, y in p) + "]"
d = json.load(open(sys.argv[1], encoding="utf-8"))["pickables"]
holes = [p["data"] for p in d if p["kind"] == "hole"]
if holes:
    print("# drill / bore: the holes (top", holes[0]["top"], ")")
    print("points =", "[" + ", ".join(f"[{h['center'][0]}, {h['center'][1]}]" for h in holes) + "]")
    print(f"depth = {max(h['top'] - h['bottom'] for h in holes) + (0.5 if holes[0]['through'] else 0):.3f}")
for p in d:
    k, v = p["kind"], p["data"]
    if k == "pocket" and v.get("depth", 0) > 0.01:
        print(f"\n# pocket: {p['label']} ({p['id']})")
        print(f"top = {v['top']}\ndepth = {v['depth']:.3f}")
        if v.get("floor_kind") == "curved":
            print("follow_floor = true")
        print("paths = [" + ", ".join(pts(l) for l in [v["outline"]] + v.get("islands", [])) + "]")
    elif k == "outline":
        print(f"\n# contour (cut out): {p['label']}")
        print(f"top = {v['top']}\ndepth = {v['top'] - v['bottom'] + 0.3:.3f}\nside = \"outside\"")
        print("path =", pts(v["path"]))
