//! A pocket whose floor is the part's own, of any shape (filleted, domed, sloped, stepped): the
//! flat pocket's clearing (offset loops, or adaptive), level by level, at each level only where
//! the tool can stand inside the outline without cutting the part. The outline (its walls at
//! the rim) is followed exactly, as a flat pocket's; inside it the part is found with the
//! drop-cutter ([`DropCutter3`]). What it leaves is steps on the floor, a step-down high at
//! most, for a finish.

use super::three_axis::{
    adaptive_cell, cut_loops, emit_adaptive, enter, leave, levels, material_top, offset_loops,
    DropCutter3, MAX_LOOP_SPACING, POCKET_FIELD_CELL, POCKET_LOOP_TOL,
};
use crate::dropcutter::Cutter;
use crate::engrave::Region;
use crate::job::{Pocket, StockBox};
use crate::mesh::{cross, sub, Mesh, Triangle};
use crate::offset::{simplify, DistanceField};
use crate::toolpath::Builder;

type Path = Vec<[f64; 2]>;

/// The part may stand this far above a level and be taken as at it (mm): the pocket's depth is
/// rounded, a file's corners are single precision.
const AT: f64 = 1e-3;
/// On the outline, or past it (mm).
const ON: f64 = 2e-3;
/// Grid cells at most this (mm), where the area allows.
const CELL: f64 = 0.1;
/// Flat parts of the floor given a level of their own: at most this many.
const MAX_FLATS: usize = 24;

fn inside(region: &Region, p: [f64; 2]) -> bool {
    region
        .spans(p[1])
        .iter()
        .any(|&(a, b)| p[0] >= a && p[0] < b)
}

/// `mesh` without what stands outside the outline or on it (the walls that fall straight from
/// it, the face round it): the outline keeps the tool from those, and running along a wall is
/// not a cut into it.
fn inside_of(mesh: &Mesh, region: &Region) -> Mesh {
    let out = |p: [f64; 2]| !inside(region, p) || region.distance(p, 1.0) <= ON;
    let keep = |t: &Triangle| {
        let beside = |k: usize| {
            t.iter().all(|p| p[k] < region.lo[k]) || t.iter().all(|p| p[k] > region.hi[k])
        };
        if beside(0) || beside(1) {
            return false;
        }
        let c = [0, 1, 2].map(|k| [t[k][0], t[k][1]]);
        let mid = [
            (c[0][0] + c[1][0] + c[2][0]) / 3.0,
            (c[0][1] + c[1][1] + c[2][1]) / 3.0,
        ];
        if c.iter().any(|&p| !out(p)) || !out(mid) {
            return true;
        }
        // (one that reaches in between its corners: a floor of few triangles, something over
        // the pocket)
        (0..3).any(|e| {
            let (a, b) = (c[e], c[(e + 1) % 3]);
            let n = (((b[0] - a[0]).abs() + (b[1] - a[1]).abs()) / 0.25).ceil();
            (1..n.min(400.0) as usize).any(|k| {
                let f = k as f64 / n;
                !out([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f])
            })
        })
    };
    Mesh {
        triangles: mesh.triangles.iter().filter(|t| keep(t)).copied().collect(),
        faces: Vec::new(),
    }
}

/// The heights of the flat parts of the floor inside the outline, each `area` mm2 or more.
fn flats(mesh: &Mesh, region: &Region, area: f64) -> Vec<f64> {
    let mut at: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
    for t in &mesh.triangles {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-12 || n[2] / l < 0.9999 {
            continue;
        }
        let mean = |k: usize| (t[0][k] + t[1][k] + t[2][k]) / 3.0;
        if inside(region, [mean(0), mean(1)]) {
            *at.entry((mean(2) * 1000.0).round() as i64).or_default() += 0.5 * l;
        }
    }
    let mut v: Vec<(f64, f64)> = at
        .into_iter()
        .filter(|&(_, a)| a >= area)
        .map(|(z, a)| (a, z as f64 / 1000.0))
        .collect();
    // (the largest, of too many: a textured floor)
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(MAX_FLATS);
    v.into_iter().map(|(_, z)| z).collect()
}

