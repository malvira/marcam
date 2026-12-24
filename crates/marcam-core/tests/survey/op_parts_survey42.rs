//! (survey item 42: 3D chamfer on a vise) on the op test part `op_block`: its chamfer (0.5 mm,
//! the 90 degree V-bit) after the facing and the corner shoulder (6 deep, open to the part's
//! sides), as set (the top face's outline and the 8 mm hole, at the top's height) and with
//! `edges = "part"` over the shoulder's corner (X 35 to 56, Y 3 to 24). The shoulder's own outer
//! edges (X 55 and Y 5, 6 mm below the top): as set, not chamfered at all (the outline at the top
//! goes round the shoulder); on the part's edges the tip runs 0.5 below them all along. Both
//! clean.

use crate::op_parts;

use marcam::Move;
use serde_json::json;

/// The chamfer's cuts along its edges (from one cutting move to the next, not the plunges), each
/// sampled every 0.25 mm.
fn chamfer_points(tps: &[marcam::Toolpath]) -> Vec<[f64; 3]> {
    let (mut on, mut at, mut out) = (false, None::<[f64; 3]>, Vec::new());
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match *m {
            Move::Operation { ref kind, .. } => on = kind == "chamfer",
            Move::Line3 { x, y, z, .. } => {
                let to = [x, y, z];
                let along = at.map_or(0.0, |a| (to[0] - a[0]).hypot(to[1] - a[1]));
                if let (true, Some(from), true) = (on, at, along > 1e-6) {
                    let n = (along / 0.25).ceil().max(1.0);
                    for k in 0..=n as usize {
                        let f = k as f64 / n;
                        out.push([0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * f));
                    }
                }
                at = Some(to);
            }
            // (a plunge from a rapid is not the chamfer)
            Move::Rapid3 { .. } => at = None,
            _ => {}
        }
    }
    out
}

#[test]
fn op_block_chamfers_the_shoulders_edges_at_their_height() {
    let p = op_parts::project("op_block");
    let mut got = Vec::new();
    for mode in ["outline", "part"] {
        let mut c = op_parts::op(&p, "setup1", "op14");
        c["id"] = json!("survey42");
        c["edges"] = json!(mode);
        if mode == "part" {
            c["x_range"] = json!([35.0, 56.0]);
            c["y_range"] = json!([3.0, 24.0]);
        }
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op2"], &[c]));
        op_parts::assert_clean(&r, mode, 0.01);
        let pts = chamfer_points(&r.tps);
        // the tip over the outline's edge where the shoulder is (X 55 or Y 5, the shoulder's
        // floor at Z -6.5; away from its ends)
        let over: Vec<f64> = pts
            .iter()
            .filter(|p| {
                ((p[0] - 55.0).abs() < 0.3 && p[1] > 7.0 && p[1] < 20.0)
                    || ((p[1] - 5.0).abs() < 0.3 && p[0] > 39.0 && p[0] < 53.0)
            })
            .map(|p| p[2] + 6.5)
            .collect();
        let top = pts.iter().filter(|p| p[2] > -3.0).count();
        let lo = over.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = over.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        eprintln!(
            "{mode}: {:.0} s; over the shoulder's edge the tip {lo:.3}..{hi:.3} mm ({} points); {top} points at the top",
            r.secs,
            over.len()
        );
        got.push((lo, hi, over.len(), top));
    }
    let (b, a) = (got[0], got[1]);
    // as set: nothing along the shoulder's edges
    assert_eq!(b.2, 0, "{got:?}");
    // on the part's edges: 0.5 below them, all along (12-12: 126 points; a fifth either way)
    assert!(
        (a.0 + 0.5).abs() < 0.01 && (a.1 + 0.5).abs() < 0.01,
        "{got:?}"
    );
    assert!((100..152).contains(&a.2), "{got:?}");
    // (and in the range, the top's edges and the boss's: 12-12, 335 points)
    assert!((268..402).contains(&a.3), "{got:?}");
}
