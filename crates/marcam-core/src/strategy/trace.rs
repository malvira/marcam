//! Trace (Kiri:Moto's 3-axis Trace, plan item K2): follow picked edges of the part, open or
//! closed, at any heights. On the edge, beside it (inside or outside a closed one, left or
//! right of an open one, the tool's radius or the offset asked from it) or clearing inside a
//! closed one. Level passes down from the edge's highest point, or (`follow`) along the edge's
//! own heights, each pass lower by the depth so far: a chamfer's sloped edge engraved, a slot
//! along an open edge, an edge deburred where it is not at one height. What it cuts is what was
//! asked for: the part is not checked here (as an engraving's).

use super::three_axis::{descent_feed, leave, levels, material_top, pocket_loops};
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::engrave::Path2;
use crate::job::{StockBox, Trace};
use crate::offset::DistanceField;
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// How far above the material a rapid stops before the tool feeds down (mm).
const GAP: f64 = 0.5;

/// The grid a closed edge is offset on (mm), as a pocket's.
const FIELD_CELL: f64 = 0.02;

/// Plan `op` with `tool` in `stock`.
pub fn trace(
    b: &mut Builder,
    tool: &Cutter,
    stock: &StockBox,
    safe: f64,
    op: &Trace,
) -> Result<(), String> {
    if op.step_down <= 0.0 {
        return Err("trace: the step down must be more than 0".into());
    }
    if op.depth < 0.0 || op.through < 0.0 {
        return Err("trace: the depth and the cut-through are 0 or more".into());
    }
    if op.paths.iter().all(|p| p.len() < 2) {
        return Err("trace: pick the edges to follow".into());
    }
    let r = tool.radius();
    let side = op.side.as_str();
    if !["on", "inside", "outside", "left", "right", "clear"].contains(&side) {
        return Err(format!("trace: unknown side {side:?}"));
    }
    let away = match side {
        "on" | "clear" => 0.0,
        _ => op.offset.unwrap_or(r),
    };
    let climb = op.direction.as_deref() != Some("conventional");
    let top_stock = material_top(stock.max[2]);
    let total = op.depth + op.through;
    b.comment("--- trace ---");
    for (n, raw) in op.paths.iter().enumerate() {
        let mut pts: Vec<[f64; 3]> = raw.clone();
        let closed = pts.len() >= 4 && {
            let (a, c) = (pts[0], pts[pts.len() - 1]);
            (a[0] - c[0]).dhypot(a[1] - c[1]) < 1e-6 && (a[2] - c[2]).abs() < 1e-6
        };
        if closed {
            pts.pop();
        }
        if pts.len() < 2 {
            continue;
        }
        let what = format!("trace: edge {}", n + 1);
        if !closed && matches!(side, "inside" | "outside" | "clear") {
            return Err(format!(
                "{what} is open: it has no inside (left or right of it, or on it)"
            ));
        }
        if side == "clear" && op.follow {
            return Err(format!(
                "{what}: clearing inside it goes level by level (not along its heights)"
            ));
        }
        let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        // each pass: a polyline of tool-tip points (closed: round, back to its first)
        let mut passes: Vec<(Vec<[f64; 3]>, bool)> = Vec::new();
        if side == "clear" {
            let poly: Path2 = pts.iter().map(|p| [p[0], p[1]]).collect();
            let step = if op.stepover > 0.0 {
                op.stepover
            } else {
                0.4 * 2.0 * r
            };
            let loops = pocket_loops(&[poly], r, step)?;
            if loops.is_empty() {
                return Err(format!("{what}: the tool does not fit inside it"));
            }
            let top = zmax + op.offset_z;
            for z in levels(top, top - total, op.step_down) {
                for lp in &loops {
                    let mut l: Vec<[f64; 3]> = lp.iter().map(|q| [q[0], q[1], z]).collect();
                    orient(&mut l, true, climb);
                    passes.push((l, true));
                }
            }
        } else {
            // the edge moved beside itself: left (+) or right (-) of it as it runs
            let left = match side {
                "on" => 0.0,
                "left" => away,
                "right" => -away,
                // round a closed edge: inside is to the left going anticlockwise
                _ => {
                    let ccw = area(&pts) > 0.0;
                    let inward = if ccw { away } else { -away };
                    if side == "inside" {
                        inward
                    } else {
                        -inward
                    }
                }
            };
            let line: Vec<[f64; 3]> = if closed && !op.follow && left != 0.0 {
                // (level passes round a closed edge: offset as a region, any shape)
                offset_closed(&pts, left, area(&pts) > 0.0)
                    .ok_or_else(|| format!("{what}: nothing left of it {away:.3} mm in"))?
            } else {
                beside(&pts, left, closed)
            };
            // which way round, for the side of the tool the material is on
            let mut line = line;
            if closed {
                // the material outside the tool's loop (inside, on) or inside it (outside)
                let ccw_wanted = side != "outside";
                orient(&mut line, ccw_wanted, climb);
            } else {
                // (left of the edge: the part on the tool's right going along it, climb)
                let forward = (left >= 0.0) == climb;
                if !forward {
                    line.reverse();
                }
            }
            if op.follow {
                let k = (total / op.step_down - 1e-9).ceil().max(1.0) as usize;
                for i in 1..=k {
                    let dz = op.offset_z - total * i as f64 / k as f64;
                    let l: Vec<[f64; 3]> = line.iter().map(|q| [q[0], q[1], q[2] + dz]).collect();
                    passes.push((l, closed));
                }
                if total <= 0.0 {
                    let l: Vec<[f64; 3]> = line
                        .iter()
                        .map(|q| [q[0], q[1], q[2] + op.offset_z])
                        .collect();
                    passes.clear();
                    passes.push((l, closed));
                }
            } else {
                let top = zmax + op.offset_z;
                for z in levels(top, top - total, op.step_down) {
                    let l: Vec<[f64; 3]> = line.iter().map(|q| [q[0], q[1], z]).collect();
                    passes.push((l, closed));
                }
            }
        }
        cut_passes(b, safe, top_stock, &mut passes, op);
    }
    Ok(())
}

