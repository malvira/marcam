//! Outline (Kiri:Moto's 3-axis Outline, plan item K1): the part's walls profiled with the side
//! of the mill at every step-down, nothing picked. At each level the tool may stand wherever
//! the drop-cutter says it rests no higher than that level: everything of the part above it,
//! seen from above and grown by the tool (Kiri's "shadow" of the slices above, with the tool's
//! own shape), so a wall that leans out going down (a draft, a foot fillet) is followed level by
//! level and never undercut. The edge of that region is cut: round the outside, round the holes
//! and pockets, or both; through-holes and pockets can be left out; extra passes further out
//! (a wide cut-out, for deep slots); in down a ramp along the loop; tabs at the bottom.

use super::three_axis::{
    descent_feed, enter, leave, levels, material_top, ramp_along, ramp_down, DropCutter3, LEVEL_TOL,
};
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::job::{Outline, StockBox};
use crate::sim3::Heightmap3;
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// No part under a grid point (the drop-cutter's floor, asked so low that nothing is lower).
pub(super) const NO_PART: f64 = -1.0e9;

/// The tool is in the part at a level where it would rest more than this above it (mm).
const FLOOR_TOL: f64 = 1e-3;

/// One time round some loops: the tip's height, the height before, and each pass's loops.
type Round = (f64, f64, Vec<Vec<Vec<[f64; 2]>>>);

/// At most this many grid points (as the waterline's).
pub const OUTLINE_MAX_POINTS: usize = 4_000_000;

/// The height the tool rests at over each point of a grid round the part.
#[derive(Clone)]
pub(super) struct Grid {
    pub(super) x0: f64,
    pub(super) y0: f64,
    pub(super) h: f64,
    pub(super) nx: usize,
    pub(super) ny: usize,
    /// Where the tool rests (plus the floor's stock to leave), or [`NO_PART`].
    pub(super) v: Vec<f64>,
}

impl Grid {
    fn x(&self, i: usize) -> f64 {
        self.x0 + self.h * i as f64
    }
    fn y(&self, j: usize) -> f64 {
        self.y0 + self.h * j as f64
    }
    fn at(&self, i: usize, j: usize) -> f64 {
        self.v[j * self.nx + i]
    }
}

/// What the operation has cut so far: over each grid point the lowest the tool's cutting
/// surface has come (the material's top where it has not been). A loop a level down is not
/// where the one above it was (a draft, a fillet: a little further out), so the tool coming
/// straight down over it would catch the sliver between them; it comes down where it has room.
struct Cleared {
    x0: f64,
    y0: f64,
    h: f64,
    nx: usize,
    ny: usize,
    z: Vec<f64>,
    tool: Cutter,
    /// The loops cut, each with its tip's height.
    paths: Vec<(Vec<[f64; 2]>, f64)>,
}

impl Cleared {
    fn new(g: &Grid, top: f64, tool: Cutter) -> Self {
        Cleared {
            x0: g.x0,
            y0: g.y0,
            h: g.h,
            nx: g.nx,
            ny: g.ny,
            z: vec![top; g.nx * g.ny],
            tool,
            paths: Vec::new(),
        }
    }

    /// The grid points within `reach` of `p`, with their distance from it.
    fn round(&self, p: [f64; 2], reach: f64, mut f: impl FnMut(usize, f64)) {
        let lo = |v: f64, o: f64, n: usize| {
            (((v - reach - o) / self.h).floor().max(0.0) as usize).min(n)
        };
        let hi = |v: f64, o: f64, n: usize| {
            (((v + reach - o) / self.h).ceil().max(0.0) as usize).min(n.saturating_sub(1))
        };
        for j in lo(p[1], self.y0, self.ny)..=hi(p[1], self.y0, self.ny) {
            for i in lo(p[0], self.x0, self.nx)..=hi(p[0], self.x0, self.nx) {
                let (x, y) = (self.x0 + self.h * i as f64, self.y0 + self.h * j as f64);
                let dd = (x - p[0]).dhypot(y - p[1]);
                if dd <= reach {
                    f(j * self.nx + i, dd);
                }
            }
        }
    }

    /// The highest the `block`, less what is cleared, stands within `reach` of the loop `lp`.
    fn stands(&self, block: &Heightmap3, lp: &[[f64; 2]], reach: f64) -> f64 {
        let mut best = f64::NEG_INFINITY;
        for (i, &a) in lp.iter().enumerate() {
            let c = lp[(i + 1) % lp.len()];
            let k = ((c[0] - a[0]).dhypot(c[1] - a[1]) / block.cell.max(self.h))
                .ceil()
                .max(1.0) as usize;
            for t in 0..k {
                let f = t as f64 / k as f64;
                let p = [a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f];
                self.round(p, reach, |q, _| {
                    if self.z[q] > best {
                        let x = self.x0 + self.h * (q % self.nx) as f64;
                        let y = self.y0 + self.h * (q / self.nx) as f64;
                        let (i, j) = ((x - block.x0) / block.cell, (y - block.y0) / block.cell);
                        if i >= 0.0
                            && j >= 0.0
                            && (i as usize) < block.nx
                            && (j as usize) < block.ny
                        {
                            best = best
                                .max(block.z[j as usize * block.nx + i as usize].min(self.z[q]));
                        }
                    }
                });
            }
        }
        best
    }

