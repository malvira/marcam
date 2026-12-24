//! (survey item 17: the seam of a full turn's roughing levels) on the op test part `op_impeller`:
//! its rotary pocket between the blades after the rotary roughing, the seam at the A range's start
//! (as before) and on the part. Since main's laps round the walls (v5.0.6), which clear the walls
//! beside the seam too, the item's own passes along them are gone: 9400 s on the part against
//! 9307 s at the start, the same left, the gouge check 0.0001 mm each (12-12).

use crate::op_parts;

use serde_json::json;

#[test]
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
    // (9307 s at the start, 9400 s on the part on 12-12)
    assert!(
        part.secs < start.secs * 1.1,
        "{:.0} against {:.0} s",
        part.secs,
        start.secs
    );
}
