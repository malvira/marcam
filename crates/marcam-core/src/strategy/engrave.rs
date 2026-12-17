//! Engraving (follow paths and single-line text at a depth) and V-carving (depth from the
//! V-bit angle and the distance to the outline), on a vise (X/Y/Z) or wrapped round the
//! rotary axis (path X along the axis, path Y as arc length round the surface radius `top`,
//! centred on the top of the bar at A0).
//!
//! V-carving is exact for a V-bit: the tip at depth d(p) / tan(half angle), d the distance to
//! the outline, never cuts below that surface anywhere, because d changes by at most the
//! distance moved (it is 1-Lipschitz), while the cone's sides rise by distance / tan.

use crate::det::Det;
use crate::engrave::{text_paths, Path2, Region};
use crate::job::{Engrave, Vcarve};
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Where the cut goes: on the vise (Z up) or wrapped round the rotary axis.
#[derive(Clone, Copy)]
pub enum Surface<'a> {
    /// Flat top at Z `top`.
    Flat { top: f64 },
    /// Cylinder of radius `top` round X.
    Wrapped { top: f64 },
    /// (survey item 44) On the vise, onto the part: `z(x, y)` the tool's tip where it rests
    /// on the part there (a drop-cutter), each point that far down from it.
    Projected { z: &'a dyn Fn(f64, f64) -> f64 },
}

/// The longest straight move along a projected path (mm): longer ones are split, so the cut
/// follows the part between the path's points.
pub const PROJECTED_STEP: f64 = 0.2;

/// The operation's polylines: its paths plus its text.
pub fn engrave_paths(op: &Engrave) -> Result<Vec<Path2>, String> {
    let mut out: Vec<Path2> = op.paths.iter().filter(|p| p.len() >= 2).cloned().collect();
    if !op.text.trim().is_empty() {
        out.extend(text_paths(
            &op.text,
            op.text_height,
            op.text_at,
            op.text_rotate,
        )?);
    }
    if out.is_empty() {
        return Err("engrave needs text or paths".into());
    }
    Ok(out)
}

/// A point of the path at depth `d` below the surface: tool tip (x, y, z) on the vise, or
/// (x, radius, A degrees) wrapped.
fn place(s: Surface, p: [f64; 2], d: f64) -> [f64; 3] {
    match s {
        Surface::Flat { top } => [p[0], p[1], top - d],
        Surface::Wrapped { top } => [p[0], top - d, (p[1] / top).to_degrees()],
        Surface::Projected { z } => [p[0], p[1], z(p[0], p[1]) - d],
    }
}

fn go_to(b: &mut Builder, s: Surface, safe: f64, at: [f64; 3], plunge: f64) {
    match s {
        Surface::Flat { top } => {
            b.rapid3(None, None, Some(safe));
            b.rapid3(Some(at[0]), Some(at[1]), None);
            b.rapid3(None, None, Some(top + 1.0));
            b.line3(at[0], at[1], at[2], UP, plunge);
        }
        Surface::Wrapped { top } => {
            b.rapid_r(safe);
            b.rapid(Some(at[0]), None, Some(at[2]));
            b.rapid_r(top + 1.0);
            b.plunge(at[1], plunge);
        }
        Surface::Projected { z } => {
            b.rapid3(None, None, Some(safe));
            b.rapid3(Some(at[0]), Some(at[1]), None);
            // (2 mm over the part: over a finishing allowance left on it too)
            b.rapid3(None, None, Some((z(at[0], at[1]) + 2.0).min(safe)));
            b.line3(at[0], at[1], at[2], UP, plunge);
        }
    }
}

