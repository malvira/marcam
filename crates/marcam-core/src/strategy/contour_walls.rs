//! Survey item 28: a 2D contour's walls done better, each its own setting (none set: the
//! contour as it was, `three_axis::contour`):
//!
//! - `ramp`: down to each level along the contour itself, arriving at its start at depth
//!   (held up over the tabs), not plunged; with `spiral` (main's) and no `ramp`, the same down a
//!   whole lap from the level above; with both, the ramp wins (Mar, 2026-12-15);
//! - `xy_passes` (`xy_stepover` apart): passes side by side at each level from the waste side in;
//! - `finish_pass`: the levels leave that much on the wall, taken off by one pass at the full
//!   depth, entered from the slot already cut beside it;
//! - `spring_pass`: the last pass round again at the full depth;
//! - `lead_overlap`: on past the start before leaving;
//! - `tab_ramp`: up onto the tabs and down from them at an angle (tabs wider at the foot);
//! - `open`: an open path traced on it, each level back the way the last came.

use super::three_axis::{
    contour_with_tabs, crosses_itself, descent_feed, enter, leave, leave_xy, levels,
    offset_polygon_corners, offset_traced, placed_spans, ramp_in, tab_spans,
};
use crate::det::Det;
use crate::job::{Contour, StockBox};
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Whether any of the item's settings is set.
pub(super) fn wanted(op: &Contour) -> bool {
    op.ramp > 0.0
        || op.xy_passes > 1
        || op.finish_pass > 0.0
        || op.spring_pass
        || op.lead_overlap > 0.0
        || op.tab_ramp > 0.0
        || op.open
}

/// A closed path (its last point not repeating its first) walked by arc length.
struct Ring {
    pts: Vec<[f64; 2]>,
    /// Arc length at each point (`at[0]` = 0), and the whole length at the end.
    at: Vec<f64>,
    total: f64,
}

impl Ring {
    fn new(pts: Vec<[f64; 2]>) -> Ring {
        let n = pts.len();
        let mut at = Vec::with_capacity(n + 1);
        let mut s = 0.0;
        for i in 0..n {
            at.push(s);
            let (a, c) = (pts[i], pts[(i + 1) % n]);
            s += (c[0] - a[0]).dhypot(c[1] - a[1]);
        }
        at.push(s);
        Ring { pts, at, total: s }
    }

    /// The point at arc length `s` (any, wrapped round).
    fn point(&self, s: f64) -> [f64; 2] {
        let s = s.rem_euclid(self.total.max(1e-12));
        let n = self.pts.len();
        let i = self
            .at
            .partition_point(|&x| x <= s)
            .saturating_sub(1)
            .min(n - 1);
        let (a, c) = (self.pts[i], self.pts[(i + 1) % n]);
        let l = self.at[i + 1] - self.at[i];
        let t = if l > 0.0 { (s - self.at[i]) / l } else { 0.0 };
        [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t]
    }

    /// The unit direction of travel at arc length `s`.
    fn tangent(&self, s: f64) -> [f64; 2] {
        let s = s.rem_euclid(self.total.max(1e-12));
        let n = self.pts.len();
        let i = self
            .at
            .partition_point(|&x| x <= s)
            .saturating_sub(1)
            .min(n - 1);
        let (a, c) = (self.pts[i], self.pts[(i + 1) % n]);
        let l = (c[0] - a[0]).dhypot(c[1] - a[1]).max(1e-12);
        [(c[0] - a[0]) / l, (c[1] - a[1]) / l]
    }

    /// The arc lengths of the corners in (`s0`, `s1`) (`s1` may be past the whole length:
    /// round again), in order.
    fn corners(&self, s0: f64, s1: f64) -> Vec<f64> {
        let mut out = Vec::new();
        let n = self.pts.len();
        let mut lap = (s0 / self.total).floor();
        loop {
            let base = lap * self.total;
            if base > s1 {
                break;
            }
            for i in 0..n {
                let s = base + self.at[i];
                if s > s0 + 1e-9 && s < s1 - 1e-9 {
                    out.push(s);
                }
            }
            lap += 1.0;
        }
        out
    }
}

