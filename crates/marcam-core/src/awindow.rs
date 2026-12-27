//! An A window for the rotary operations that otherwise cut all the way round (turning, roughing,
//! flowline, wall, deburr, knurl, flank chamfer, rotary thread; Mar, 2026-12-09).
//!
//! The operation is planned as it is, then its feed moves are cut to the window: the parts of
//! them whose A (the angle under the tool, A 0 on top, the same as [`crate::job::RotaryFinish`]'s
//! `a_range`) lies within `[from, to]`, taken round the turn, are kept, the rest left out. Between
//! two kept parts the tool goes out to the safe radius, turns and moves along there, comes in
//! fast to just above the stock and feeds in at the plunge feed. The strategy's own rapids are
//! not kept: they may have counted on stock cut away by a part now left out.

use crate::det::Det;
use crate::toolpath::Move;

/// Whether `a` (any number of turns) is within the window `[a0, a0 + w]`, taken round the turn.
fn inside(a: f64, a0: f64, w: f64) -> bool {
    (a - a0).rem_euclid(360.0) <= w + 1e-9
}

/// The parts `[t0, t1]` (0..1 along a move from angle `p` to `q`) within the window.
fn spans(p: f64, q: f64, a0: f64, w: f64) -> Vec<[f64; 2]> {
    if (q - p).abs() < 1e-12 {
        return if inside(p, a0, w) {
            vec![[0.0, 1.0]]
        } else {
            Vec::new()
        };
    }
    // where it crosses an edge of the window, in order along the move
    let (lo, hi) = (p.min(q), p.max(q));
    let mut ts = vec![0.0, 1.0];
    for edge in [a0, a0 + w] {
        let mut k = ((lo - edge) / 360.0).floor();
        loop {
            let e = edge + 360.0 * k;
            if e > hi {
                break;
            }
            if e > lo {
                ts.push((e - p) / (q - p));
            }
            k += 1.0;
        }
    }
    ts.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for t in ts.windows(2) {
        if t[1] - t[0] < 1e-12 {
            continue;
        }
        if inside(p + (q - p) * 0.5 * (t[0] + t[1]), a0, w) {
            match out.last_mut() {
                Some(l) if (l[1] - t[0]).abs() < 1e-12 => l[1] = t[1],
                _ => out.push([t[0], t[1]]),
            }
        }
    }
    out
}

/// The angle (degrees) round the axis of a point in the part frame: A 0 on top (+Z), 90 towards +Y.
fn angle_of(p: [f64; 3]) -> f64 {
    p[1].datan2(p[2]).to_degrees()
}