/// Survey item 27: to `at` by a hop at `h` (over the stock's top) where that is quicker than by
/// the safe height ([`super::three_axis::hop`]), down from just over the surface.
fn hop_to(b: &mut Builder, s: Surface, safe: f64, h: f64, at: [f64; 3], feed: f64, plunge: f64) {
    match s {
        Surface::Flat { top } if super::three_axis::hop(b, safe, at[0], at[1], h, feed) => {
            b.linked = false;
            b.rapid3(None, None, Some(top + 1.0));
            b.line3(at[0], at[1], at[2], UP, plunge);
        }
        _ => go_to(b, s, safe, at, plunge),
    }
}

fn cut(b: &mut Builder, s: Surface, at: [f64; 3], feed: f64, plunge: f64) {
    match s {
        Surface::Flat { .. } | Surface::Projected { .. } => {
            // down a V's side no faster than the plunge feed
            let f = b.p3.map_or(feed, |p| {
                super::three_axis::descent_feed(p, at, feed, plunge, b.ramp_tan)
            });
            b.line3(at[0], at[1], at[2], UP, f)
        }
        Surface::Wrapped { .. } => b.cut(at[0], at[1], at[2], feed, plunge),
    }
}

fn lift(b: &mut Builder, s: Surface, safe: f64) {
    match s {
        Surface::Flat { .. } | Surface::Projected { .. } => b.rapid3(None, None, Some(safe)),
        Surface::Wrapped { .. } => b.rapid_r(safe),
    }
}

/// Follow every path at each depth level down to `depth`. `hop` (survey item 27, links that
/// stay down): from one level to the next straight down in the groove (an open path cut back
/// the other way), from one path to the next a hop at this height (over the stock's top), not
/// the safe height.
pub fn engrave(
    b: &mut Builder,
    s: Surface,
    safe: f64,
    op: &Engrave,
    hop: Option<f64>,
) -> Result<(), String> {
    if op.depth <= 0.0 {
        return Err("engrave depth must be > 0".into());
    }
    let paths = engrave_paths(op)?;
    let levels = super::three_axis::levels(0.0, -op.depth, op.step_down.max(0.01));
    b.comment("--- engrave ---");
    let mut first = true;
    for path in &paths {
        let closed = path.len() > 2 && path[0] == path[path.len() - 1];
        for (i, &l) in levels.iter().enumerate() {
            if crate::budget::over() {
                break;
            }
            let d = -l;
            // (with hops: an open path every other level from its end back)
            let back: Vec<[f64; 2]>;
            let pts: &[[f64; 2]] = if hop.is_some() && !closed && i % 2 == 1 {
                back = path.iter().rev().copied().collect();
                &back
            } else {
                path
            };
            match hop {
                // down in the groove, where the last level ended
                Some(_) if i > 0 => cut(b, s, place(s, pts[0], d), op.feed, op.plunge_feed),
                Some(h) if !first => {
                    hop_to(b, s, safe, h, place(s, pts[0], d), op.feed, op.plunge_feed)
                }
                _ => go_to(b, s, safe, place(s, pts[0], d), op.plunge_feed),
            }
            first = false;
            for (k, q) in pts[1..].iter().enumerate() {
                // long straight segments stay straight on the vise; wrapped they become
                // helices on the surface, exactly the straight line in the unrolled view;
                // projected, split to follow the part
                if let Surface::Projected { .. } = s {
                    let a = pts[k];
                    let n = ((q[0] - a[0]).dhypot(q[1] - a[1]) / PROJECTED_STEP).ceil() as usize;
                    for i in 1..n {
                        let t = i as f64 / n as f64;
                        let m = [a[0] + t * (q[0] - a[0]), a[1] + t * (q[1] - a[1])];
                        cut(b, s, place(s, m, d), op.feed, op.plunge_feed);
                    }
                }
                cut(b, s, place(s, *q, d), op.feed, op.plunge_feed);
            }
            if hop.is_none() {
                lift(b, s, safe);
            }
        }
    }
    if hop.is_some() {
        lift(b, s, safe);
    }
    Ok(())
}