    /// The tool round the closed loop `lp` with its tip at `z`.
    fn cut(&mut self, lp: &[[f64; 2]], z: f64) {
        self.paths.push((lp.to_vec(), z));
        let rt = self.tool.radius();
        let n = lp.len();
        let mut z_new = std::mem::take(&mut self.z);
        for i in 0..n {
            let (a, c) = (lp[i], lp[(i + 1) % n]);
            let l = (c[0] - a[0]).dhypot(c[1] - a[1]);
            let k = (l / (0.5 * self.h)).ceil().max(1.0) as usize;
            for t in 0..k {
                let f = t as f64 / k as f64;
                let p = [a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f];
                self.round(p, rt, |q, dd| {
                    let at = z + self.tool.height(dd);
                    if at < z_new[q] {
                        z_new[q] = at;
                    }
                });
            }
        }
        self.z = z_new;
    }

    /// The lowest the tool's tip may come straight down to over `p` without touching what is
    /// left (a cell's width to spare).
    fn need(&self, p: [f64; 2]) -> f64 {
        let rt = self.tool.radius();
        let mut need = f64::NEG_INFINITY;
        self.round(p, rt + self.h, |q, dd| {
            need = need.max(self.z[q] - self.tool.height((dd - self.h).clamp(0.0, rt)));
        });
        need
    }