/// The passes of one edge in turn: down at the first's start from above the material, then
/// each the next: round from its start (closed), or back along it (open, every other one
/// reversed, so the tool stays down).
fn cut_passes(
    b: &mut Builder,
    safe: f64,
    top_stock: f64,
    passes: &mut [(Vec<[f64; 3]>, bool)],
    op: &Trace,
) {
    let mut first = true;
    let mut open_back = false;
    for (l, closed) in passes.iter_mut() {
        if l.is_empty() {
            continue;
        }
        if !*closed && open_back {
            l.reverse();
        }
        let s = l[0];
        if first {
            b.rapid3(None, None, Some(safe));
            b.rapid3(Some(s[0]), Some(s[1]), None);
            b.rapid3(None, None, Some(top_stock.max(s[2]) + GAP));
            b.line3(s[0], s[1], s[2], UP, op.plunge_feed);
            first = false;
        } else {
            // (down from where the pass above left the tool: over it, or beside it)
            let at = b.p3.unwrap_or(s);
            if (at[0] - s[0]).dhypot(at[1] - s[1]) > 1e-6 {
                b.line3(s[0], s[1], at[2], UP, op.feed);
            }
            b.line3(s[0], s[1], s[2], UP, op.plunge_feed);
        }
        // (down a sloped edge: no faster in Z than the plunge feed)
        let mut at = s;
        for q in l.iter().skip(1).chain(closed.then_some(&s)) {
            b.line3(
                q[0],
                q[1],
                q[2],
                UP,
                descent_feed(at, *q, op.feed, op.plunge_feed, b.ramp_tan),
            );
            at = *q;
        }
        if !*closed {
            open_back = !open_back;
        }
    }
    leave(b, safe);
}