fn lerp3(p: [f64; 3], q: [f64; 3], t: f64) -> [f64; 3] {
    [
        p[0] + (q[0] - p[0]) * t,
        p[1] + (q[1] - p[1]) * t,
        p[2] + (q[2] - p[2]) * t,
    ]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-12 {
        v
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

/// Cut an operation's moves (`moves`, from just after its marker) to the A window `a_range`.
/// `start` is the tool's (X, radius, A) before them; `safe_r` the safe radius, `stock_r` the
/// stock's. Returns the moves kept and the tool's (X, radius, A) after them.
pub fn clip(
    moves: Vec<Move>,
    a_range: [f64; 2],
    start: (Option<f64>, Option<f64>, f64),
    safe_r: f64,
    stock_r: f64,
) -> (Vec<Move>, (Option<f64>, Option<f64>, f64)) {
    let (a0, a1) = (a_range[0].min(a_range[1]), a_range[0].max(a_range[1]));
    let w = a1 - a0;
    // (where it comes in fast to: just above the stock, never above the safe radius)
    let near = (stock_r + 1.0).min(safe_r);
    // its plunge feed: the first plunge's, else the first cut's cap
    let plunge_feed = moves
        .iter()
        .find_map(|m| match m {
            Move::Plunge { feed, .. } => Some(*feed),
            _ => None,
        })
        .or_else(|| {
            moves.iter().find_map(|m| match m {
                Move::Cut { plunge_cap, .. } => Some(*plunge_cap),
                _ => None,
            })
        })
        .unwrap_or(100.0);
    let mut out = Vec::with_capacity(moves.len());
    // where the planned moves have the tool (rotary; and a pose's tip and axis)
    let (mut x, mut r, mut a) = start;
    let mut pose: Option<([f64; 3], [f64; 3])> = None;
    // where the kept moves have it: X, radius, A (unwrapped as the machine turns), and whether
    // it is where the planned moves are (cutting on from there)
    let (mut ex, mut er, mut ea) = start;
    let mut on = false;
    // the turns added to the planned A while on (the kept moves never wind A round for nothing)
    let mut turns = 0.0;
    let mut pose_on = false;
    let mut last_pose: Option<([f64; 3], [f64; 3])> = None;
    let lift = |out: &mut Vec<Move>, er: &mut Option<f64>| {
        if er.is_none_or(|v| v < safe_r - 1e-9) {
            out.push(Move::Rapid {
                x: None,
                r: Some(safe_r),
                a: None,
            });
            *er = Some(safe_r);
        }
    };
    for m in moves {
        match m {
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                x = nx.or(x);
                r = nr.or(r);
                if let Some(v) = na {
                    a = v;
                }
                on = false;
            }
            Move::Plunge { r: nr, feed } => {
                let was = r;
                r = Some(nr);
                if !inside(a, a0, w) {
                    on = false;
                    continue;
                }
                let Some(px) = x else {
                    continue;
                };
                if on && was.is_some() {
                    out.push(Move::Plunge { r: nr, feed });
                    er = Some(nr);
                } else {
                    come_in(
                        &mut out, &mut ex, &mut er, &mut ea, px, nr, a, safe_r, near, feed,
                        &mut turns,
                    );
                }
                on = true;
            }
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                feed,
                plunge_cap,
            } => {
                let (Some(px), Some(pr)) = (x, r) else {
                    (x, r, a) = (Some(nx), Some(nr), na);
                    continue;
                };
                let pa = a;
                for (k, [t0, t1]) in spans(pa, na, a0, w).into_iter().enumerate() {
                    let at = |t: f64| (px + (nx - px) * t, pr + (nr - pr) * t, pa + (na - pa) * t);
                    let (sx, sr, sa) = at(t0);
                    if !(on && k == 0 && t0 < 1e-12) {
                        come_in(
                            &mut out,
                            &mut ex,
                            &mut er,
                            &mut ea,
                            sx,
                            sr,
                            sa,
                            safe_r,
                            near,
                            plunge_feed,
                            &mut turns,
                        );
                    }
                    let (qx, qr, qa) = at(t1);
                    out.push(Move::Cut {
                        x: qx,
                        r: qr,
                        a: qa + turns,
                        feed,
                        plunge_cap,
                    });
                    (ex, er, ea) = (Some(qx), Some(qr), qa + turns);
                    on = t1 > 1.0 - 1e-12;
                }
                if spans(pa, na, a0, w).is_empty() {
                    on = false;
                }
                (x, r, a) = (Some(nx), Some(nr), na);
            }
            Move::Pose {
                tip,
                axis,
                feed: None,
            } => {
                pose = Some((tip, axis));
                pose_on = false;
            }
            Move::Pose {
                tip,
                axis,
                feed: Some(f),
            } => {
                let Some((pt, pax)) = pose else {
                    pose = Some((tip, axis));
                    continue;
                };
                // (the angle along it: unwrapped from its start)
                let (p, mut q) = (angle_of(pt), angle_of(tip));
                q = p + (q - p + 180.0).rem_euclid(360.0) - 180.0;
                let sp = spans(p, q, a0, w);
                for (k, [t0, t1]) in sp.iter().copied().enumerate() {
                    let (s, sa) = (lerp3(pt, tip, t0), unit(lerp3(pax, axis, t0)));
                    if !(pose_on && k == 0 && t0 < 1e-12) {
                        // out along its axis to the safe radius, across there, in along the next's
                        if let Some((lt, la)) = last_pose {
                            out.push(Move::Pose {
                                tip: out_to(lt, la, safe_r),
                                axis: la,
                                feed: None,
                            });
                        }
                        out.push(Move::Pose {
                            tip: out_to(s, sa, safe_r),
                            axis: sa,
                            feed: None,
                        });
                        out.push(Move::Pose {
                            tip: out_to(s, sa, near),
                            axis: sa,
                            feed: None,
                        });
                        out.push(Move::Pose {
                            tip: s,
                            axis: sa,
                            feed: Some(plunge_feed),
                        });
                    }
                    let (e, ea_) = (lerp3(pt, tip, t1), unit(lerp3(pax, axis, t1)));
                    out.push(Move::Pose {
                        tip: e,
                        axis: ea_,
                        feed: Some(f),
                    });
                    last_pose = Some((e, ea_));
                    pose_on = t1 > 1.0 - 1e-12;
                }
                if sp.is_empty() {
                    pose_on = false;
                }
                pose = Some((tip, axis));
            }
            other => out.push(other),
        }
    }
    // out at the end, as it was
    if let Some((lt, la)) = last_pose.filter(|_| pose.is_some()) {
        out.push(Move::Pose {
            tip: out_to(lt, la, safe_r),
            axis: la,
            feed: None,
        });
    }
    lift(&mut out, &mut er);
    (out, (ex, er, ea))
}

