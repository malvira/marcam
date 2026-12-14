//! A drilling canned cycle in an operation that begins with its own tool change (the first
//! operation, or a new tool): written once, after the change, in place of the moves. (It was
//! looked for on the plan's last move, the tool change's, and lost: the holes written as moves.
//! Found then at the operation's mark, it was written before the change.)

mod op_parts;

use serde_json::json;

#[test]
fn a_canned_cycle_after_its_own_tool_change() {
    let p = json!({
        "schema_version": "0.2",
        "name": "kiri_set",
        "models": [{"id": "part", "kind": "mesh", "file": "kiri_set.stl", "name": "kiri_set.stl",
                     "axis": "x", "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "drill-3"}],
        "setups": [{
            "id": "setup1", "kind": "vise", "name": "vise", "machine": "linuxcnc-4axis",
            "holding": {"kind": "vise", "tailstock": false}, "part": ["part"],
            "post": {"zero": {"at": ["min", "min", "max"], "on": "stock"}},
            "spindle_rpm": 12000, "clearance": 3.0,
            "stock": {"shape": "box", "min": [0.0, 0.0, -22.0], "max": [72.0, 60.0, 0.0]},
            "operations": [{"id": "op1", "type": "drill", "tool": 1, "canned": true,
                "points": [[27.0, 21.0], [45.0, 21.0]], "top": 0.0, "depth": 18.0, "peck": 0.0,
                "retract": 1.0, "feed": 120.0}],
            "outputs": [{"name": "test", "title": "test", "operations": ["op1"]}],
        }],
        "test_setup": "setup1",
    });
    let r = op_parts::run(&p);
    // (a short program: the cycle is two lines)
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    assert!(r.gouge <= 0.02, "{}", r.gouge);
    let g = &r.nc[0];
    let lines: Vec<&str> = g.lines().collect();
    let cycles: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].contains("G81"))
        .collect();
    assert_eq!(cycles.len(), 2, "{g}");
    let change = lines
        .iter()
        .position(|l| l.contains("M6"))
        .expect("a tool change");
    assert!(cycles[0] > change, "{g}");
    // the moves not written as well: no feed down to the bottom
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("G1") && l.contains("Z-18")),
        "{g}"
    );
}
