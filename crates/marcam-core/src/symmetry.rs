//! (survey item 25) Blade symmetry: whether a part turned about X by 360/N looks the same (an
//! impeller of N blades), and a rotary program planned over one such sector replayed round the
//! rest.

use crate::dropcutter::{Cutter, DropCutter};
use crate::mesh::Mesh;
use crate::Move;

/// Angles sampled round the part: divisible by every N from 2 to 10, 12, 14, 15, 18, 20, 21
/// and 24.
pub const SYMMETRY_ANGLES: usize = 2520;

/// Places sampled along X.
pub const SYMMETRY_XS: usize = 40;

/// The largest N (2 to 24) for which the part's outline round X (its radius along each ray, at
/// [`SYMMETRY_XS`] places over `x_range` or its length, [`SYMMETRY_ANGLES`] angles) is the same,
/// within `tol` mm, turned by 360/N; 1: none.
pub fn symmetry_order(mesh: &Mesh, x_range: Option<[f64; 2]>, tol: f64) -> u32 {
    let Some((lo, hi)) = mesh.bounds() else {
        return 1;
    };
    let [x0, x1] = x_range.unwrap_or([lo[0], hi[0]]);
    // (a hair in from the ends: an end face is all on the axis's side)
    let pad = (x1 - x0).abs() * 0.01;
    let dc = DropCutter::new(mesh, Cutter::Flat { radius: 1e-3 });
    let n_a = SYMMETRY_ANGLES;
    let r: Vec<Vec<f64>> = (0..SYMMETRY_XS)
        .map(|i| {
            let x = x0 + pad + (x1 - x0 - 2.0 * pad) * (i as f64 + 0.5) / SYMMETRY_XS as f64;
            (0..n_a)
                .map(|k| dc.radius_at(x, k as f64 * 360.0 / n_a as f64, 0.0))
                .collect()
        })
        .collect();
    for n in (2..=24u32).rev() {
        if !n_a.is_multiple_of(n as usize) {
            continue;
        }
        let s = n_a / n as usize;
        let same = r
            .iter()
            .all(|row| (0..n_a).all(|k| (row[k] - row[(k + s) % n_a]).abs() <= tol));
        if same {
            return n;
        }
    }
    1
}

/// A rotary program's moves planned over one sector replayed `n` times round, each turned by
/// 360/n more: between sectors the tool goes out to `safe_r` and turns there. Moves before the
/// first rotary move (an operation's marker, a tool change, comments) are kept once.
pub fn replay(moves: &[Move], n: u32, safe_r: f64) -> Vec<Move> {
    let start = moves
        .iter()
        .position(|m| {
            matches!(
                m,
                Move::Rapid { .. } | Move::Plunge { .. } | Move::Cut { .. }
            )
        })
        .unwrap_or(moves.len());
    let mut out: Vec<Move> = moves.to_vec();
    let step = 360.0 / n.max(1) as f64;
    for k in 1..n.max(1) {
        let turn = step * k as f64;
        out.push(Move::Rapid {
            x: None,
            r: Some(safe_r),
            a: None,
        });
        for m in &moves[start..] {
            out.push(match m {
                Move::Rapid { x, r, a } => Move::Rapid {
                    x: *x,
                    r: *r,
                    a: a.map(|a| a + turn),
                },
                Move::Cut {
                    x,
                    r,
                    a,
                    feed,
                    plunge_cap,
                } => Move::Cut {
                    x: *x,
                    r: *r,
                    a: a + turn,
                    feed: *feed,
                    plunge_cap: *plunge_cap,
                },
                other => other.clone(),
            });
        }
    }
    out
}
