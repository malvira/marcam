//! (survey item 17: the seam of a full turn's roughing levels) on the op test part `op_impeller`:
//! its rotary pocket between the blades after the rotary roughing, the seam at the A range's start
//! (as before) and on the part. Open (12-12): on the part, the clearing's links ride over a
//! blade's top at r 7.19 with points 6 to 15 degrees apart and cut into it, 0.064 mm by
//! `simulate_job` (0.1 mm / 240) and 0.100 mm by the gouge check, at X-9.5, A 257; at the start,
//! nothing (0.0045 mm by the gouge check, 0 by the simulation). The test fails on it, so it is
//! ignored until the item is fixed; run it with `--ignored`.

mod op_parts;

use serde_json::json;

#[test]
#[ignore = "survey item 17: seam = part cuts into op_impeller's blade (open)"]
fn op_impeller_pocket_seam_on_the_part() {
    let p = op_parts::project("op_impeller");
    let go = |seam: &str| {
        let mut o = op_parts::op(&p, "setup1", "op2");
        o["id"] = json!(format!("survey17_{seam}"));
        o["seam"] = json!(seam);
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[o]));
        eprintln!(
            "seam {seam}: {} lines, {:.0} s, deepest {:.4}",
            r.lines, r.secs, r.gouge
        );
        r
    };
    let start = go("start");
    op_parts::assert_clean(&start, "seam at the start", 0.01);
    let part = go("part");
    op_parts::assert_clean(&part, "seam on the part", 0.01);
    // (8694 s at the start, 8997 s on the part on 12-12)
    assert!(
        part.secs < start.secs * 1.1,
        "{:.0} against {:.0} s",
        part.secs,
        start.secs
    );
}