    /// The nearest point to `p`, no further than `within`, of a loop the tool went round with
    /// its tip no higher than `z`: where it can come straight down to there.
    fn room_near(&self, p: [f64; 2], z: f64, within: f64) -> Option<[f64; 2]> {
        let mut best: Option<([f64; 2], f64)> = None;
        for (lp, zl) in &self.paths {
            if *zl > z + 1e-6 {
                continue;
            }
            let n = lp.len();
            for i in 0..n {
                let (a, c) = (lp[i], lp[(i + 1) % n]);
                let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
                let ll = ex * ex + ey * ey;
                let t = if ll > 0.0 {
                    (((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / ll).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let q = [a[0] + ex * t, a[1] + ey * t];
                let dd = (q[0] - p[0]).dhypot(q[1] - p[1]);
                if dd <= within && best.is_none_or(|(_, b)| dd < b) {
                    best = Some((q, dd));
                }
            }
        }
        best.map(|(q, _)| q)
    }
}

/// One loop of a level: closed (its last point is not its first repeated), the part on its
/// right going round it (climbing).
#[derive(Clone, Debug)]
pub struct Loop {
    pub pts: Vec<[f64; 2]>,
    /// Round the outside of the part (not inside any other loop).
    pub outside: bool,
    /// Round a hole with nothing of the part under it anywhere inside (a through-hole).
    pub through: bool,
}

fn area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn inside(p: &[[f64; 2]], q: [f64; 2]) -> bool {
    let n = p.len();
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (p[i], p[j]);
        if (a[1] > q[1]) != (b[1] > q[1])
            && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
        j = i;
    }
    c
}

/// The level's loops on `v` (the tool's rest heights; `exact`, when given, finds each edge
/// crossing on the part to well under a micron): marching squares on "the tool stands higher
/// than `z`", each loop with the part (higher) on its right, classified.
pub(super) fn level_loops(
    g: &Grid,
    v: &[f64],
    z: f64,
    exact: Option<&dyn Fn([f64; 2]) -> f64>,
) -> Vec<Loop> {
    // (a level at a floor's own height, the part's bottom always: the floor's edge, a fillet
    // meeting it flat, is where the tool stands a hair above it; on the level itself it would
    // follow rounding noise)
    let z = z + FLOOR_TOL;
    let (nx, ny, h) = (g.nx, g.ny, g.h);
    let at = |i: usize, j: usize| v[j * nx + i];
    let up = |i: usize, j: usize| at(i, j) > z;
    let mut known = std::collections::HashMap::<usize, [f64; 2]>::new();
    let mut edge_point = |e: usize| -> [f64; 2] {
        if let Some(&p) = known.get(&e) {
            return p;
        }
        let (k, dir) = (e / 2, e % 2);
        let (i, j) = (k % nx, k / nx);
        let (i2, j2) = if dir == 0 { (i + 1, j) } else { (i, j + 1) };
        let (a, b) = (at(i, j), at(i2, j2));
        let pa = [g.x(i), g.y(j)];
        let pb = [g.x(i2), g.y(j2)];
        let mix = |t: f64| [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
        let t = if (b - a).abs() < 1e-12 {
            0.5
        } else {
            ((z - a) / (b - a)).clamp(0.0, 1.0)
        };
        let p = match exact {
            // (between a point the tool stands above the level at and one it doesn't: halved
            // to under a micron, on the part itself, not the straight line between the two)
            Some(f) => {
                let (mut lo, mut hi): (f64, f64) = if a > z { (0.0, 1.0) } else { (1.0, 0.0) };
                let mut m = t;
                while (hi - lo).abs() * h > 2e-4 {
                    if f(mix(m)) > z {
                        lo = m;
                    } else {
                        hi = m;
                    }
                    m = 0.5 * (lo + hi);
                }
                mix(hi)
            }
            None => mix(t),
        };
        known.insert(e, p);
        p
    };
    // per cell, oriented segments (edge to edge) with the part (above the level) on the right
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let u = [up(i, j), up(i + 1, j), up(i + 1, j + 1), up(i, j + 1)];
            if u.iter().all(|&x| x) || u.iter().all(|&x| !x) {
                continue;
            }
            let k = j * nx + i;
            // the cell's edges: bottom, right, top, left (between corners 0-1, 1-2, 2-3, 3-0)
            let edges = [2 * k, 2 * (k + 1) + 1, 2 * (k + nx), 2 * k + 1];
            let cross: Vec<usize> = (0..4).filter(|&e| u[e] != u[(e + 1) % 4]).collect();
            let pairs: Vec<(usize, usize)> = if cross.len() == 2 {
                vec![(cross[0], cross[1])]
            } else {
                // a saddle: the middle decides which corners join
                let mid = c.iter().sum::<f64>() / 4.0 > z;
                if mid == u[0] {
                    vec![(0, 1), (2, 3)]
                } else {
                    vec![(0, 3), (1, 2)]
                }
            };
            for (ea, eb) in pairs {
                // the corner at edge ea's counter-clockwise end is on the right going from ea to
                // eb: up, the segment goes that way. (Told by the crossing points' geometry, a
                // level a hair from a grid row put them on the corners and the sign flipped by
                // rounding: loops broke into pieces, closed by chords 0.2 mm into the part.)
                segs.push(if u[(ea + 1) % 4] {
                    (edges[ea], edges[eb])
                } else {
                    (edges[eb], edges[ea])
                });
            }
        }
    }
    // chained into closed loops (the grid reaches past the part: every loop closes)
    let by_start: std::collections::HashMap<usize, usize> =
        segs.iter().enumerate().map(|(k, s)| (s.0, k)).collect();
    let mut used = vec![false; segs.len()];
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    for k0 in 0..segs.len() {
        if used[k0] {
            continue;
        }
        let mut pts = Vec::new();
        let mut k = k0;
        loop {
            used[k] = true;
            pts.push(edge_point(segs[k].0));
            match by_start.get(&segs[k].1) {
                Some(&n) if !used[n] => k = n,
                _ => break,
            }
        }
        // (simplified as a closed loop: its first point again at the end, then off)
        pts.push(pts[0]);
        let mut pts = crate::offset::simplify(&pts, 0.002);
        pts.pop();
        if pts.len() >= 3 && area(&pts).abs() > 1e-6 {
            loops.push(pts);
        }
    }
    // outside: going round the part clockwise (it on the right), inside no other loop;
    // through: round a hole (counter-clockwise) with a grid point inside it that has no part
    let mut out = Vec::with_capacity(loops.len());
    for (k, p) in loops.iter().enumerate() {
        let hole = area(p) > 0.0;
        let nested = loops
            .iter()
            .enumerate()
            .any(|(m, o)| m != k && inside(o, p[0]));
        // (most of what is free inside it has nothing of the part under it: a pocket with a
        // small through-hole in its floor is still a pocket)
        let through = hole && {
            let (lo, hi) = p.iter().fold(
                ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
                |(l, hh), q| {
                    (
                        [l[0].min(q[0]), l[1].min(q[1])],
                        [hh[0].max(q[0]), hh[1].max(q[1])],
                    )
                },
            );
            let ix = |x: f64| (((x - g.x0) / h).max(0.0) as usize).min(nx - 1);
            let jy = |y: f64| (((y - g.y0) / h).max(0.0) as usize).min(ny - 1);
            let (mut free, mut none) = (0usize, 0usize);
            for j in jy(lo[1])..=jy(hi[1]) {
                for i in ix(lo[0])..=ix(hi[0]) {
                    if g.at(i, j) <= z && inside(p, [g.x(i), g.y(j)]) {
                        free += 1;
                        if g.at(i, j) <= NO_PART * 0.5 {
                            none += 1;
                        }
                    }
                }
            }
            // (a hole smaller than the grid: through when the part has nothing at its middle)
            if free == 0 {
                let m = p.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0], a[1] + q[1]]);
                let m = [m[0] / p.len() as f64, m[1] / p.len() as f64];
                g.at(ix(m[0]), jy(m[1])) <= NO_PART * 0.5
            } else {
                2 * none > free
            }
        };
        out.push(Loop {
            pts: p.clone(),
            outside: !hole && !nested,
            through,
        });
    }
    out
}