/// V-carve the closed paths with a V-bit of `half_angle` (radians): rows `stepover` apart
/// across the region, points `sample` apart along them, each at depth
/// min(distance to the outline / tan(half angle), max_depth).
/// `hop` (survey item 27): from one span to the next a hop at this height (over the stock's
/// top), not the safe height.
pub fn vcarve(
    b: &mut Builder,
    s: Surface,
    safe: f64,
    half_angle: f64,
    op: &Vcarve,
    hop: Option<f64>,
) -> Result<(), String> {
    let tan = half_angle.dtan();
    if tan.is_nan() || tan <= 0.0 {
        return Err("vcarve needs a V-bit with an angle".into());
    }
    let reach = op.max_depth * tan;
    let mut paths = op.paths.clone();
    if !op.text.is_empty() {
        paths.extend(crate::engrave::outline_text(
            &op.text,
            op.text_height,
            op.text_at,
            op.text_rotate,
            op.text_weight,
        )?);
    }
    let region = Region::new(&paths, reach);
    if region.is_empty() {
        return Err("vcarve needs closed paths (3 or more points each) or text".into());
    }
    if op.inlay == "male" {
        return male_plug(b, s, safe, tan, op, &paths);
    }
    if op.vcarve_pattern == "offset" {
        return offset_carve(b, s, safe, tan, op, &paths, &region, reach);
    }
    let depth_at = |p: [f64; 2]| (region.distance(p, reach) / tan).min(op.max_depth);
    let step = op.stepover.max(0.005);
    let n = (((region.hi[1] - region.lo[1]) / step).ceil() as usize).max(1);
    b.comment("--- V-carve ---");
    let mut first = true;
    for k in 0..=n {
        if crate::budget::over() {
            break;
        }
        let y = region.lo[1] + (region.hi[1] - region.lo[1]) * k as f64 / n as f64;
        let mut spans = region.spans(y);
        if k % 2 == 1 {
            spans.reverse();
        }
        for (x0, x1) in spans {
            let (x0, x1) = if k % 2 == 1 { (x1, x0) } else { (x0, x1) };
            // (projected: no longer than a projected step, to follow the part)
            let sample = match s {
                Surface::Projected { .. } => op.sample.min(PROJECTED_STEP),
                _ => op.sample,
            };
            let m = (((x1 - x0).abs() / sample.max(0.005)).ceil() as usize).max(1);
            let pts: Vec<[f64; 2]> = (0..=m)
                .map(|i| [x0 + (x1 - x0) * i as f64 / m as f64, y])
                .collect();
            let to = place(s, pts[0], depth_at(pts[0]));
            match hop {
                Some(h) if !first => hop_to(b, s, safe, h, to, op.feed, op.plunge_feed),
                _ => go_to(b, s, safe, to, op.plunge_feed),
            }
            first = false;
            for w in pts.windows(2) {
                refined(b, s, &depth_at, w[0], w[1], 0, op);
            }
            if hop.is_none() {
                lift(b, s, safe);
            }
        }
    }
    if hop.is_some() {
        lift(b, s, safe);
    }
    Ok(())
}