/// Clear `op` ([`Pocket::follow_floor`]) of the part `mesh` with the cutter `c`. `leave_xy`:
/// the walls' stock to leave; the floor's is the operation's `leave_z` (its depth already that
/// much less). `over`: how high the stock stands in its outline.
#[allow(clippy::too_many_arguments)]
pub fn pocket_on_floor(
    b: &mut Builder,
    c: Cutter,
    mesh: &Mesh,
    stock: &StockBox,
    safe: f64,
    op: &Pocket,
    leave_xy: f64,
    over: f64,
) -> Result<(), String> {
    use super::adaptive::{clear_level, Grid, Params};
    let d = 2.0 * c.radius();
    let r = c.radius();
    let c = c.grown(leave_xy).ok_or_else(|| {
        format!(
            "stock to leave on the walls ({leave_xy} mm) takes a flat or ball tool, no thinner than it"
        )
    })?;
    // how far the tool's centre keeps from the outline
    let keep = c.radius();
    if op.paths.is_empty() {
        return Err("a pocket to the part's floor needs its outline: pick it".into());
    }
    let region = Region::new(&op.paths, 1.0);
    let part = inside_of(mesh, &region);
    // (none of it in the outline: a pocket straight through)
    let dc = DropCutter3::new(&part, c);
    let (w, l) = (
        region.hi[0] - region.lo[0] + 2.0 * d,
        region.hi[1] - region.lo[1] + 2.0 * d,
    );
    let mut h = adaptive_cell(d, w, l);
    if h > CELL && w * l / (CELL * CELL) < super::three_axis::ADAPTIVE_MAX_CELLS as f64 {
        h = CELL;
    }
    let field = DistanceField::new(&op.paths, h, keep + 4.0 * h);
    if field.max() <= keep + 1e-6 {
        return Err(format!(
            "the pocket is nowhere wide enough for the {d} mm tool"
        ));
    }
    let g = Grid {
        x0: field.x0,
        y0: field.y0,
        h: field.h,
        nx: field.nx,
        ny: field.ny,
    };
    let n = g.len();
    // the lowest the tool's tip may be at a point; over the grid, and the part's own height
    let lowest = |p: [f64; 2]| dc.z_at(p[0], p[1], -1e9) + op.leave_z;
    let mut surf = vec![f64::INFINITY; n];
    let mut floor = vec![f64::INFINITY; n];
    for k in 0..n {
        if k % g.nx == 0 && crate::budget::over() {
            return Ok(());
        }
        let p = g.point(k);
        // (and a cell past where its centre may be: where a loop's crossing is looked for)
        if field.d[k] >= keep - 1.5 * h {
            surf[k] = lowest(p);
        }
        if field.d[k] > 0.0 {
            floor[k] = dc.part_top(p[0], p[1], -1e9) + op.leave_z;
        }
    }
    let top = op.top.unwrap_or(stock.max[2]);
    let bottom = top - op.depth;
    // the step-down's levels, and the floor's flats between them: cut to their height. (The stock
    // can stand above the rim, a bar's well above: cleared down to it first, a step-down at a time)
    let over = top.max(over);
    let start = material_top(over);
    let mut zs = levels(top, bottom, op.step_down);
    if start > top + 0.01 {
        zs.extend(levels(over, top, op.step_down));
    }
    zs.retain(|&z| z < start - 1e-6 || (z - bottom).abs() < 1e-9);
    for z in flats(&part, &region, std::f64::consts::PI * r * r) {
        let z = z + op.leave_z;
        if z > bottom + 0.02 && z < start - 0.02 && !zs.iter().any(|&l| (l - z).abs() < AT) {
            zs.push(z);
        }
    }
    zs.sort_by(|a, b| b.total_cmp(a));

    b.comment(if op.adaptive {
        "--- pocket (adaptive, to the part's floor) ---"
    } else {
        "--- pocket (outline, to the part's floor) ---"
    });
    let step = (op.stepover * d).clamp(0.01, MAX_LOOP_SPACING * d);
    let params = Params {
        r,
        ae: (op.stepover * d).clamp(0.02 * d, d),
        climb: true,
        helix: if op.ramp > 0.0 { 0.75 * r } else { 0.0 },
        trochoidal: false,
    };
    let mut open = vec![true; n];
    let (mut plunges, mut plunged, mut cut) = (0, 0usize, false);
    let mut at = [f64::NAN; 2];
    // (the first level from over the stock itself, which can stand above the rim: a sliver of it, less
    // than a cell, is left beside the walls for their lap to take)
    let mut above = start.max(top);
    // (the level before's outlines and loops: the same again where its area is)
    let mut last: Option<(Vec<Path>, Vec<Path>)> = None;
    for z in zs {
        if crate::budget::over() {
            break;
        }
        // where the tool's centre may stand at this level
        let clear: Vec<bool> = surf.iter().map(|&s| s <= z + AT).collect();
        let allowed: Vec<bool> = (0..n).map(|k| clear[k] && field.d[k] >= keep).collect();
        // ... and that area's outlines: the pocket's own where only it stops the tool, else
        // where the part does, found along each grid edge
        let mask = DistanceField {
            x0: field.x0,
            y0: field.y0,
            h: field.h,
            nx: field.nx,
            ny: field.ny,
            d: (0..n)
                .map(|k| {
                    if allowed[k] {
                        (field.d[k] - keep).max(1e-9)
                    } else if field.d[k] < keep {
                        (field.d[k] - keep).min(-1e-9)
                    } else {
                        -1e-9
                    }
                })
                .collect(),
        };
        let rims: Vec<Path> = mask
            .loops_at(0.0, &|p, q, a, o| {
                let (from, to, vi, vo) = if a > 0.0 { (p, q, a, o) } else { (q, p, o, a) };
                let on = |t: f64| {
                    [
                        from[0] + (to[0] - from[0]) * t,
                        from[1] + (to[1] - from[1]) * t,
                    ]
                };
                // (a hair of the mask's own when the outline is not what stops it)
                let (mut lo, mut hi) = (0.0, if vo < -2e-9 { vi / (vi - vo) } else { 1.0 });
                if lowest(on(hi)) <= z + AT {
                    return on(hi);
                }
                for _ in 0..12 {
                    let m = 0.5 * (lo + hi);
                    if lowest(on(m)) <= z + AT {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                on(lo)
            })
            .into_iter()
            .map(|l| simplify(&l, POCKET_LOOP_TOL))
            .filter(|l| l.len() >= 4)
            .collect();
        if rims.is_empty() {
            continue;
        }
        cut = true;
        if op.adaptive {
            let material: Vec<bool> = (0..n)
                .map(|k| field.d[k] > 0.0 && floor[k] <= z + AT)
                .collect();
            let cl = clear_level(g, &allowed, &material, &mut open, params, None);
            plunges += cl.plunges;
            // (each level inside the one before's area: in from just above that)
            emit_adaptive(
                b,
                &cl,
                z,
                &|_, _, _| above + 0.5,
                safe,
                op.feed,
                op.plunge_feed,
                op.ramp,
                true,
                None,
            );
            for lp in &rims {
                enter(
                    b,
                    safe,
                    lp[0][0],
                    lp[0][1],
                    above.max(z) + 0.5,
                    z,
                    op.plunge_feed,
                );
                for q in lp.iter().skip(1) {
                    b.line3(q[0], q[1], z, [0.0, 0.0, 1.0], op.feed);
                }
                leave(b, safe);
            }
        } else {
            let loops = match &last {
                Some((was, loops)) if *was == rims => loops.clone(),
                _ => {
                    // the area's own outlines last, exactly, the loops inside them at the
                    // stepover
                    let cell = (d / 40.0).clamp(POCKET_FIELD_CELL, 0.15);
                    let f = DistanceField::new(&rims, cell, f64::INFINITY);
                    let mut loops: Vec<Path> = offset_loops(&f, 0.0, r, step)
                        .into_iter()
                        .filter(|(l, _)| *l > 0.0)
                        .map(|(_, l)| l)
                        .collect();
                    loops.extend(rims.iter().cloned());
                    loops
                }
            };
            cut_loops(b, d, safe, op, &loops, z, &mut at, &mut plunged);
            last = Some((rims, loops));
        }
        above = z;
    }
    if !cut && !crate::budget::over() {
        return Err(format!(
            "the pocket is nowhere wide enough for the {d} mm tool above its floor"
        ));
    }
    if plunges > 0 {
        b.warnings.push(format!(
            "adaptive pocket: {plunges} plunge(s) straight into the material (no room for a helix, or no ramp)"
        ));
    }
    if plunged > 0 {
        b.warnings.push(format!(
            "pocket: {plunged} loop(s) too short to ramp along (round less than the {d} mm tool): plunged at the plunge feed"
        ));
    }
    Ok(())
}
