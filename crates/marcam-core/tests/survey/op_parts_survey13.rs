//! (survey item 13: the controller's planner queue in the time estimate, `lookahead`) on the op
//! test part `op_block`: its waterline finish (op11, the ball) posted for the Z1 and estimated with
//! the whole program seen at once (as before) and with a 32-block queue. As made (300 mm/min) the
//! queue holds nothing back; the same op at 4,000 mm/min with 0.05 mm samples and no smoothing
//! (short moves), the queue holds them back. Both programs plan clean; the G-code is the same either way (only the
//! estimate reads the queue).

use crate::op_parts;

use marcam::estimate::{estimate_gcode, Dynamics};
use serde_json::json;

fn dy(lookahead: usize) -> Dynamics {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut d = Dynamics::from_profile(&m);
    d.lookahead = lookahead;
    d
}

#[test]
fn op_block_raster_with_a_planner_queue() {
    let p = op_parts::project("op_block");
    let mut out = Vec::new();
    for (id, feed, sample) in [("op11", None, None), ("op11", Some(4000.0), Some(0.05))] {
        let mut r3 = op_parts::op(&p, "setup1", id);
        r3["id"] = json!("survey13");
        if let Some(f) = feed {
            r3["feed"] = json!(f);
        }
        if let Some(s) = sample {
            r3["sample"] = json!(s);
            r3["smoothing"] = json!(0.0);
        }
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[r3]));
        op_parts::assert_clean(&r, &format!("feed {feed:?}"), 0.01);
        let (a, b): (f64, f64) =
            r.nc.iter()
                .map(|g| {
                    (
                        estimate_gcode(g, &dy(0)).total_s,
                        estimate_gcode(g, &dy(32)).total_s,
                    )
                })
                .fold((0.0, 0.0), |s, t| (s.0 + t.0, s.1 + t.1));
        eprintln!(
            "{id} feed {feed:?}, sample {sample:?}: {} lines; whole program {a:.1} s, 32-block queue {b:.1} s ({:+.1}%)",
            r.lines,
            100.0 * (b - a) / a
        );
        out.push((a, b));
    }
    // (12-12: as made 266.0 s either way; at 4,000 mm/min 140.5 s seen whole, 145.3 s with the
    // queue, +3.4%)
    let ((a0, b0), (a1, b1)) = (out[0], out[1]);
    assert!((b0 - a0).abs() < 1e-3 * a0, "{a0} {b0}");
    let more = (b1 - a1) / a1;
    assert!((0.027..0.041).contains(&more), "{:+.2}%", 100.0 * more);
    assert!((116.0..174.0).contains(&b1), "{b1} s");
}
