//! (survey item 3: a smooth lean along whole passes, `lean: smooth`) on the op test part
//! `op_impeller`: its flowline (op3) on both sides of the blades (`sides: both`, the tool off the
//! axis facing the blades' 45 degree twist) over the blades' middle, X -8..-4, per point (the
//! default) and smooth. Both plan clean; the smooth lean swings A to and fro less, rocks the tool
//! about its ball far less and takes fewer lines.
//! (The wall finishing, op4, gains nothing here: its lean barely moves on these straight blades.)

use crate::op_parts;

use marcam::Move;
use serde_json::json;

/// A reversals (feed moves turning A back the other way, over 0.5 degrees) and the lean's whole
/// change (degrees, the tool's axis off the radius through the ball's centre), every program.
fn swings(r: &op_parts::Run) -> (usize, f64) {
    let (mut rev, mut travel) = (0, 0.0);
    for tp in &r.tps {
        let (mut a, mut last_d, mut lean) = (None::<f64>, 0.0f64, None::<f64>);
        for m in &tp.moves {
            let here = match m {
                Move::Pose {
                    tip,
                    axis,
                    feed: Some(_),
                } => {
                    let c = [0, 1, 2].map(|k| tip[k] + axis[k]);
                    Some((axis[2].atan2(axis[1]) - c[2].atan2(c[1])).to_degrees())
                }
                Move::Cut { .. } => Some(0.0),
                _ => None,
            };
            if let (Some(l0), Some(l1)) = (lean, here) {
                travel += ((l1 - l0 + 540.0).rem_euclid(360.0) - 180.0).abs();
            }
            lean = here;
            let (na, feed) = match m {
                Move::Pose { axis, feed, .. } => (
                    marcam::kinematics::solve_a(*axis, a.unwrap_or(0.0)).unwrap(),
                    feed.is_some(),
                ),
                Move::Cut { a: ca, .. } => (*ca, true),
                Move::Rapid { a: Some(ra), .. } => (*ra, false),
                _ => continue,
            };
            if let (Some(pa), true) = (a, feed) {
                let d = na - pa;
                if d.abs() > 0.5 {
                    if last_d * d < 0.0 {
                        rev += 1;
                    }
                    last_d = d;
                }
            } else {
                last_d = 0.0;
            }
            a = Some(na);
        }
    }
    (rev, travel)
}

#[test]
fn op_impeller_flowline_sides_smooth_lean() {
    let p = op_parts::project("op_impeller");
    let flow = |lean: &str| {
        let mut w = op_parts::op(&p, "setup1", "op3");
        w["id"] = json!(format!("survey3_{lean}"));
        w["x_range"] = json!([-8.0, -4.0]);
        w["sides"] = json!("both");
        w["lean"] = json!(lean);
        op_parts::run(&op_parts::only(&p, "setup1", &[], &[w]))
    };
    let before = flow("per_point");
    let after = flow("smooth");
    let (rb, lb) = swings(&before);
    let (ra, la) = swings(&after);
    eprintln!(
        "per point: {} lines, {:.0} s, {rb} A reversals, lean travel {lb:.0} deg, gouge {:.4}\n\
         smooth:    {} lines, {:.0} s, {ra} A reversals, lean travel {la:.0} deg, gouge {:.4}",
        before.lines, before.secs, before.gouge, after.lines, after.secs, after.gouge
    );
    op_parts::assert_clean(&before, "per point", 0.01);
    op_parts::assert_clean(&after, "smooth", 0.01);
    // (12-12: 257 reversals to 232, lean travel 2,641 to 1,060 degrees, 11,402 lines to 9,848)
    assert!(ra < rb, "{ra} A reversals smooth, {rb} per point");
    assert!(
        la < 0.6 * lb,
        "lean travel {la:.0} smooth, {lb:.0} per point"
    );
    assert!(
        after.lines < before.lines,
        "{} against {}",
        after.lines,
        before.lines
    );
    assert!((850.0..1270.0).contains(&la), "lean travel {la:.0}");
    assert!((185..280).contains(&ra), "{ra} A reversals");
    assert!(
        (7900..11800).contains(&after.lines),
        "{} lines",
        after.lines
    );
}