/// A pose's tip moved out along its axis until its radius is `r` (at once if it is already).
fn out_to(tip: [f64; 3], axis: [f64; 3], r: f64) -> [f64; 3] {
    let rad = |p: [f64; 3]| p[1].dhypot(p[2]);
    if rad(tip) >= r {
        return tip;
    }
    // (the axis points out of the bar: along it the radius grows; solved by halving)
    let (mut lo, mut hi) = (0.0, 2.0 * r + 10.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if rad([
            tip[0] + axis[0] * mid,
            tip[1] + axis[1] * mid,
            tip[2] + axis[2] * mid,
        ]) < r
        {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    [
        tip[0] + axis[0] * hi,
        tip[1] + axis[1] * hi,
        tip[2] + axis[2] * hi,
    ]
}

/// Out to the safe radius, across to `x` and A `a` (the nearest turn of it), fast in to `near`
/// and in at the plunge feed to `r`.
#[allow(clippy::too_many_arguments)]
fn come_in(
    out: &mut Vec<Move>,
    ex: &mut Option<f64>,
    er: &mut Option<f64>,
    ea: &mut f64,
    x: f64,
    r: f64,
    a: f64,
    safe_r: f64,
    near: f64,
    plunge_feed: f64,
    turns: &mut f64,
) {
    if er.is_none_or(|v| v < safe_r - 1e-9) {
        out.push(Move::Rapid {
            x: None,
            r: Some(safe_r),
            a: None,
        });
        *er = Some(safe_r);
    }
    *turns = 360.0 * ((*ea - a) / 360.0).round();
    let ta = a + *turns;
    out.push(Move::Rapid {
        x: Some(x),
        r: None,
        a: Some(ta),
    });
    if near < safe_r - 1e-9 && near > r {
        out.push(Move::Rapid {
            x: None,
            r: Some(near),
            a: None,
        });
    }
    out.push(Move::Plunge {
        r,
        feed: plunge_feed,
    });
    (*ex, *er, *ea) = (Some(x), Some(r), ta);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(x: f64, r: f64, a: f64) -> Move {
        Move::Cut {
            x,
            r,
            a,
            feed: 500.0,
            plunge_cap: 100.0,
        }
    }

    #[test]
    fn spans_round_the_turn() {
        assert_eq!(spans(0.0, 360.0, 90.0, 90.0), vec![[0.25, 0.5]]);
        assert_eq!(spans(0.0, 720.0, 90.0, 90.0).len(), 2);
        assert!(spans(0.0, 45.0, 90.0, 90.0).is_empty());
        assert_eq!(spans(100.0, 100.0, 90.0, 90.0), vec![[0.0, 1.0]]);
        // a window across 0
        assert_eq!(
            spans(0.0, 360.0, 330.0, 60.0),
            vec![[0.0, 30.0 / 360.0], [330.0 / 360.0, 1.0]]
        );
    }

    #[test]
    fn a_helix_kept_within_its_window() {
        // two turns of a helix in 10° cuts at radius 5, the window 90..180
        let mut moves = vec![
            Move::Rapid {
                x: None,
                r: Some(20.0),
                a: None,
            },
            Move::Rapid {
                x: Some(0.0),
                r: None,
                a: None,
            },
            Move::Plunge { r: 5.0, feed: 80.0 },
        ];
        for i in 1..=72 {
            moves.push(cut(i as f64 * 0.1, 5.0, i as f64 * 10.0));
        }
        moves.push(Move::Rapid {
            x: None,
            r: Some(20.0),
            a: None,
        });
        let (out, end) = clip(moves, [90.0, 180.0], (None, None, 0.0), 20.0, 10.0);
        let mut a_now = 0.0;
        let mut r_now = 20.0;
        for m in &out {
            match *m {
                Move::Cut { a, r, .. } => {
                    assert!(inside(a, 90.0, 90.0), "cut at A {a}");
                    assert!((r - 5.0).abs() < 1e-9);
                    a_now = a;
                }
                Move::Rapid { a: Some(a), .. } => {
                    assert_eq!(r_now, 20.0, "turned at radius {r_now}");
                    a_now = a;
                }
                Move::Rapid { r: Some(v), .. } | Move::Plunge { r: v, .. } => r_now = v,
                _ => {}
            }
        }
        // both turns' parts kept (the second turned back to, not wound on round), the tool out
        // at the end
        assert_eq!(
            out.iter()
                .filter(|m| matches!(m, Move::Plunge { .. }))
                .count(),
            2
        );
        assert!(a_now <= 180.0 + 1e-9);
        assert_eq!(end.1, Some(20.0));
    }
}
