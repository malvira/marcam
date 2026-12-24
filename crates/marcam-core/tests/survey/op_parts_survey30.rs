//! (survey item 30: waterline levels from a scallop) on the op test part `op_block`: its
//! waterline (2 mm ball) round the dome (slopes 30 to 70 degrees) and down the round pocket's
//! vertical wall, levels 0.1 mm apart (as before, fine enough for the dome) against levels from a
//! 0.005 mm scallop (1 mm apart at most). The scallops worked out exactly from the levels (two
//! balls resting on the dome's sphere, and on the wall): about the same worst scallop, with fewer
//! levels and in less time. Both plan clean.

use crate::op_parts;

use marcam::{Move, Toolpath};
use serde_json::json;

/// The ball's radius (ball-metal-2x6).
const R: f64 = 1.0;
/// The dome: a sphere of this radius round (45, 33, ZC), a cap 10 across and 3.5 high on the
/// round pocket's floor (Z -4.5): R = (5^2 + 3.5^2) / (2 x 3.5).
const RS: f64 = (25.0 + 12.25) / 7.0;
const ZC: f64 = -4.5 + 3.5 - RS;
/// The round pocket's wall, vertical, from its floor to the part's top.
const FLOOR: f64 = -4.5;
const TOP: f64 = -0.5;

/// The levels cut (the heights of the moves along them, the highest first).
fn levels(tps: &[Toolpath]) -> Vec<f64> {
    let mut zs: Vec<f64> = Vec::new();
    let mut z0 = f64::NAN;
    for mv in tps.iter().flat_map(|t| t.moves.iter()) {
        if let Move::Line3 { z, .. } = *mv {
            if (z - z0).abs() < 1e-9 && !zs.iter().any(|&q| (q - z).abs() < 1e-6) {
                zs.push(z);
            }
            z0 = z;
        } else if let Move::Rapid3 { z: Some(z), .. } = *mv {
            z0 = z;
        }
    }
    zs.sort_by(|a, b| b.total_cmp(a));
    zs
}

/// The scallop between two levels (tip heights) on the dome: the balls' centres on the sphere
/// of radius RS + R round its centre, where their circles cross (the nearer crossing) less RS.
fn dome_scallop(a: f64, b: f64) -> f64 {
    let c = |z: f64| {
        let cz = z + R - ZC;
        [((RS + R).powi(2) - cz * cz).max(0.0).sqrt(), cz]
    };
    let (p, q) = (c(a), c(b));
    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let k = (R * R - d * d / 4.0).max(0.0).sqrt();
    let n = [-(q[1] - p[1]) / d, (q[0] - p[0]) / d];
    let x = [m[0] + n[0] * k, m[1] + n[1] * k];
    let y = [m[0] - n[0] * k, m[1] - n[1] * k];
    x[0].hypot(x[1]).min(y[0].hypot(y[1])) - RS
}

/// The worst scallop on the dome at 30 degrees and steeper, and on the pocket's wall.
fn worst(zs: &[f64]) -> (f64, f64) {
    let top = ZC + (RS + R) * 30f64.to_radians().cos() - R;
    let (mut dome, mut wall) = (0.0f64, 0.0f64);
    for w in zs.windows(2) {
        if w[1] > FLOOR + 1e-6 && w[0] <= top + 1e-6 {
            dome = dome.max(dome_scallop(w[0], w[1]));
        }
        if w[1] > FLOOR + 1e-6 && w[0] <= TOP {
            let dz = w[0] - w[1];
            wall = wall.max(R - (R * R - dz * dz / 4.0).max(0.0).sqrt());
        }
    }
    (dome, wall)
}

#[test]
fn op_block_waterline_levels_from_a_scallop() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op11");
    let mut got = Vec::new();
    for (sd, sc) in [(0.1, 0.0), (1.0, 0.005)] {
        let mut o = own.clone();
        o["id"] = json!("survey30");
        o["step_down"] = json!(sd);
        o["scallop"] = json!(sc);
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[o]));
        op_parts::assert_clean(&r, &format!("step_down {sd}, scallop {sc}"), 0.01);
        let zs = levels(&r.tps);
        let w = worst(&zs);
        eprintln!(
            "step_down {sd}, scallop {sc}: {} levels, {} lines, {:.0} s, worst scallop dome {:.4} wall {:.4}",
            zs.len(),
            r.lines,
            r.secs,
            w.0,
            w.1
        );
        got.push((zs.len(), r.secs, w));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.2 .0 < 0.005 * 1.15 && a.2 .1 < 0.005 * 1.15, "{got:?}");
    assert!(a.2 .0.max(a.2 .1) < 1.2 * b.2 .0.max(b.2 .1), "{got:?}");
    assert!(a.0 < b.0 && a.1 < 0.9 * b.1, "{got:?}");
    // (35 levels and 685 s on 12-12: a change of more than a fifth is looked at)
    assert!((28..=42).contains(&a.0), "{got:?}");
    assert!((548.0..822.0).contains(&a.1), "{got:?}");
}