/// How high the tool goes at arc length `s` on a pass at `z`: up to `tab_top` over the tabs
/// (`spans`, arc lengths), and with `slope` (tan of the tab ramp; 0: straight up and down) down
/// from there on either side.
fn height(ring: &Ring, spans: &[(f64, f64)], z: f64, tab_top: f64, slope: f64, s: f64) -> f64 {
    if z >= tab_top {
        return z;
    }
    let t = ring.total;
    let s = s.rem_euclid(t.max(1e-12));
    let mut h = z;
    for &(a, e) in spans {
        // (the span's distance from s, round the ring either way)
        let d = [-t, 0.0, t]
            .iter()
            .map(|k| {
                let (a, e) = (a + k, e + k);
                if s < a {
                    a - s
                } else if s > e {
                    s - e
                } else {
                    0.0
                }
            })
            .fold(f64::INFINITY, f64::min);
        let up = if d <= 1e-9 {
            tab_top
        } else if slope > 0.0 {
            tab_top - d * slope
        } else {
            z
        };
        h = h.max(up);
    }
    h
}

/// Feed along the ring from `s0` to `s1` (arc lengths, `s1` > `s0`, past the whole length
/// round again) at the heights `zf(s)`, through the corners and the tabs' ends (`marks`).
#[allow(clippy::too_many_arguments)]
fn walk(
    b: &mut Builder,
    ring: &Ring,
    s0: f64,
    s1: f64,
    marks: &[f64],
    zf: &dyn Fn(f64) -> f64,
    op: &Contour,
    ramp_tan: f64,
) {
    let mut ss = ring.corners(s0, s1);
    // the tabs' ends and where their ramps start, on every lap the walk covers
    let laps = ((s1 - s0) / ring.total).ceil() as i64 + 1;
    for &m in marks {
        for k in -1..=laps {
            let s = m + k as f64 * ring.total + (s0 / ring.total).floor() * ring.total;
            if s > s0 + 1e-9 && s < s1 - 1e-9 {
                ss.push(s);
            }
        }
    }
    ss.push(s1);
    ss.sort_by(f64::total_cmp);
    ss.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for s in ss {
        let p = ring.point(s);
        let z = zf(s);
        let f = b.p3.map_or(op.feed, |q| {
            descent_feed(q, [p[0], p[1], z], op.feed, op.plunge_feed, ramp_tan)
        });
        b.line3(p[0], p[1], z, UP, f);
        // (a straight jump at a tab's end, without a ramp: up or down there)
        let z2 = zf(s + 1e-7);
        if (z2 - z).abs() > 1e-9 {
            let f = if z2 > z { op.feed } else { op.plunge_feed };
            b.line3(p[0], p[1], z2, UP, f);
        }
    }
}

