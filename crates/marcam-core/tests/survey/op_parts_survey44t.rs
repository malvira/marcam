//! (survey item 44: thin walls a level at a time) on the op test part `op_block`: a contour of two
//! regions, the part's outline outside (as its cut-out, without tabs) and inside the 8 mm hole at
//! (12, 14), 3 mm from the outline's side: by region (the default) the outline goes to its full
//! depth first, the wall between them standing cut on one side only; `order = "level"` cuts both
//! at each level. Both clean, the same cut length, the time within a few percent.

use crate::op_parts;

use marcam::Move;
use serde_json::{json, Value};

/// The tallest the wall stands cut on one side and not the other (mm).
fn one_sided(tps: &[marcam::Toolpath]) -> f64 {
    let (mut out, mut inn, mut worst) = (0.0f64, 0.0f64, 0.0f64);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        if let Move::Line3 { x, y, z, .. } = *m {
            if (x - 12.0).hypot(y - 14.0) < 4.0 {
                inn = inn.min(z);
            } else {
                out = out.min(z);
            }
            worst = worst.max((out - inn).abs());
        }
    }
    worst
}

fn cut(tps: &[marcam::Toolpath]) -> f64 {
    let mut len = 0.0;
    for t in tps {
        for w in t.moves.windows(2) {
            if let (
                Move::Line3 {
                    x: a, y: b, z: c, ..
                },
                Move::Line3 { x, y, z, .. },
            ) = (&w[0], &w[1])
            {
                len += ((x - a).powi(2) + (y - b).powi(2) + (z - c).powi(2)).sqrt();
            }
        }
    }
    len
}

#[test]
fn op_block_contour_by_level() {
    let p = op_parts::project("op_block");
    let outline = op_parts::op(&p, "setup1", "op17");
    let hole: Vec<[f64; 2]> = (0..64)
        .map(|k| {
            let t = std::f64::consts::TAU * k as f64 / 64.0;
            [12.0 + 4.0 * t.cos(), 14.0 + 4.0 * t.sin()]
        })
        .collect();
    let contour = |order: &str| -> Value {
        let mut o = outline.clone();
        o["id"] = json!(format!("survey44t_{order}"));
        o["tabs"] = json!(0);
        o.as_object_mut().unwrap().remove("picks");
        o["order"] = json!(order);
        o["regions"] = json!([
            { "path": outline["path"], "side": "outside", "depth": 10.7 },
            { "path": hole, "side": "inside", "depth": 10.7 },
        ]);
        o
    };
    let mut got = Vec::new();
    for order in ["region", "level"] {
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[contour(order)]));
        op_parts::assert_clean(&r, order, 0.01);
        let (w, len) = (one_sided(&r.tps), cut(&r.tps));
        eprintln!(
            "{order}: {} lines, {:.0} s, cut {len:.0} mm, the wall cut on one side only {w:.2} mm",
            r.lines, r.secs
        );
        got.push((r.secs, len, w));
    }
    let (b, a) = (got[0], got[1]);
    assert!(b.2 > 10.0, "by region: {got:?}");
    assert!(a.2 <= 0.4 + 1e-6, "by level: {got:?}");
    assert!((a.1 - b.1).abs() < 1.0, "{got:?}");
    assert!(a.0 < 1.05 * b.0, "{got:?}");
}
