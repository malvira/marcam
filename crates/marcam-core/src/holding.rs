//! Workholding check (survey item 31): what [`crate::jaw_check`] says besides cuts into the
//! jaws, for a block in a vise. The grip deep enough; the jaws touching a stock carried from the
//! setup before along its Y faces, not where that setup cut them away; no cut taking the gripped
//! faces away below the jaws' top; and after a cut right through, nothing left standing free of
//! the stock the jaws hold (the part cut out with no tabs). Warnings only: the plan is as it was.

use crate::carry::Carried;
use crate::cutter_for;
use crate::job::{Job, StockBox};
use crate::sim3::{simulate3, Heightmap3};
use crate::toolpath::{Move, Toolpath};

/// Less grip than this (mm) is warned of.
pub const MIN_GRIP: f64 = 2.0;
/// Closer than this to a gripped face (mm) below the jaws' top, a cut thins what they hold.
pub const FACE_KEEP: f64 = 0.5;
/// The share of each Y face the jaws must touch of a carried stock.
pub const MIN_TOUCH: f64 = 0.5;
/// Material cut free of the gripped stock: more than this (mm2, seen from above) is warned of.
pub const LOOSE_AREA: f64 = 1.0;

/// The warnings (program, what), as [`crate::jaw_check`]'s.
pub fn holding_check(job: &Job, tps: &[Toolpath]) -> Vec<(String, String)> {
    let (Some(sb), Some(grip)) = (job.stock_box, job.jaws) else {
        return Vec::new();
    };
    let first = tps.first().map(|t| t.name.clone()).unwrap_or_default();
    let mut out = Vec::new();
    if grip < MIN_GRIP - 1e-9 {
        out.push((
            first.clone(),
            format!("the vise grips the stock only {grip:.1} mm deep: at least {MIN_GRIP:.0} mm holds it against the cut"),
        ));
    }
    let jaw_top = sb.min[2] + grip;
    let orient = job.jaw_orient();
    let (c, a) = (orient.clamp_axis(), orient.along_axis());
    let cell = cell_for(&sb);
    if let Some(Carried::Block { .. }) = job.carried.as_deref() {
        let hm = Heightmap3::of_job(job, &sb, cell);
        let bot = job
            .carried
            .as_ref()
            .map(|c| c.bottoms(&hm))
            .unwrap_or_default();
        // (each face's row of cells: a Y face's along X, an X face's along Y)
        let (n_along, n_across) = if c == 1 {
            (hm.nx, hm.ny)
        } else {
            (hm.ny, hm.nx)
        };
        for (k, face) in [(0, sb.min[c]), (n_across - 1, sb.max[c])] {
            let held = (0..n_along)
                .filter(|&i| {
                    let cell_at = if c == 1 { k * hm.nx + i } else { i * hm.nx + k };
                    bot[cell_at] <= sb.min[2] + 0.25 * grip && hm.z[cell_at] >= jaw_top - 0.05
                })
                .count();
            let share = held as f64 / n_along as f64;
            if share < MIN_TOUCH {
                out.push((
                    first.clone(),
                    format!(
                        "the jaws touch the carried stock's face at {}{face:.3} along only {:.0}% of it (the setup before cut it away there): turn it so they grip whole faces, or face them first",
                        orient.clamp_letter(),
                        100.0 * share
                    ),
                ));
            }
        }
    }
    for tp in tps {
        let mut tool = None;
        let mut op = String::new();
        let mut seen = std::collections::HashSet::new();
        let mut through: Option<String> = None;
        for m in &tp.moves {
            match m {
                Move::ToolChange { tool: t, .. } => tool = Some(*t),
                Move::Operation { kind, id, .. } => op = format!("{kind} (#{})", id + 1),
                Move::Line3 { x, y, z, .. } => {
                    let r = tool
                        .and_then(|t| job.tool(t))
                        .and_then(|d| cutter_for(0, d.shape).ok())
                        .map_or(0.0, |c| c.radius());
                    let p = [*x, *y];
                    if p[a] + r < sb.min[a] || p[a] - r > sb.max[a] {
                        continue;
                    }
                    let inside = p[c] - r >= sb.min[c] - 1e-6 && p[c] + r <= sb.max[c] + 1e-6;
                    let near = p[c] - r < sb.min[c] + FACE_KEEP || p[c] + r > sb.max[c] - FACE_KEEP;
                    if *z < jaw_top - 1e-6 && inside && near && seen.insert(op.clone()) {
                        out.push((
                            tp.name.clone(),
                            format!("{op} cuts within {FACE_KEEP} mm of a gripped face below the jaws' top (Z{jaw_top:.3}), at X{x:.3} Y{y:.3} Z{z:.3}: it thins what they hold"),
                        ));
                    }
                    let in_y = p[c] > sb.min[c] - r && p[c] < sb.max[c] + r;
                    if through.is_none() && in_y && *z <= sb.min[2] + 0.05 {
                        through = Some(op.clone());
                    }
                }
                _ => {}
            }
        }
        if through.is_none() {
            continue;
        }
        // (cut through somewhere) the stock as this program leaves it, from the setup's start
        let mut hm = Heightmap3::of_job(job, &sb, cell);
        let bot = match job.carried.as_deref() {
            Some(c) => c.bottoms(&hm),
            None => vec![sb.min[2]; hm.nx * hm.ny],
        };
        let cutter = |n: u32| job.tool(n).and_then(|d| cutter_for(n, d.shape).ok());
        for t in tps {
            simulate3(&mut hm, t, &cutter, (0.5 * cell).min(0.1));
            if t.name == tp.name {
                break;
            }
        }
        let loose = loose_area(&hm, &bot, c);
        if loose > LOOSE_AREA {
            out.push((
                tp.name.clone(),
                format!(
                    "{} cuts right through and leaves {loose:.0} mm2 of the stock free of what the jaws hold (the part loose): leave tabs, or stop short of the bottom",
                    through.unwrap_or_default()
                ),
            ));
        }
    }
    out
}