/// Whether the operation keeps a loop.
fn keep(op: &Outline, l: &Loop) -> bool {
    let side_ok = match op.side.as_str() {
        "outside" => l.outside,
        "inside" => !l.outside,
        _ => true,
    };
    let hole = !l.outside && area(&l.pts) > 0.0;
    side_ok && !(op.omit_through && l.through) && !(op.omit_pockets && hole && !l.through)
}

/// Spans (arc length from the loop's first point) of the tabs whose centres are near it.
pub(crate) fn tab_spans(
    path: &[[f64; 2]],
    centres: &[[f64; 2]],
    len: f64,
    near: f64,
) -> Vec<(f64, f64)> {
    let n = path.len();
    let total: f64 = (0..n)
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % n]);
            (b[0] - a[0]).dhypot(b[1] - a[1])
        })
        .sum();
    let mut out = Vec::new();
    for &c in centres {
        // (the arc length to the loop's point nearest the tab, and how near it is)
        let (mut best, mut at, mut s) = (f64::INFINITY, 0.0, 0.0);
        for i in 0..n {
            let (a, b) = (path[i], path[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((c[0] - a[0]) * dx + (c[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (a[0] + dx * t - c[0]).dhypot(a[1] + dy * t - c[1]);
            if d < best {
                best = d;
                at = s + t * l2.sqrt();
            }
            s += l2.sqrt();
        }
        if best > near || len >= total * 0.8 {
            continue;
        }
        let (a, e) = (at - len / 2.0, at + len / 2.0);
        if a < 0.0 {
            out.push((a + total, total));
            out.push((0.0, e));
        } else if e > total {
            out.push((a, total));
            out.push((0.0, e - total));
        } else {
            out.push((a, e));
        }
    }
    out
}

/// Plan an outline. `dc`: the drop-cutter of the part with the operation's tool (grown by the
/// walls' stock to leave); `r` the tool's radius; `part` the part's bounds. `over`: how high the
/// stock stands where it cuts, when that is above its top, and that stock: each loop that comes
/// down through it goes round at every step from there first (the part's walls above its top, which
/// a top set lower leaves out, are not traced).
#[allow(clippy::too_many_arguments)]
pub fn outline(
    b: &mut Builder,
    dc: &DropCutter3,
    r: f64,
    part: ([f64; 3], [f64; 3]),
    stock: &StockBox,
    safe: f64,
    tool: &Cutter,
    op: &Outline,
    over: Option<(f64, &Heightmap3)>,
) -> Result<(), String> {
    if op.step_down <= 0.0 {
        return Err("outline: the step down must be more than 0".into());
    }
    let d = 2.0 * r;
    let h = if op.sample > 0.0 {
        op.sample
    } else {
        (0.05 * d).clamp(0.02, 0.2)
    };
    let wide_so = if op.wide_stepover > 0.0 {
        op.wide_stepover
    } else {
        0.5 * d
    };
    let wide_out = op.wide as f64 * wide_so;
    // the grid: round the part, past where the outermost pass goes
    let pad = r + wide_out + 3.0 * h + 1.0;
    let (lo, hi) = part;
    let (x0, y0) = (lo[0] - pad, lo[1] - pad);
    let nx = ((hi[0] + pad - x0) / h).ceil() as usize + 1;
    let ny = ((hi[1] + pad - y0) / h).ceil() as usize + 1;
    if nx * ny > OUTLINE_MAX_POINTS {
        return Err(format!(
            "outline: a {h} mm sample over {:.0} x {:.0} mm is {} points (at most {OUTLINE_MAX_POINTS}): sample coarser",
            hi[0] - lo[0] + 2.0 * pad,
            hi[1] - lo[1] + 2.0 * pad,
            nx * ny
        ));
    }
    let leave_z = op.leave_z;
    let rest = |x: f64, y: f64| {
        let z = dc.z_at(x, y, NO_PART);
        if z <= NO_PART * 0.5 {
            NO_PART
        } else {
            z + leave_z
        }
    };
    // (asked ahead on every core, row by row)
    let rows: Vec<usize> = (0..ny).collect();
    let ahead = crate::prefetch::ahead(&rows, |&j| {
        for i in 0..nx {
            let _ = dc.z_at(x0 + h * i as f64, y0 + h * j as f64, NO_PART);
        }
    });
    let v: Vec<f64> = crate::prefetch::using(ahead, || {
        let mut v = vec![NO_PART; nx * ny];
        for j in 0..ny {
            if crate::budget::over() {
                break;
            }
            for i in 0..nx {
                v[j * nx + i] = rest(x0 + h * i as f64, y0 + h * j as f64);
            }
        }
        v
    });
    if crate::budget::over() {
        return Ok(());
    }
    let g = Grid {
        x0,
        y0,
        h,
        nx,
        ny,
        v,
    };
    // the levels: from the stock's top (or what the operations before left) down to the part's
    // bottom (plus the floor's stock to leave), or as set
    let top = op.top.unwrap_or(stock.max[2]).min(stock.max[2]);
    let bottom = op.bottom.unwrap_or(lo[2]) + leave_z;
    if bottom >= top - 1e-9 {
        return Err(format!(
            "outline: the bottom (Z{bottom:.3}) is not below the top (Z{top:.3})"
        ));
    }
    let tab_top = bottom + op.tab_height;
    let mut zs = levels(material_top(top), bottom, op.step_down);
    let tabs_any = op.tabs > 0 || !op.tab_points.is_empty();
    if tabs_any && tab_top < top && !zs.iter().any(|z| (z - tab_top).abs() < LEVEL_TOL) {
        // a level at the tabs' top, so the cut above them is a whole one
        zs.push(tab_top);
        zs.sort_by(|a, b| b.total_cmp(a));
    }
    let (over, block) = match over {
        Some((o, hm)) if o > top => (o, Some(hm)),
        _ => (top, None),
    };
    let exact = |p: [f64; 2]| rest(p[0], p[1]);
    // the wide cut-out's passes: the rest heights grown by each pass's distance out
    let grown: Vec<Vec<f64>> = (1..=op.wide)
        .map(|k| disk_grow(&g, k as f64 * wide_so))
        .collect();
    // the tabs: evenly round each outside loop at the bottom, where they hold the part (or, with
    // none of its own, the setup's)
    let mut centres: Vec<[f64; 2]> = Vec::new();
    if op.tabs > 0 {
        for l in level_loops(&g, &g.v, bottom, Some(&exact)) {
            if l.outside && keep(op, &l) {
                centres.extend(even_round(&l.pts, op.tabs));
            }
        }
    } else {
        centres = op.tab_points.clone();
    }
    let climb = op.direction.as_deref() != Some("conventional");
    b.comment(if centres.is_empty() {
        "--- outline ---"
    } else {
        "--- outline (with tabs) ---"
    });
    let mut last: Option<[f64; 2]> = None;
    let mut cut_any = false;
    let mut z_above = top;
    let mut cleared = Cleared::new(&g, material_top(over), *tool);
    for &z in &zs {
        if crate::budget::over() {
            break;
        }
        // the wide cut-out's passes first, the farthest out first, then the outline itself
        let mut passes: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
        for gv in grown.iter().rev() {
            let ls: Vec<Vec<[f64; 2]>> = level_loops(&g, gv, z, None)
                .into_iter()
                .filter(|l| keep(op, l))
                .map(|l| l.pts)
                .collect();
            passes.push(ls);
        }
        passes.push(
            level_loops(&g, &g.v, z, Some(&exact))
                .into_iter()
                .filter(|l| keep(op, l))
                .map(|l| l.pts)
                .collect(),
        );
        // (each round: its tip, what the one before left, its passes)
        let mut rounds = Vec::new();
        if let Some(hm) = block {
            // (over the tabs a loop above left the stock as high as they are)
            let tabbed = !centres.is_empty() && z_above < tab_top;
            let left = if tabbed { top.max(tab_top) } else { top };
            rounds = down_through(hm, &cleared, &passes, r, left, z_above, op.step_down);
        }
        rounds.push((z, z_above, passes));
        for (z, from_z, passes) in rounds {
            let tabbed = !centres.is_empty() && z < tab_top - 1e-9;
            for mut runs in passes {
                // nearest first
                while !runs.is_empty() {
                    let from = last.unwrap_or(runs[0][0]);
                    let (k, s) = (0..runs.len())
                        .map(|k| {
                            let (s, dd) = runs[k]
                                .iter()
                                .enumerate()
                                .map(|(s, p)| (s, (p[0] - from[0]).dhypot(p[1] - from[1])))
                                .min_by(|a, c| a.1.total_cmp(&c.1))
                                .unwrap();
                            (k, s, dd)
                        })
                        .min_by(|a, c| a.2.total_cmp(&c.2))
                        .map(|(k, s, _)| (k, s))
                        .unwrap();
                    let mut lp = runs.swap_remove(k);
                    if !climb {
                        lp.reverse();
                    }
                    let mut s = if climb { s } else { lp.len() - 1 - s };
                    if tabbed {
                        // (down where no tab is: the point farthest from them)
                        s = (0..lp.len())
                            .max_by(|&a, &c| {
                                let far = |p: [f64; 2]| {
                                    centres
                                        .iter()
                                        .map(|q| (q[0] - p[0]).dhypot(q[1] - p[1]))
                                        .fold(f64::INFINITY, f64::min)
                                };
                                far(lp[a]).total_cmp(&far(lp[c]))
                            })
                            .unwrap_or(0);
                    }
                    lp.rotate_left(s);
                    let spans = if tabbed {
                        tab_spans(&lp, &centres, op.tab_width + d, r + wide_out + d)
                    } else {
                        Vec::new()
                    };
                    cut_loop(
                        b,
                        safe,
                        &mut cleared,
                        &lp,
                        z,
                        from_z.max(z),
                        tab_top,
                        &spans,
                        op,
                    );
                    cut_any = true;
                    last = Some(lp[0]);
                }
            }
        }
        z_above = z;
    }
    if !cut_any && !crate::budget::over() {
        b.warnings.push(
            "outline: nothing to cut (no wall of the part on the side asked, between its top and bottom)"
                .to_string(),
        );
    }
    Ok(())
}

/// The loops of a level's `passes` that come down through stock standing above the operation's
/// `top` (`block`, less what it has `cleared`), at each step from there down to `z_above`, the
/// level before: each round's tip, what the one before left, and its loops in their passes. A
/// loop where a level above went round is not one (a draft moves it out a little): the stock
/// is under the middle of the tool.
fn down_through(
    block: &Heightmap3,
    cleared: &Cleared,
    passes: &[Vec<Vec<[f64; 2]>>],
    r: f64,
    top: f64,
    z_above: f64,
    step: f64,
) -> Vec<Round> {
    let first = cleared.paths.is_empty();
    let above = top.max(z_above) + 0.01;
    // (what a round tool leaves beside its path is not stock over it)
    let cusp = cleared.tool.height(0.5 * r);
    let stands: Vec<Vec<f64>> = (passes.iter())
        .map(|ls| {
            ls.iter()
                .map(|lp| {
                    let all = cleared.stands(block, lp, r - block.cell);
                    let under =
                        all > above && (first || cleared.stands(block, lp, 0.5 * r) > above + cusp);
                    if under {
                        all
                    } else {
                        f64::NEG_INFINITY
                    }
                })
                .collect()
        })
        .collect();
    let from = (stands.iter().flatten()).fold(f64::NEG_INFINITY, |a, &z| a.max(z));
    if from <= above {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut last = from;
    for z in levels(from, z_above, step) {
        let at = (passes.iter().zip(&stands))
            .map(|(ls, s)| {
                (ls.iter().zip(s))
                    .filter(|(_, &s)| s > z + 1e-9)
                    .map(|(l, _)| l.clone())
                    .collect()
            })
            .collect();
        out.push((z, last, at));
        last = z;
    }
    out
}

/// `n` points evenly round a closed loop (by length), each in the middle of its share.
fn even_round(pts: &[[f64; 2]], n: u32) -> Vec<[f64; 2]> {
    let m = pts.len();
    if m < 2 || n == 0 {
        return Vec::new();
    }
    let len = |i: usize| {
        let (a, c) = (pts[i], pts[(i + 1) % m]);
        (c[0] - a[0]).dhypot(c[1] - a[1])
    };
    let total: f64 = (0..m).map(len).sum();
    let mut out = Vec::new();
    for t in 0..n {
        let mut want = total * (t as f64 + 0.5) / n as f64;
        for i in 0..m {
            let li = len(i);
            if want <= li || i + 1 == m {
                let (a, c) = (pts[i], pts[(i + 1) % m]);
                let f = if li > 0.0 { (want / li).min(1.0) } else { 0.0 };
                out.push([a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f]);
                break;
            }
            want -= li;
        }
    }
    out
}

/// (Kiri:Moto set, K8) Where a setup's tabs go, on the part's outline at its bottom (where `dc`,
/// a thin tool's drop-cutter, rests on the part), traced on a grid `h` apart: each point of `at`
/// moved to the outline's nearest point (one more than `SNAP` mm from it dropped: a click on the
/// part's side lands on its wall, above the outline), then `count` evenly round it (each outside
/// loop its share by length).
pub fn tab_places(
    dc: &DropCutter3,
    part: ([f64; 3], [f64; 3]),
    count: u32,
    at: &[[f64; 2]],
    h: f64,
) -> Vec<[f64; 2]> {
    const SNAP: f64 = 10.0;
    if count == 0 && at.is_empty() {
        return Vec::new();
    }
    let (lo, hi) = part;
    let pad = 3.0 * h + 1.0;
    let (x0, y0) = (lo[0] - pad, lo[1] - pad);
    let nx = ((hi[0] + pad - x0) / h).ceil() as usize + 1;
    let ny = ((hi[1] + pad - y0) / h).ceil() as usize + 1;
    let rest = |x: f64, y: f64| {
        let z = dc.z_at(x, y, NO_PART);
        if z <= NO_PART * 0.5 {
            NO_PART
        } else {
            z
        }
    };
    let mut v = vec![NO_PART; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            v[j * nx + i] = rest(x0 + h * i as f64, y0 + h * j as f64);
        }
    }
    let g = Grid {
        x0,
        y0,
        h,
        nx,
        ny,
        v,
    };
    let exact = |p: [f64; 2]| rest(p[0], p[1]);
    let loops: Vec<Loop> = level_loops(&g, &g.v, lo[2], Some(&exact))
        .into_iter()
        .filter(|l| l.outside)
        .collect();
    let lengths: Vec<f64> = loops
        .iter()
        .map(|l| {
            let m = l.pts.len();
            (0..m)
                .map(|i| {
                    let (a, c) = (l.pts[i], l.pts[(i + 1) % m]);
                    (c[0] - a[0]).dhypot(c[1] - a[1])
                })
                .sum()
        })
        .collect();
    let total: f64 = lengths.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &q in at {
        let mut best = (f64::INFINITY, q);
        for l in &loops {
            let m = l.pts.len();
            for i in 0..m {
                let (a, c) = (l.pts[i], l.pts[(i + 1) % m]);
                let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                let u = if l2 > 0.0 {
                    (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let p = [a[0] + dx * u, a[1] + dy * u];
                let d = (p[0] - q[0]).dhypot(p[1] - q[1]);
                if d < best.0 {
                    best = (d, p);
                }
            }
        }
        if best.0 <= SNAP {
            out.push(best.1);
        }
    }
    if count == 0 {
        return out;
    }
    // (each loop its share, the longest first; at least one on each when there are enough)
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by(|&a, &b| lengths[b].total_cmp(&lengths[a]));
    let mut left = count;
    for (k, &i) in order.iter().enumerate() {
        let n = if k + 1 == order.len() {
            left
        } else {
            ((count as f64 * lengths[i] / total).round() as u32).min(left)
        };
        out.extend(even_round(&loops[i].pts, n));
        left -= n;
    }
    out
}

/// (K8, drawn in the app) [`tab_places`] with each tab's way along the part's side (unit) and
/// out from it (unit, away from the part): the outline's segment nearest the centre, and the
/// side of it where the part is not.
pub fn tab_frames(
    dc: &DropCutter3,
    part: ([f64; 3], [f64; 3]),
    count: u32,
    at: &[[f64; 2]],
    h: f64,
) -> Vec<([f64; 2], [f64; 2], [f64; 2])> {
    let pts = tab_places(dc, part, count, at, h);
    if pts.is_empty() {
        return Vec::new();
    }
    let lo = part.0;
    let pad = 3.0 * h + 1.0;
    let (x0, y0) = (lo[0] - pad, lo[1] - pad);
    let nx = ((part.1[0] + pad - x0) / h).ceil() as usize + 1;
    let ny = ((part.1[1] + pad - y0) / h).ceil() as usize + 1;
    let rest = |x: f64, y: f64| {
        let z = dc.z_at(x, y, NO_PART);
        if z <= NO_PART * 0.5 {
            NO_PART
        } else {
            z
        }
    };
    let mut v = vec![NO_PART; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            v[j * nx + i] = rest(x0 + h * i as f64, y0 + h * j as f64);
        }
    }
    let g = Grid {
        x0,
        y0,
        h,
        nx,
        ny,
        v,
    };
    let exact = |p: [f64; 2]| rest(p[0], p[1]);
    let loops: Vec<Loop> = level_loops(&g, &g.v, lo[2], Some(&exact))
        .into_iter()
        .filter(|l| l.outside)
        .collect();
    pts.into_iter()
        .map(|q| {
            let mut best = (f64::INFINITY, [1.0, 0.0]);
            for l in &loops {
                let m = l.pts.len();
                for i in 0..m {
                    let (a, c) = (l.pts[i], l.pts[(i + 1) % m]);
                    let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
                    let l2 = dx * dx + dy * dy;
                    if l2 <= 0.0 {
                        continue;
                    }
                    let u = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                    let d = (a[0] + dx * u - q[0]).dhypot(a[1] + dy * u - q[1]);
                    if d < best.0 {
                        let n = l2.sqrt();
                        best = (d, [dx / n, dy / n]);
                    }
                }
            }
            let t = best.1;
            // (out: the side where the tool rests below the part's bottom, a little way off)
            let mut n = [t[1], -t[0]];
            let off = (2.0 * h).max(0.5);
            if rest(q[0] + n[0] * off, q[1] + n[1] * off)
                > rest(q[0] - n[0] * off, q[1] - n[1] * off)
            {
                n = [-n[0], -n[1]];
            }
            (q, t, n)
        })
        .collect()
}

/// The grid's rest heights grown by `dist` (each point the highest within it): the part as if
/// that much wider, for a pass that far out.
fn disk_grow(g: &Grid, dist: f64) -> Vec<f64> {
    super::three_axis::disk_max(&g.v, g.nx, g.ny, g.h, dist)
}

/// Round one loop at `z` (from its first point, back to it), coming down from `z_from` along it
/// at the ramp angle (or plunging), over the tab spans at `tab_top`.
#[allow(clippy::too_many_arguments)]
fn cut_loop(
    b: &mut Builder,
    safe: f64,
    cleared: &mut Cleared,
    lp: &[[f64; 2]],
    z: f64,
    z_from: f64,
    tab_top: f64,
    spans: &[(f64, f64)],
    op: &Outline,
) {
    let n = lp.len();
    let gap = 0.5_f64.min(op.step_down);
    let mut start = z_from.max(z) + gap;
    // (closed: the first point again at the end)
    let mut closed = lp.to_vec();
    closed.push(lp[0]);
    // down where the tool has room: where it went round a loop above (the nearest point of
    // one, within a tool's width) and across to the loop's start at that height; else over the
    // start, as low as what is left there lets it
    let rt = cleared.tool.radius();
    let mut via = cleared.room_near(lp[0], start - gap, 2.0 * rt);
    if via.is_some_and(|q| (q[0] - lp[0][0]).dhypot(q[1] - lp[0][1]) < 1e-6) {
        via = None;
    } else if via.is_none() {
        start = start.max(cleared.need(lp[0]) + gap);
    }
    // (a ramp round a loop narrower than the tool's radius, a small hole, would wind down it
    // a hundred times: it plunges)
    let perimeter: f64 = (0..n)
        .map(|i| (closed[i + 1][0] - closed[i][0]).dhypot(closed[i + 1][1] - closed[i][1]))
        .sum();
    let ramp = op.ramp > 0.0 && spans.is_empty() && perimeter >= std::f64::consts::PI * rt;
    let (k, at) = if let Some(q) = via {
        b.rapid3(None, None, Some(safe));
        b.rapid3(Some(q[0]), Some(q[1]), None);
        b.rapid3(None, None, Some(start));
        b.line3(lp[0][0], lp[0][1], start, UP, op.feed);
        if ramp {
            ramp_down(b, &closed, 0, start, z, op.ramp, op.feed, op.plunge_feed)
        } else {
            b.line3(lp[0][0], lp[0][1], z, UP, op.plunge_feed);
            (0, lp[0])
        }
    } else if ramp {
        ramp_along(
            b,
            safe,
            &closed,
            0,
            start,
            z,
            op.ramp,
            op.feed,
            op.plunge_feed,
        )
    } else {
        enter(b, safe, lp[0][0], lp[0][1], start, z, op.plunge_feed);
        (0, lp[0])
    };
    if spans.is_empty() {
        // round from where it reached the depth, back to that point
        for i in 1..=n {
            let p = lp[(k + i) % n];
            b.line3(p[0], p[1], z, UP, op.feed);
        }
        b.line3(at[0], at[1], z, UP, op.feed);
    } else {
        let on_tab = |s: f64| spans.iter().any(|&(a, e)| s > a + 1e-9 && s < e - 1e-9);
        let mut s = 0.0;
        for i in 0..n {
            let (a, c) = (lp[i], lp[(i + 1) % n]);
            let l = (c[0] - a[0]).dhypot(c[1] - a[1]);
            if l < 1e-12 {
                continue;
            }
            let mut cuts: Vec<f64> = spans
                .iter()
                .flat_map(|&(t0, t1)| [t0, t1])
                .filter(|&t| t > s && t < s + l)
                .collect();
            cuts.sort_by(f64::total_cmp);
            cuts.push(s + l);
            let mut from = s;
            for t in cuts {
                let zz = if on_tab(0.5 * (from + t)) { tab_top } else { z };
                let fa = (from - s) / l;
                let pa = [a[0] + (c[0] - a[0]) * fa, a[1] + (c[1] - a[1]) * fa];
                let f = (t - s) / l;
                let p = [a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f];
                let cur = b.p3.map_or(z, |q| q[2]);
                if (cur - zz).abs() > 1e-9 {
                    let fd = descent_feed(
                        [pa[0], pa[1], cur],
                        [pa[0], pa[1], zz],
                        op.feed,
                        op.plunge_feed,
                        0.0,
                    );
                    b.line3(pa[0], pa[1], zz, UP, if zz > cur { op.feed } else { fd });
                }
                b.line3(p[0], p[1], zz, UP, op.feed);
                from = t;
            }
            s += l;
        }
        b.line3(lp[0][0], lp[0][1], z, UP, op.plunge_feed);
    }
    // (over the tabs it stayed higher: the whole loop counted at their top)
    cleared.cut(lp, if spans.is_empty() { z } else { tab_top });
    leave(b, safe);
}
