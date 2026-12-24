//! (survey item 44: engraving projected onto curved faces) on the op test part `op_block`: its
//! engraving (the 0.2 mm 30 degree V-bit, 0.3 deep) with the text "OK" 3 mm high moved into the
//! spherical dish (12 across, 2.5 deep at (28, 33)), after the facing and the dish's pocket: at
//! the flat top (as before) the letters are cut in the air over the dish; with `project = true`
//! every cutting point is its level (0.15, then 0.3: its step-down) below the dish. Both clean.

use crate::op_parts;

use marcam::Move;
use serde_json::json;

/// The dish's surface at (x, y) (inside it): a sphere through its rim at the top, Z -0.5 as the
/// project places the part, 2.5 deep.
fn dish(x: f64, y: f64) -> f64 {
    let r = (6.0f64 * 6.0 + 2.5 * 2.5) / (2.0 * 2.5);
    let c = -3.0 + r;
    c - (r * r - (x - 28.0).powi(2) - (y - 33.0).powi(2)).sqrt()
}

#[test]
fn op_block_engraving_projected_into_the_dish() {
    let p = op_parts::project("op_block");
    let mut got = Vec::new();
    for project in [false, true] {
        let mut e = op_parts::op(&p, "setup1", "op15");
        e["id"] = json!("survey44e");
        e["text"] = json!("OK");
        e["text_at"] = json!([25.5, 31.5]);
        e["project"] = json!(project);
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op4"], &[e]));
        op_parts::assert_clean(&r, &format!("project {project}"), 0.01);
        // the depth below the dish at each point the bit cuts a letter (after the engraving's
        // marker, at its cutting feed)
        let mut on = false;
        let mut depths = Vec::new();
        for m in r.tps.iter().flat_map(|t| t.moves.iter()) {
            match m {
                Move::Operation { kind, .. } => on = kind == "engrave",
                Move::Line3 { x, y, z, feed, .. } if on && *feed >= 299.0 => {
                    assert!(
                        (x - 28.0).hypot(y - 33.0) < 5.0,
                        "({x}, {y}) out of the dish"
                    );
                    depths.push(dish(*x, *y) - z);
                }
                _ => {}
            }
        }
        let n = depths.len() as f64;
        // (its step-down 0.15: a level at 0.15, then 0.3)
        let at = depths
            .iter()
            .filter(|d| (**d - 0.15).abs() < 0.03 || (**d - 0.3).abs() < 0.03)
            .count() as f64
            / n;
        let air = depths.iter().filter(|d| **d < 0.0).count() as f64 / n;
        eprintln!(
            "project {project}: {} points, {:.0} % at 0.15 or 0.3 +- 0.03, {:.0} % in the air; {} lines",
            depths.len(),
            100.0 * at,
            100.0 * air,
            r.lines
        );
        got.push((at, air, depths.len()));
    }
    let (b, a) = (got[0], got[1]);
    assert!(b.0 < 0.1 && b.1 > 0.9, "before: {got:?}");
    assert!(a.0 > 0.99 && a.1 == 0.0, "after: {got:?}");
    // (12-12: 78 cutting points projected; a change of more than a fifth is looked at)
    assert!((62..94).contains(&a.2), "{got:?}");
}