/// The check's cell (mm): 0.25, coarser for a large block (at most about 2 million cells).
fn cell_for(sb: &StockBox) -> f64 {
    let area = (sb.max[0] - sb.min[0]) * (sb.max[1] - sb.min[1]);
    (area / 2.0e6).sqrt().max(0.25)
}

/// The material (cells standing above their bottom) not joined, side by side, to the rows at
/// the block's faces on the clamping axis `clamp` (1: the Y faces, 0: the X faces) where the
/// jaws hold it: its area seen from above (mm2).
pub fn loose_area(hm: &Heightmap3, bot: &[f64], clamp: usize) -> f64 {
    let (nx, ny) = (hm.nx, hm.ny);
    let solid = |c: usize| hm.z[c] > bot[c] + 0.01;
    let mut reached = vec![false; nx * ny];
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..nx {
        for j in 0..ny {
            let held_face = if clamp == 1 {
                j == 0 || j == ny - 1
            } else {
                i == 0 || i == nx - 1
            };
            if !held_face {
                continue;
            }
            let c = j * nx + i;
            if solid(c) && !reached[c] {
                reached[c] = true;
                stack.push(c);
            }
        }
    }
    while let Some(c) = stack.pop() {
        let (i, j) = (c % nx, c / nx);
        let mut go = |n: usize| {
            if solid(n) && !reached[n] {
                reached[n] = true;
                stack.push(n);
            }
        };
        if i > 0 {
            go(c - 1);
        }
        if i + 1 < nx {
            go(c + 1);
        }
        if j > 0 {
            go(c - nx);
        }
        if j + 1 < ny {
            go(c + nx);
        }
    }
    let n = (0..nx * ny).filter(|&c| solid(c) && !reached[c]).count();
    n as f64 * hm.cell * hm.cell
}