/// (survey item 32) V-carve in loops round the outline: at each distance in from it, `stepover`
/// apart (and its last within the widest part), the loop there at that distance's depth (the
/// `max_depth` at most), the outermost first; then each sharp outside corner traced down its
/// bisector, deepening as it goes, to where the corner's walls stop meeting (the loops' corners
/// are a step apart: between them the V would leave the corner's crease short). Where the
/// region narrows below the next level (a neck between two letters, a thin stroke), the cells no
/// loop's V reaches are cut in lines along their ridge at the V's own depth.
#[allow(clippy::too_many_arguments)]
fn offset_carve(
    b: &mut Builder,
    s: Surface,
    safe: f64,
    tan: f64,
    op: &Vcarve,
    paths: &[Path2],
    region: &crate::engrave::Region,
    reach: f64,
) -> Result<(), String> {
    let h = (op.sample.max(0.005) * 0.5).clamp(0.01, 0.1);
    let field = crate::offset::DistanceField::new(paths, h, f64::INFINITY);
    let widest = field.max();
    let step = op.stepover.max(0.005);
    let n = ((widest / step).ceil() as usize).max(1);
    b.comment("--- V-carve (offset) ---");
    let run = |b: &mut Builder, lp: &Path2, depth: f64| {
        go_to(b, s, safe, place(s, lp[0], depth), op.plunge_feed);
        for q in lp.iter().skip(1).chain(std::iter::once(&lp[0])) {
            cut(b, s, place(s, *q, depth), op.feed, op.plunge_feed);
        }
        lift(b, s, safe);
    };
    let mut levels: Vec<f64> = Vec::new();
    let mut loops_at: Vec<Vec<Path2>> = Vec::new();
    for k in 1..=n {
        if crate::budget::over() {
            break;
        }
        // (the last a hair inside the widest: its loop round the ridge)
        let at = (k as f64 * step).min(widest - 0.25 * h);
        if at <= 0.0 {
            continue;
        }
        levels.push(at);
        let depth = (at / tan).min(op.max_depth);
        let here = field.loops(at);
        for lp in &here {
            if lp.len() >= 2 {
                run(b, lp, depth);
            }
        }
        loops_at.push(here);
        if at >= widest - 0.25 * h - 1e-12 {
            break;
        }
    }
    // (where the region narrows to a neck or a stroke thinner than the next level, no loop
    // of that level runs: the cells there that no loop's V reaches, cut in lines along them at
    // the V's own depth; else a channel narrower than the first level is never cut)
    let (nx, ny) = (field.nx, field.ny);
    let indexes: Vec<crate::offset::SegIndex> = loops_at
        .iter()
        .map(|ls| {
            let refs: Vec<&[[f64; 2]]> = ls.iter().map(|l| l.as_slice()).collect();
            crate::offset::SegIndex::new(&refs, step + 2.0 * h)
        })
        .collect();
    let open: Vec<bool> = field
        .d
        .iter()
        .enumerate()
        .map(|(c, &d)| {
            let k = levels.iter().position(|&l| d <= l);
            let p = [
                field.x0 + (c % nx) as f64 * h,
                field.y0 + (c / nx) as f64 * h,
            ];
            d > 0.5 * h && k.is_some_and(|k| indexes[k].nearest(p) > levels[k] - d + h)
        })
        .collect();
    let depth_at = |p: [f64; 2]| (region.distance(p, reach) / tan).min(op.max_depth);
    let mut seen = vec![false; nx * ny];
    for start in 0..nx * ny {
        if !open[start] || seen[start] || crate::budget::over() {
            continue;
        }
        let mut part = vec![start];
        seen[start] = true;
        let mut at = 0;
        while at < part.len() {
            let c = part[at];
            at += 1;
            let (i, j) = (c % nx, c / nx);
            for (ok, c2) in [
                (i > 0, c.wrapping_sub(1)),
                (i + 1 < nx, c + 1),
                (j > 0, c.wrapping_sub(nx)),
                (j + 1 < ny, c + nx),
            ] {
                if ok && open[c2] && !seen[c2] {
                    seen[c2] = true;
                    part.push(c2);
                }
            }
        }
        let (mut lo, mut hi) = ([usize::MAX; 2], [0usize; 2]);
        for &c in &part {
            let ij = [c % nx, c / nx];
            for q in 0..2 {
                lo[q] = lo[q].min(ij[q]);
                hi[q] = hi[q].max(ij[q]);
            }
        }
        let mine = |ij: [usize; 2]| {
            ij[0] < nx
                && ij[1] < ny
                && open[ij[1] * nx + ij[0]]
                && part.contains(&(ij[1] * nx + ij[0]))
        };
        // (lines along the part's longer side, `stepover` apart across it)
        let along = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
        let across = 1 - along;
        let pt = |a: f64, c: f64| {
            let mut q = [0.0; 2];
            q[along] = a;
            q[across] = c;
            [field.x0 + q[0] * h, field.y0 + q[1] * h]
        };
        // (a line on every row of cells across it: a neck is a few cells wide, and its ridge,
        // where the V must run, can be on any of them)
        for c in lo[across]..=hi[across] {
            let c = c as f64;
            let mut span: Vec<[f64; 2]> = Vec::new();
            let flush = |b: &mut Builder, span: &mut Vec<[f64; 2]>| {
                if span.len() >= 2 {
                    go_to(
                        b,
                        s,
                        safe,
                        place(s, span[0], depth_at(span[0])),
                        op.plunge_feed,
                    );
                    for w in span.windows(2) {
                        refined(b, s, &depth_at, w[0], w[1], 0, op);
                    }
                    lift(b, s, safe);
                }
                span.clear();
            };
            for a in lo[along]..=hi[along] {
                let mut ij = [0usize; 2];
                ij[along] = a;
                ij[across] = c.round() as usize;
                // (on the neck's ridge only: no cell beside it across deeper by half a cell)
                let d_at = |ij: [usize; 2]| field.d[ij[1] * nx + ij[0]];
                let side = |off: isize| {
                    let mut q = ij;
                    let v = q[across] as isize + off;
                    if v < 0 || v as usize >= if across == 0 { nx } else { ny } {
                        return f64::NEG_INFINITY;
                    }
                    q[across] = v as usize;
                    d_at(q)
                };
                if mine(ij) && d_at(ij) >= side(-1).max(side(1)) - 0.5 * h {
                    span.push(pt(a as f64, c));
                } else {
                    flush(b, &mut span);
                }
            }
            flush(b, &mut span);
        }
    }
    // the corners' creases
    let inside = |q: [f64; 2]| {
        region
            .spans(q[1])
            .iter()
            .any(|&(x0, x1)| q[0] > x0.min(x1) && q[0] < x0.max(x1))
    };
    let ds = op.sample.clamp(0.005, 0.1);
    for path in paths {
        let m = path.len();
        if m < 3 {
            continue;
        }
        for i in 0..m {
            if crate::budget::over() {
                break;
            }
            let (p, v, n) = (path[(i + m - 1) % m], path[i], path[(i + 1) % m]);
            let unit = |a: [f64; 2]| {
                let l = (a[0] - v[0]).hypot(a[1] - v[1]);
                (l > 1e-9).then(|| [(a[0] - v[0]) / l, (a[1] - v[1]) / l])
            };
            let (Some(u1), Some(u2)) = (unit(p), unit(n)) else {
                continue;
            };
            let bis = [u1[0] + u2[0], u1[1] + u2[1]];
            let lb = bis[0].hypot(bis[1]);
            // (a sharp corner only: its walls more than 10 degrees off straight)
            if lb < 2.0 * (5f64.to_radians()).sin() {
                continue;
            }
            let bis = [bis[0] / lb, bis[1] / lb];
            if !inside([v[0] + bis[0] * 0.01, v[1] + bis[1] * 0.01]) {
                continue;
            }
            let mut pts = vec![(v, 0.0)];
            let mut last = 0.0;
            for k in 1..100_000 {
                let q = [v[0] + bis[0] * ds * k as f64, v[1] + bis[1] * ds * k as f64];
                let dd = region.distance(q, reach);
                if dd <= last + 1e-6 || !inside(q) {
                    break;
                }
                last = dd;
                let depth = (dd / tan).min(op.max_depth);
                pts.push((q, depth));
                if depth >= op.max_depth {
                    break;
                }
            }
            if pts.len() < 2 {
                continue;
            }
            go_to(b, s, safe, place(s, pts[0].0, pts[0].1), op.plunge_feed);
            for &(q, depth) in &pts[1..] {
                cut(b, s, place(s, q, depth), op.feed, op.plunge_feed);
            }
            lift(b, s, safe);
        }
    }
    Ok(())
}

