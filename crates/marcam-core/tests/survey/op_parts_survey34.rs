//! (survey item 34: hole order and chip breaking) on the op test part `op_block`: its drilling
//! (drill-3, 3 mm pecks) at four of the part's hole centres, the two through holes and pilots at
//! the 8 mm and the 5 mm holes, listed back and forth across the part, 8 deep, after the facing.
//! As given and out of the hole after every peck (the defaults) against `order = "shortest"`
//! and `chip_break = 0.3`: both clean, shorter travel between the holes, out of each hole once,
//! less time.

use crate::op_parts;

use marcam::Move;
use serde_json::json;

/// The drilling's XY travel (mm) and how often the tool is at the retract height over the top
/// (-0.5 + 1): over each hole on the way in, and out of it after a peck.
fn drilling(tps: &[marcam::Toolpath]) -> (f64, usize) {
    let (mut on, mut at, mut len, mut outs) = (false, None::<[f64; 2]>, 0.0, 0);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match m {
            Move::Operation { kind, .. } => on = kind == "drill",
            Move::Rapid3 { x, y, z } if on => {
                if let (Some(x), Some(y)) = (x, y) {
                    if let Some(a) = at {
                        len += (x - a[0]).hypot(y - a[1]);
                    }
                    at = Some([*x, *y]);
                }
                if z.is_some_and(|z| (z - 0.5).abs() < 1e-6) {
                    outs += 1;
                }
            }
            _ => {}
        }
    }
    (len, outs)
}

#[test]
fn op_block_holes_in_the_shortest_order_breaking_chips() {
    let p = op_parts::project("op_block");
    let drill = |order: &str, chip_break: f64| {
        let mut d = op_parts::op(&p, "setup1", "op8");
        d["id"] = json!("survey34");
        d["points"] = json!([[31.0, 9.5], [12.0, 14.0], [31.0, 18.5], [24.0, 14.0]]);
        d["depth"] = json!(8.0);
        d["order"] = json!(order);
        d["chip_break"] = json!(chip_break);
        d
    };
    let face = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[]));
    let mut got = Vec::new();
    for (order, cb) in [("as_given", 0.0), ("shortest", 0.3)] {
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[drill(order, cb)]));
        op_parts::assert_clean(&r, order, 0.01);
        let (len, outs) = drilling(&r.tps);
        // (the drilling's own: the facing's taken off)
        let (secs, lines) = (r.secs - face.secs, r.lines - face.lines);
        eprintln!(
            "{order}, chip break {cb}: drilling {lines} lines, {secs:.1} s, {len:.1} mm between holes, at the retract height {outs} times"
        );
        got.push((secs, lines, len, outs));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.2 < 0.8 * b.2, "travel {got:?}");
    // as given: in, and out after each of the 3 pecks; chip breaking: in, and out at the bottom
    assert_eq!((b.3, a.3), (16, 8), "{got:?}");
    assert!(a.0 < b.0 && a.1 < b.1, "{got:?}");
    // (measured 12-12: a change of more than a fifth is looked at)
    assert!((23.0..35.0).contains(&a.2), "{got:?}");
    assert!((85.0..125.0).contains(&a.0), "{got:?}");
}