/// The contour, done as its settings ask (see the module).
pub(super) fn contour_walls(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Contour,
    clear: Option<&mut super::contour_clear::Clearing>,
) -> Result<(), String> {
    let r = d / 2.0;
    let top = op.top.unwrap_or(stock.max[2]);
    let bottom = top - op.depth;
    if op.open {
        if op.clears() {
            super::contour_clear::no_side(b);
        }
        return open_trace(b, safe, op, top, bottom);
    }
    if op.path.len() < 3 {
        return Err("contour needs a closed path of at least 3 points".into());
    }
    let mut src = op.path.clone();
    while src.len() > 3 && {
        let (a, b) = (src[0], src[src.len() - 1]);
        (a[0] - b[0]).dhypot(a[1] - b[1]) < 1e-9
    } {
        src.pop();
    }
    let src0 = src.clone();
    // the waste side: out from an outline, in from a hole; on it, none
    let sgn = match op.side.as_str() {
        "outside" => 1.0,
        "inside" => -1.0,
        _ => 0.0,
    };
    let base = op.boundary_offset + sgn * leave_xy();
    let climb = op.direction.as_deref() != Some("conventional");
    let leads = op.lead_in > 0.0 || op.lead_out > 0.0;
    // the tool's path `extra` further out on the waste side, oriented and started as the
    // contour's own (climb or conventional; with leads, in the middle of its longest edge)
    let make = |extra: f64| -> Vec<[f64; 2]> {
        let g = base + sgn * extra;
        let out = match op.side.as_str() {
            "outside" => r + g,
            "inside" => -r + g,
            _ => g,
        };
        let mut path = if out == 0.0 {
            src.clone()
        } else {
            // (as `three_axis::contour`: an offset crossing itself round a tight corner, the
            // loop that far from the outline traced instead)
            let p = offset_polygon_corners(&src, out, op.corners == "round");
            if crosses_itself(&p) {
                offset_traced(&src, out).unwrap_or(p)
            } else {
                p
            }
        };
        let area: f64 = (0..path.len())
            .map(|i| {
                let (a, b) = (path[i], path[(i + 1) % path.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        let want_ccw = (op.side == "inside") == climb;
        if (area > 0.0) != want_ccw {
            path.reverse();
        }
        if leads {
            let n = path.len();
            let k = (0..n)
                .max_by(|&i, &j| {
                    let l = |i: usize| {
                        let (a, b) = (path[i], path[(i + 1) % n]);
                        (b[0] - a[0]).dhypot(b[1] - a[1])
                    };
                    l(i).total_cmp(&l(j))
                })
                .unwrap_or(0);
            let (a, b) = (path[k], path[(k + 1) % n]);
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let mut rotated = vec![mid];
            rotated.extend((1..n).map(|i| path[(k + i) % n]));
            // (the edge's own first half, back to the middle, closes it)
            rotated.push(a);
            path = rotated;
        }
        path
    };
    let tab_top = bottom + op.tab_height;
    let spans_of = |path: &[[f64; 2]]| {
        let mut tabs = tab_spans(path, op.tabs, op.tab_width + d);
        tabs.extend(placed_spans(&src0, path, &op.tab_at, op.tab_width + d));
        tabs
    };
    let mut zs = levels(top, bottom, op.step_down);
    let final_path = make(0.0);
    let any_tabs = !spans_of(&final_path).is_empty();
    if any_tabs && tab_top < top && !zs.iter().any(|z| (z - tab_top).abs() < 1e-6) {
        zs.push(tab_top);
        zs.sort_by(|a, b| b.total_cmp(a));
    }
    // the passes at each level, from the waste side in
    let (n, fp) = if sgn != 0.0 {
        (op.xy_passes.max(1), op.finish_pass.max(0.0))
    } else {
        (1, 0.0)
    };
    let step = op.xy_stepover.unwrap_or(0.4 * d).max(0.01);
    let passes: Vec<Vec<[f64; 2]>> = (0..n)
        .map(|k| make(fp + (n - 1 - k) as f64 * step))
        .collect();
    // the stock beside them cleared first at each level, out from the outermost pass (with tabs,
    // down to their top)
    let floor = if any_tabs { tab_top } else { bottom };
    let mut clear = clear.and_then(|c| c.start(b, op, fp + (n - 1) as f64 * step, floor));
    b.comment("--- contour (walls) ---");
    let slope = if op.tab_ramp > 0.0 {
        op.tab_ramp.min(80.0).to_radians().dtan()
    } else {
        0.0
    };
    // the leads, on the waste side
    let waste_left = |ring: &Ring| {
        let ccw = (0..ring.pts.len())
            .map(|i| {
                let (a, b) = (ring.pts[i], ring.pts[(i + 1) % ring.pts.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            > 0.0;
        (op.side == "inside") == ccw
    };
    // (survey item 48) the first pass at each level and an open path cut full width (a slot):
    // at `slot_feed` of the feed; the passes inside them, the finishing and spring passes and
    // the leads at the feed
    let slot = Contour {
        feed: op.feed * op.slot_feed.clamp(0.1, 1.0),
        ..op.clone()
    };
    for z in zs {
        if let Some(c) = &mut clear {
            c.level(b, safe, z);
        }
        for (k, path) in passes.iter().enumerate() {
            let lap = if k == 0 { &slot } else { op };
            if crate::budget::over() {
                break;
            }
            let ring = Ring::new(path.clone());
            let spans = spans_of(path);
            let marks = marks_of(&spans, tab_top - z, slope);
            let zf = |s: f64| height(&ring, &spans, z, tab_top, slope, s);
            let p0 = ring.pts[0];
            let side = {
                let left = waste_left(&ring);
                move |t: [f64; 2]| if left { [-t[1], t[0]] } else { [t[1], -t[0]] }
            };
            let z_start = z + op.step_down.max(0.5);
            if op.lead_in > 0.0 {
                // down beside the contour on the waste side, in along a quarter arc
                let t = ring.tangent(0.0);
                let (nn, lr) = (side(t), op.lead_in);
                let c = [p0[0] + nn[0] * lr, p0[1] + nn[1] * lr];
                let arc: Vec<[f64; 2]> = (0..=8)
                    .map(|k| {
                        let th = std::f64::consts::FRAC_PI_2 * k as f64 / 8.0;
                        let (cs, sn) = (th.dcos(), th.dsin());
                        [
                            c[0] - lr * (cs * t[0] + sn * nn[0]),
                            c[1] - lr * (cs * t[1] + sn * nn[1]),
                        ]
                    })
                    .collect();
                enter(
                    b,
                    safe,
                    arc[0][0],
                    arc[0][1],
                    z_start,
                    zf(0.0),
                    op.plunge_feed,
                );
                for q in arc.iter().skip(1) {
                    b.line3(q[0], q[1], zf(0.0), UP, op.feed);
                }
            } else if op.ramp > 0.0 || op.spiral {
                // down along the contour, arriving at its start at depth: at the ramp's angle,
                // or (Spiral without a ramp) a whole lap from the level above
                let (tan, len) = if op.ramp > 0.0 {
                    let tan = op.ramp.min(45.0).to_radians().dtan();
                    (tan, (z_start - z) / tan)
                } else {
                    ((z_start - z) / ring.total.max(1e-9), ring.total)
                };
                let s1 = ring.total * (1.0 + (len / ring.total).ceil());
                let s0 = s1 - len;
                let ramp_z = |s: f64| (z + (s1 - s) * tan).max(zf(s));
                let q = ring.point(s0);
                b.rapid3(None, None, Some(safe));
                b.rapid3(Some(q[0]), Some(q[1]), None);
                b.rapid3(None, None, Some(z_start.max(zf(s0))));
                walk(b, &ring, s0, s1, &marks, &ramp_z, lap, tan);
            } else {
                enter(b, safe, p0[0], p0[1], z_start, zf(0.0), op.plunge_feed);
            }
            if z >= tab_top - 1e-9 || spans.is_empty() || slope > 0.0 {
                walk(b, &ring, 0.0, ring.total, &marks, &zf, lap, 0.0);
            } else {
                let mut closed = path.clone();
                closed.push(path[0]);
                contour_with_tabs(b, &closed[..closed.len() - 1], &spans, z, tab_top, lap);
            }
            finish_out(b, &ring, &spans, &marks, z, tab_top, slope, op, &side);
            leave(b, safe);
        }
    }
    // the finishing pass, then the spring pass: at the full depth, in from the slot beside
    let mut last: Vec<(f64, &str)> = Vec::new();
    if fp > 0.0 {
        last.push((fp, "finishing pass"));
    }
    if op.spring_pass {
        last.push((0.0, "spring pass"));
    }
    for (from, what) in last {
        if crate::budget::over() {
            break;
        }
        b.comment(format!("--- contour: {what} ---"));
        let ring = Ring::new(final_path.clone());
        let spans = spans_of(&final_path);
        let marks = marks_of(&spans, tab_top - bottom, slope);
        let zf = |s: f64| height(&ring, &spans, bottom, tab_top, slope, s);
        let p0 = ring.pts[0];
        let left = waste_left(&ring);
        let t = ring.tangent(0.0);
        let nn = if left { [-t[1], t[0]] } else { [t[1], -t[0]] };
        let q = [p0[0] + nn[0] * from, p0[1] + nn[1] * from];
        let ze = zf(0.0);
        enter(b, safe, q[0], q[1], ze + 0.5, ze, op.plunge_feed);
        b.line3(p0[0], p0[1], ze, UP, op.feed);
        walk(b, &ring, 0.0, ring.total, &marks, &zf, op, 0.0);
        let side = move |t: [f64; 2]| if left { [-t[1], t[0]] } else { [t[1], -t[0]] };
        finish_out(b, &ring, &spans, &marks, bottom, tab_top, slope, op, &side);
        if op.lead_out <= 0.0 && op.lead_overlap <= 0.0 {
            b.line3(q[0], q[1], ze, UP, op.feed);
        }
        leave(b, safe);
    }
    Ok(())
}

/// The tabs' ends and where their ramps start and end (`rise`: from the pass to the tab's top).
fn marks_of(spans: &[(f64, f64)], rise: f64, slope: f64) -> Vec<f64> {
    let mut m = Vec::new();
    for &(a, e) in spans {
        m.push(a);
        m.push(e);
        if slope > 0.0 && rise > 0.0 {
            m.push(a - rise / slope);
            m.push(e + rise / slope);
        }
    }
    m
}

/// After a lap: on past the start by the overlap, then off along the lead-out's arc.
#[allow(clippy::too_many_arguments)]
fn finish_out(
    b: &mut Builder,
    ring: &Ring,
    spans: &[(f64, f64)],
    marks: &[f64],
    z: f64,
    tab_top: f64,
    slope: f64,
    op: &Contour,
    side: &dyn Fn([f64; 2]) -> [f64; 2],
) {
    let zf = |s: f64| height(ring, spans, z, tab_top, slope, s);
    let mut end = ring.total;
    if op.lead_overlap > 0.0 {
        let e = ring.total + op.lead_overlap.min(ring.total);
        walk(b, ring, ring.total, e, marks, &zf, op, 0.0);
        end = e;
    }
    if op.lead_out > 0.0 {
        let p = ring.point(end);
        let t = ring.tangent(end - 1e-6);
        let (nn, lr) = (side(t), op.lead_out);
        let c = [p[0] + nn[0] * lr, p[1] + nn[1] * lr];
        let zo = b.p3.map_or(z, |q| q[2]);
        for k in 1..=8 {
            let th = std::f64::consts::FRAC_PI_2 * k as f64 / 8.0;
            let (cs, sn) = (th.dcos(), th.dsin());
            b.line3(
                c[0] + lr * (-cs * nn[0] + sn * t[0]),
                c[1] + lr * (-cs * nn[1] + sn * t[1]),
                zo,
                UP,
                op.feed,
            );
        }
    }
}

/// An open path traced on it, level by level, each back the way the last came (ramped in along
/// its first segment with `ramp`).
fn open_trace(
    b: &mut Builder,
    safe: f64,
    op: &Contour,
    top: f64,
    bottom: f64,
) -> Result<(), String> {
    if op.path.len() < 2 {
        return Err("an open contour needs a path of at least 2 points".into());
    }
    if op.side != "on" {
        return Err("an open path is traced on it: side \"on\"".into());
    }
    if op.tabs > 0 || !op.tab_at.is_empty() {
        return Err("tabs need a closed outline (not an open path)".into());
    }
    b.comment("--- contour (open path) ---");
    for (i, z) in levels(top, bottom, op.step_down).into_iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        let pts: Vec<[f64; 2]> = if i % 2 == 0 {
            op.path.clone()
        } else {
            op.path.iter().rev().copied().collect()
        };
        let z_start = z + op.step_down.max(0.5);
        if op.ramp > 0.0 && (pts[1][0] - pts[0][0]).dhypot(pts[1][1] - pts[0][1]) > 1e-6 {
            ramp_in(
                b,
                safe,
                pts[0],
                pts[1],
                z_start,
                z,
                op.ramp,
                op.feed,
                op.plunge_feed,
            );
        } else {
            enter(b, safe, pts[0][0], pts[0][1], z_start, z, op.plunge_feed);
        }
        for p in &pts[1..] {
            b.line3(p[0], p[1], z, UP, op.feed * op.slot_feed.clamp(0.1, 1.0));
        }
        leave(b, safe);
    }
    Ok(())
}