/// The signed area of a closed loop's XY (anticlockwise: positive).
fn area(p: &[[f64; 3]]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, c) = (p[i], p[(i + 1) % n]);
            a[0] * c[1] - c[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// Round anticlockwise (`ccw`) for climb, the other way for conventional.
fn orient(l: &mut [[f64; 3]], ccw: bool, climb: bool) {
    if (area(l) > 0.0) != (ccw == climb) {
        l.reverse();
    }
}

/// A closed edge moved `left` mm to its left (its inside when it runs anticlockwise: `ccw`),
/// as a region's offset (its corners rounded going out), at its points' mean height. None when
/// nothing is left of it.
fn offset_closed(pts: &[[f64; 3]], left: f64, ccw: bool) -> Option<Vec<[f64; 3]>> {
    let z = pts.iter().map(|p| p[2]).sum::<f64>() / pts.len() as f64;
    let mut poly: Path2 = pts.iter().map(|p| [p[0], p[1]]).collect();
    poly.push(poly[0]);
    // inside (positive) or out
    let inward = if ccw { left } else { -left };
    let field = DistanceField::padded(
        &[poly],
        FIELD_CELL.max(inward.abs() / 200.0),
        inward.abs() + 1.0,
        if inward < 0.0 { -inward + 1.0 } else { 0.0 },
    );
    let loops = field.loops(inward);
    let best = loops.into_iter().max_by(|a, c| {
        let la = a.len();
        let lc = c.len();
        la.cmp(&lc)
    })?;
    let mut out: Vec<[f64; 3]> = best.iter().map(|q| [q[0], q[1], z]).collect();
    if out.len() > 1 && out[0] == out[out.len() - 1] {
        out.pop();
    }
    (out.len() >= 3).then_some(out)
}

/// `pts` moved `left` mm to its left (negative: right) in XY, each point keeping its height:
/// at a bend by the miter of the two sides (at most twice the distance), at an open end square
/// to its last side.
fn beside(pts: &[[f64; 3]], left: f64, closed: bool) -> Vec<[f64; 3]> {
    if left == 0.0 {
        return pts.to_vec();
    }
    let n = pts.len();
    let normal = |a: [f64; 3], c: [f64; 3]| {
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let l = dx.dhypot(dy);
        if l < 1e-12 {
            None
        } else {
            Some([-dy / l, dx / l])
        }
    };
    (0..n)
        .map(|i| {
            let before = if i > 0 {
                normal(pts[i - 1], pts[i])
            } else if closed {
                normal(pts[n - 1], pts[0])
            } else {
                None
            };
            let after = if i + 1 < n {
                normal(pts[i], pts[i + 1])
            } else if closed {
                normal(pts[n - 1], pts[0])
            } else {
                None
            };
            let m = match (before, after) {
                (Some(a), Some(c)) => {
                    let s = [a[0] + c[0], a[1] + c[1]];
                    let l = s[0].dhypot(s[1]);
                    if l < 1e-9 {
                        a
                    } else {
                        // the miter: 1 / cos(half the turn), at most 2
                        let cos = (l / 2.0).max(0.5);
                        [s[0] / l / cos, s[1] / l / cos]
                    }
                }
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => [0.0, 0.0],
            };
            [pts[i][0] + m[0] * left, pts[i][1] + m[1] * left, pts[i][2]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beside_moves_left_and_keeps_heights() {
        let l = beside(&[[0.0, 0.0, -1.0], [10.0, 0.0, -2.0]], 1.0, false);
        assert!((l[0][1] - 1.0).abs() < 1e-12 && (l[1][1] - 1.0).abs() < 1e-12);
        assert_eq!(l[1][2], -2.0);
        // a square's corner: the miter
        let l = beside(
            &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
            1.0,
            false,
        );
        assert!((l[1][0] - 9.0).abs() < 1e-9 && (l[1][1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_closed_square_offset_in_and_out() {
        let sq = [
            [0.0, 0.0, -3.0],
            [10.0, 0.0, -3.0],
            [10.0, 10.0, -3.0],
            [0.0, 10.0, -3.0],
        ];
        let inner = offset_closed(&sq, 1.0, true).unwrap();
        let xs = inner.iter().map(|p| p[0]);
        let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
            (l.min(x), h.max(x))
        });
        assert!(
            (lo - 1.0).abs() < 0.03 && (hi - 9.0).abs() < 0.03,
            "{lo} {hi}"
        );
        let outer = offset_closed(&sq, -1.0, true).unwrap();
        let hi = outer.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        assert!((hi - 11.0).abs() < 0.03, "{hi}");
        assert!(outer.iter().all(|p| p[2] == -3.0));
    }
}