/// (survey item 32) The male plug of an inlay, mirrored left to right about the outline's
/// middle (turned over about Y, it fits the pocket): rows across the outline and the V's width
/// round it; where a point is out from the plug's wall (the outline less `glue_gap`), the tip at
/// `start_depth` plus that distance down the V, `max_depth` more at most.
fn male_plug(
    b: &mut Builder,
    s: Surface,
    safe: f64,
    tan: f64,
    op: &Vcarve,
    paths: &[Path2],
) -> Result<(), String> {
    let width = op.max_depth * tan;
    let cap = width + op.glue_gap + 1.0;
    let (x_lo, x_hi) = paths
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, e), p| {
            (a.min(p[0]), e.max(p[0]))
        });
    let mid = 0.5 * (x_lo + x_hi);
    let mirrored: Vec<Path2> = paths
        .iter()
        .map(|p| p.iter().map(|q| [2.0 * mid - q[0], q[1]]).collect())
        .collect();
    let region = Region::new(&mirrored, cap);
    // the signed distance out from the plug's wall
    let out = |p: [f64; 2]| {
        let d = region.distance(p, cap);
        let inside = region
            .spans(p[1])
            .iter()
            .any(|&(a, e)| p[0] >= a && p[0] < e);
        (if inside { -d } else { d }) + op.glue_gap
    };
    let depth_at = |p: [f64; 2]| op.start_depth + (out(p).max(0.0) / tan).min(op.max_depth);
    let cut_here = |p: [f64; 2]| {
        let e = out(p);
        (0.0..=width).contains(&e)
    };
    let (lo, hi) = (
        [region.lo[0] - width, region.lo[1] - width],
        [region.hi[0] + width, region.hi[1] + width],
    );
    let step = op.stepover.max(0.005);
    let n = (((hi[1] - lo[1]) / step).ceil() as usize).max(1);
    let m = (((hi[0] - lo[0]) / op.sample.max(0.005)).ceil() as usize).max(1);
    b.comment("--- V-carve (male inlay plug) ---");
    for k in 0..=n {
        if crate::budget::over() {
            break;
        }
        let y = lo[1] + (hi[1] - lo[1]) * k as f64 / n as f64;
        let mut xs: Vec<[f64; 2]> = (0..=m)
            .map(|i| [lo[0] + (hi[0] - lo[0]) * i as f64 / m as f64, y])
            .collect();
        if k % 2 == 1 {
            xs.reverse();
        }
        let mut on = false;
        let mut prev = xs[0];
        for &q in &xs {
            match (on, cut_here(q)) {
                (false, true) => {
                    go_to(b, s, safe, place(s, q, depth_at(q)), op.plunge_feed);
                    on = true;
                }
                (true, true) => refined(b, s, &depth_at, prev, q, 0, op),
                (true, false) => {
                    lift(b, s, safe);
                    on = false;
                }
                _ => {}
            }
            prev = q;
        }
        if on {
            lift(b, s, safe);
        }
    }
    Ok(())
}

/// Cut from `a` to `p` (already at `a`), splitting where the straight move would go deeper
/// than the target between the points.
fn refined(
    b: &mut Builder,
    s: Surface,
    depth_at: &dyn Fn([f64; 2]) -> f64,
    a: [f64; 2],
    p: [f64; 2],
    level: u32,
    op: &Vcarve,
) {
    let mid = [(a[0] + p[0]) / 2.0, (a[1] + p[1]) / 2.0];
    if level < 10 && depth_at(mid) < (depth_at(a) + depth_at(p)) / 2.0 - op.tolerance {
        refined(b, s, depth_at, a, mid, level + 1, op);
        refined(b, s, depth_at, mid, p, level + 1, op);
        return;
    }
    cut(b, s, place(s, p, depth_at(p)), op.feed, op.plunge_feed);
}
