//! (survey item 39: micro-tool feed guard) on the op test part `op_block`: its engraving
//! ("MARCAM", the 0.2 mm single-flute engraving bit at 12000 rpm) fed at a cautious F15 (its
//! plunges as the part has them, F60: lower, the facing's would be over the program's limit),
//! after the facing. The tool with no edge radius (as before): fed as set. With `edge_radius = 0.004`:
//! every sideways cut at 21.6 mm/min at least (1.5 x 0.3 x 0.004 mm a tooth, one flute, 12000
//! rpm), plunges as set, the program says so; the same moves, quicker, clean.

use crate::op_parts;

use marcam::Move;
use serde_json::json;

/// The slowest sideways and Z-only cut, the cutting moves, the guard's comments.
fn feeds(tps: &[marcam::Toolpath]) -> (f64, f64, usize, usize) {
    let (mut side, mut down, mut cuts, mut notes) = (f64::INFINITY, f64::INFINITY, 0, 0);
    let (mut px, mut py) = (f64::NAN, f64::NAN);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match m {
            Move::Rapid3 { x, y, .. } => {
                px = x.unwrap_or(px);
                py = y.unwrap_or(py);
            }
            Move::Line3 { x, y, feed, .. } => {
                cuts += 1;
                if (x - px).abs() > 1e-9 || (y - py).abs() > 1e-9 {
                    side = side.min(*feed);
                } else {
                    down = down.min(*feed);
                }
                (px, py) = (*x, *y);
            }
            Move::Comment { text } if text.starts_with("feed guard") => notes += 1,
            _ => {}
        }
    }
    (side, down, cuts, notes)
}

#[test]
fn op_block_engraving_fed_for_a_clean_chip() {
    let p = op_parts::project("op_block");
    let mut e = op_parts::op(&p, "setup1", "op15");
    e["id"] = json!("survey39");
    e["feed"] = json!(15.0);
    let mut q = p.clone();
    let t8 = q["tools"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["number"] == 8)
        .unwrap();
    t8["edge_radius"] = json!(0.004);
    let face = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[]));
    let mut got = Vec::new();
    for (what, proj) in [("no edge radius", &p), ("edge radius 0.004", &q)] {
        let r = op_parts::run(&op_parts::only(proj, "setup1", &["op1"], &[e.clone()]));
        op_parts::assert_clean(&r, what, 0.01);
        let (side, down, cuts, notes) = feeds(&r.tps);
        let secs = r.secs - face.secs;
        eprintln!(
            "{what}: engraving {secs:.0} s; slowest sideways F{side:.1}, Z-only F{down:.1}; {cuts} cuts, {notes} guard notes"
        );
        got.push((secs, side, down, cuts, notes));
    }
    let (b, a) = (got[0], got[1]);
    assert_eq!((b.1, b.4), (15.0, 0), "as set: {got:?}");
    assert!((a.1 - 21.6).abs() < 0.01 && a.4 == 1, "{got:?}");
    // (plunges as set; the same moves)
    assert_eq!((a.2, a.3), (b.2, b.3), "{got:?}");
    assert!(a.0 < 0.9 * b.0, "{got:?}");
    // (12-12: 501 s as set, 371 s guarded; a change of more than a fifth is looked at)
    assert!((300.0..445.0).contains(&a.0), "{got:?}");
}
