//! (survey item 17: the seam of a full turn's roughing levels) on the op test part `op_impeller`:
//! its rotary pocket between the blades after the rotary roughing, the seam at the A range's start
//! (as before) and on the part. Fixed 12-12: on the part, the passes along the walls beside the
//! seam went straight from one X's cell to the next's where the wall's nearest cell jumped round
//! (34 degrees at X-9.5, A 257), over a blade's edge: 0.100 mm into it by the gouge check. They go
//! cell by cell now (a staircase through cells cleared), and the gouge check finds 0.0055 mm on
//! the part (0.0045 at the start); 9010 s against 8694 s (+3.6%), its passes 53 plunges into
//! cleared cells against 1.

mod op_parts;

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
    // (8694 s at the start, 9010 s on the part on 12-12)
    assert!(
        part.secs < start.secs * 1.1,
        "{:.0} against {:.0} s",
        part.secs,
        start.secs
    );
}
