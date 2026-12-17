//! A Y window for rotary flowline (Mar, 2026-12-17: "flowline should get definable Y extents"):
//! the Y the tool may be at off the axis, `[lo, hi]` (machine Y, the tool's centre line).
//!
//! The strategy keeps to it as it plans (each side's Y and the turns that face the walls, see
//! [`crate::strategy::rotary_flowline_sides`]); this is the last word on it, after it has planned:
//! a pose below the safe radius whose Y is outside is left out, and the tool goes from the last
//! pose kept straight up to the safe radius, along there to above the next pose kept, and down
//! (fast to half a mm above it, then at the plunge feed when that pose cuts). A move between two
//! kept poses stays inside: the machine takes Y straight from one to the other. Up at the safe
//! radius (or above) Y is free: the tool is clear of the part there. Other moves are kept as they
//! are (over the axis, Y is 0).

use crate::kinematics::{solve_a, to_machine, to_part};
use crate::toolpath::Move;

/// A pose this far outside the window still counts as in it (mm: the digits written).
const EPS: f64 = 1e-6;

fn upright(x: f64, y: f64, z: f64, a: f64, feed: Option<f64>) -> Move {
    Move::Pose {
        tip: to_part([x, y, z], a),
        axis: to_part([0.0, 0.0, 1.0], a),
        feed,
    }
}

/// Cut an operation's moves (`moves`, from just after its marker) to the Y window `lim` (`[lo,
/// hi]`, in order). `safe_r` is the safe radius (machine Z of a pose up there), `plunge` the
/// plunge feed. Returns the moves kept and how many stretches were left out.
pub fn clip(moves: Vec<Move>, lim: [f64; 2], safe_r: f64, plunge: f64) -> (Vec<Move>, usize) {
    let mut out = Vec::with_capacity(moves.len());
    // the last pose kept (machine X, Y, Z, A), and whether some were left out since
    let mut last: Option<[f64; 4]> = None;
    let mut gap = false;
    let mut cuts = 0;
    let mut a_prev = 0.0;
    let lift = |out: &mut Vec<Move>, l: Option<[f64; 4]>| {
        if let Some(l) = l.filter(|l| l[2] < safe_r - EPS) {
            out.push(upright(l[0], l[1], safe_r, l[3], None));
        }
    };
    for m in moves {
        let Move::Pose { tip, axis, feed } = &m else {
            out.push(m);
            continue;
        };
        // (a tool tilted along X: not one of flowline's; kept)
        let Ok(a) = solve_a(*axis, a_prev) else {
            out.push(m);
            continue;
        };
        a_prev = a;
        let p = to_machine(*tip, a);
        let high = p[2] >= safe_r - EPS;
        let inside = p[1] >= lim[0] - EPS && p[1] <= lim[1] + EPS;
        if !high && !inside {
            if !gap {
                cuts += 1;
            }
            gap = true;
            continue;
        }
        let q = [p[0], p[1], p[2], a];
        if gap {
            gap = false;
            lift(&mut out, last);
            if !high {
                out.push(upright(p[0], p[1], safe_r, a, None));
                if feed.is_some() {
                    out.push(upright(p[0], p[1], p[2] + 0.5, a, None));
                    out.push(upright(p[0], p[1], p[2], a, Some(plunge)));
                    last = Some(q);
                    continue;
                }
            }
        }
        out.push(m);
        last = Some(q);
    }
    if gap {
        lift(&mut out, last);
    }
    (out, cuts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn y_of(m: &Move) -> (f64, f64, bool) {
        let Move::Pose { tip, axis, feed } = m else {
            panic!("{m:?}")
        };
        let a = solve_a(*axis, 0.0).unwrap();
        let p = to_machine(*tip, a);
        (p[1], p[2], feed.is_some())
    }

    #[test]
    fn poses_outside_are_left_out_and_the_tool_lifted_over_them() {
        let safe = 20.0;
        let mv = vec![
            upright(0.0, 0.0, safe, 10.0, None),
            upright(0.0, 1.0, 5.0, 10.0, Some(100.0)),
            upright(1.0, 2.0, 5.0, 12.0, Some(100.0)),
            upright(2.0, 4.0, 5.0, 14.0, Some(100.0)),
            upright(3.0, 5.0, 5.0, 16.0, Some(100.0)),
            upright(4.0, 2.5, 5.0, 18.0, Some(100.0)),
            upright(5.0, 2.0, 5.0, 20.0, Some(100.0)),
            upright(5.0, 9.0, safe, 20.0, None),
        ];
        let (out, cuts) = clip(mv.clone(), [0.0, 3.0], safe, 40.0);
        assert_eq!(cuts, 1);
        let ys: Vec<_> = out.iter().map(y_of).collect();
        // every pose below the safe radius inside [0, 3]; the safe one past it kept
        for (y, z, _) in &ys {
            assert!(*z >= safe - 1e-9 || (0.0..=3.0).contains(y), "{ys:?}");
        }
        // up from (1, 2), along, down above (4, 2.5) and in at the plunge feed
        assert_eq!(ys.len(), 9, "{ys:?}");
        assert!((ys[3].1 - safe).abs() < 1e-9 && (ys[3].0 - 2.0).abs() < 1e-9);
        assert!((ys[4].1 - safe).abs() < 1e-9 && (ys[4].0 - 2.5).abs() < 1e-9);
        assert!((ys[5].1 - 5.5).abs() < 1e-9 && !ys[5].2);
        let Move::Pose { feed, .. } = &out[6] else {
            panic!()
        };
        assert_eq!(*feed, Some(40.0));
        // all inside: the same moves
        assert_eq!(clip(mv.clone(), [-10.0, 10.0], safe, 40.0).0, mv);
    }
}
