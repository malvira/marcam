//! Stock and setup suggestions (survey item 35): for a part mesh, the smallest block it fits
//! turned to lie flat (rounded up to stock sizes), and which of the six directions a 3-axis setup
//! cuts from reach which of its faces, the fewest setups that reach them all (greedy set cover),
//! and what none reaches. Advice only: nothing is planned or changed.

use crate::det::Det;
use crate::mesh::{Mesh, Triangle};
use serde::{Deserialize, Serialize};

/// Plate thicknesses sold (mm): a block's height rounds up to the next.
pub const THICKNESSES: [f64; 16] = [
    3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 16.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0,
];
/// Widths and lengths round up to a multiple of this (mm).
pub const SIZE_STEP: f64 = 5.0;

/// A block for the part.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StockSuggestion {
    /// Degrees about X, then Y, then Z that lay the part as the block holds it (a setup's
    /// `carry.rotate` order).
    pub rotate: [f64; 3],
    /// The part's own box so turned (mm): X, Y, Z.
    pub part: [f64; 3],
    /// The block (mm): X, Y, Z, with `margin` round the part and rounded up to stock sizes.
    pub size: [f64; 3],
    /// The block's volume over the part's box's (1: no waste).
    pub waste: f64,
}

/// One setup: the direction it cuts from (the tool pointing along minus it) and what it
/// reaches that the ones before did not.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetupSuggestion {
    /// "+Z" (the top, as the part lies), "-Z", "+X", "-X", "+Y", "-Y".
    pub from: String,
    /// The area it adds (mm2) and the share of the part's it has reached by then.
    pub area: f64,
    pub covered: f64,
}

/// The setups, in order, and what none of the six directions reaches (mm2 and share).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetupsSuggestion {
    pub setups: Vec<SetupSuggestion>,
    pub unreached_area: f64,
    pub unreached: f64,
}

fn rot(t: &Triangle, r: [f64; 3]) -> Triangle {
    let m = crate::carry_mesh::rotation(r);
    [0, 1, 2].map(|k| crate::carry_mesh::apply(m, t[k]))
}

fn bounds(tris: &[Triangle]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in tris {
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}

fn round_up(v: f64, sizes: &[f64]) -> f64 {
    sizes
        .iter()
        .copied()
        .find(|&s| s >= v - 1e-9)
        .unwrap_or_else(|| (v / SIZE_STEP).ceil() * SIZE_STEP)
}

/// The smallest block for `mesh`: each of its six sides down (and each of its largest flat
/// faces), turned about Z every degree
/// (a quarter turn: past that the box repeats), the part's box with `margin` round it and
/// rounded up to stock sizes; the least volume, then the lowest, then its long side along X (as
/// a vise holds it).
pub fn suggest_stock(mesh: &Mesh, margin: f64) -> Option<StockSuggestion> {
    if mesh.triangles.is_empty() {
        return None;
    }
    let mut downs = vec![
        [0.0, 0.0],
        [180.0, 0.0],
        [90.0, 0.0],
        [-90.0, 0.0],
        [0.0, 90.0],
        [0.0, -90.0],
    ];
    // and each of its largest flat faces down (a part drawn turned: no side of it on an axis)
    for n in flat_normals(mesh, 6) {
        let d = down_for(n);
        if !downs
            .iter()
            .any(|q| (q[0] - d[0]).abs() < 0.5 && (q[1] - d[1]).abs() < 0.5)
        {
            downs.push(d);
        }
    }
    let mut best: Option<StockSuggestion> = None;
    for [rx, ry] in downs {
        for deg in 0..90 {
            let r = [rx, ry, deg as f64];
            let tris: Vec<Triangle> = mesh.triangles.iter().map(|t| rot(t, r)).collect();
            let (lo, hi) = bounds(&tris);
            let part = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            let step = |v: f64| (v / SIZE_STEP).ceil() * SIZE_STEP;
            let size = [
                step(part[0] + 2.0 * margin),
                step(part[1] + 2.0 * margin),
                round_up(part[2] + margin, &THICKNESSES),
            ];
            let vol = size[0] * size[1] * size[2];
            let pv = (part[0] * part[1] * part[2]).max(1e-9);
            let s = StockSuggestion {
                rotate: r,
                part,
                size,
                waste: vol / pv,
            };
            let better = best.as_ref().is_none_or(|b| {
                let bv = b.size[0] * b.size[1] * b.size[2];
                let tie = (vol - bv).abs() <= 1e-6;
                vol < bv - 1e-6
                    || (tie && size[2] < b.size[2] - 1e-9)
                    || (tie
                        && (size[2] - b.size[2]).abs() <= 1e-9
                        && size[0] >= size[1]
                        && b.size[0] < b.size[1])
            });
            if better {
                best = Some(s);
            }
        }
    }
    best
}

/// The normals of the `n` largest flat areas of `mesh` (its triangles' unit normals, to a
/// hundredth, summed by area), the largest first.
fn flat_normals(mesh: &Mesh, n: usize) -> Vec<[f64; 3]> {
    let mut by: Vec<([i64; 3], f64, [f64; 3])> = Vec::new();
    for t in &mesh.triangles {
        let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let c = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        if l < 1e-12 {
            continue;
        }
        let u = [c[0] / l, c[1] / l, c[2] / l];
        let k = u.map(|v| (v * 100.0).round() as i64);
        match by.iter_mut().find(|b| b.0 == k) {
            Some(b) => b.1 += 0.5 * l,
            None => by.push((k, 0.5 * l, u)),
        }
    }
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    by.into_iter().take(n).map(|b| b.2).collect()
}

/// Degrees about X, then Y (whole degrees) that turn the direction `n` to point down (-Z).
fn down_for(n: [f64; 3]) -> [f64; 2] {
    let mut best = ([0.0, 0.0], f64::INFINITY);
    for a in -180..180 {
        for b in -90..=90 {
            let r = [a as f64, b as f64, 0.0];
            let m = crate::carry_mesh::rotation(r);
            let v = crate::carry_mesh::apply(m, n);
            let e = v[0] * v[0] + v[1] * v[1] + (v[2] + 1.0).powi(2);
            if e < best.1 {
                best = ([a as f64, b as f64], e);
            }
        }
    }
    best.0
}

/// Whether the ray from `p` along `d` meets any of `tris` (other than `skip`).
fn blocked(tris: &[Triangle], skip: usize, p: [f64; 3], d: [f64; 3]) -> bool {
    tris.iter().enumerate().any(|(k, t)| {
        if k == skip {
            return false;
        }
        // (the ray runs along an axis: a triangle whose box misses its line, or lies wholly
        // behind it, cannot meet it)
        for i in 0..3 {
            let (tl, th) = (
                t[0][i].min(t[1][i]).min(t[2][i]),
                t[0][i].max(t[1][i]).max(t[2][i]),
            );
            if d[i] == 0.0 {
                if p[i] < tl - 1e-9 || p[i] > th + 1e-9 {
                    return false;
                }
            } else if (d[i] > 0.0 && th < p[i]) || (d[i] < 0.0 && tl > p[i]) {
                return false;
            }
        }
        // Moller-Trumbore
        let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let h = [
            d[1] * e2[2] - d[2] * e2[1],
            d[2] * e2[0] - d[0] * e2[2],
            d[0] * e2[1] - d[1] * e2[0],
        ];
        let a = e1[0] * h[0] + e1[1] * h[1] + e1[2] * h[2];
        if a.abs() < 1e-12 {
            return false;
        }
        let f = 1.0 / a;
        let s = [p[0] - t[0][0], p[1] - t[0][1], p[2] - t[0][2]];
        let u = f * (s[0] * h[0] + s[1] * h[1] + s[2] * h[2]);
        if !(0.0..=1.0).contains(&u) {
            return false;
        }
        let q = [
            s[1] * e1[2] - s[2] * e1[1],
            s[2] * e1[0] - s[0] * e1[2],
            s[0] * e1[1] - s[1] * e1[0],
        ];
        let v = f * (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]);
        if v < 0.0 || u + v > 1.0 {
            return false;
        }
        f * (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) > 1e-6
    })
}

/// Which of the six directions reach each triangle of `mesh` (as it lies): a triangle facing
/// that way, or a wall along it (its normal at most 0.5 degrees past square), with nothing of
/// the part between it and the outside that way, and no deeper below the part's extent that way
/// than `reach` (the longest tool's flutes; 0: any depth). Then the fewest directions that reach
/// the most area, greedily.
pub fn suggest_setups(mesh: &Mesh, reach: f64) -> SetupsSuggestion {
    let names = ["+Z", "-Z", "+X", "-X", "+Y", "-Y"];
    let dirs: [[f64; 3]; 6] = [
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let tris = &mesh.triangles;
    let (lo, hi) = bounds(tris);
    let mut area = Vec::with_capacity(tris.len());
    let mut seen: Vec<[bool; 6]> = Vec::with_capacity(tris.len());
    // (faces it sees facing it, not edge on: what a setup is chosen by)
    let mut facing: Vec<[bool; 6]> = Vec::with_capacity(tris.len());
    let wall = 0.5f64.to_radians().dsin();
    for (k, t) in tris.iter().enumerate() {
        let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        area.push(0.5 * l);
        let mut s = [false; 6];
        let mut f = [false; 6];
        if l < 1e-12 {
            seen.push(s);
            facing.push(f);
            continue;
        }
        let n = [n[0] / l, n[1] / l, n[2] / l];
        let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        for (q, d) in dirs.iter().enumerate() {
            let dot = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
            if dot < -wall {
                continue;
            }
            // (how deep it is from the part's extent that way)
            let axis = q / 2;
            let depth = if d[axis] > 0.0 {
                hi[axis] - c[axis]
            } else {
                c[axis] - lo[axis]
            };
            if reach > 0.0 && depth > reach + 1e-9 {
                continue;
            }
            // (off the face a little, so it does not meet its neighbours at their edge)
            let p = [c[0] + n[0] * 1e-4, c[1] + n[1] * 1e-4, c[2] + n[2] * 1e-4];
            s[q] = !blocked(tris, k, p, *d);
            f[q] = s[q] && dot > wall;
        }
        seen.push(s);
        facing.push(f);
    }
    let total: f64 = area.iter().sum::<f64>().max(1e-12);
    let mut covered = vec![false; tris.len()];
    let mut out = Vec::new();
    let mut used = [false; 6];
    let mut have = 0.0;
    loop {
        // (the faces facing it first; those it sees edge on, a wall beside the tool, only to
        // choose between setups that face the same: from the side every top and bottom is edge
        // on and unblocked, yet no setup from the side cuts them)
        let gain = |q: usize| -> f64 {
            (0..tris.len())
                .filter(|&k| !covered[k] && seen[k][q])
                .map(|k| {
                    if facing[k][q] {
                        area[k]
                    } else {
                        1e-3 * area[k]
                    }
                })
                .sum()
        };
        let Some((q, g)) = (0..6)
            .filter(|&q| !used[q])
            .map(|q| (q, gain(q)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            break;
        };
        if g < 1e-6 * total {
            break;
        }
        used[q] = true;
        // (what it adds, all of it)
        let mut g = 0.0;
        for k in 0..tris.len() {
            if seen[k][q] && !covered[k] {
                covered[k] = true;
                g += area[k];
            }
        }
        have += g;
        out.push(SetupSuggestion {
            from: names[q].into(),
            area: g,
            covered: have / total,
        });
    }
    let unreached_area = total - have;
    SetupsSuggestion {
        setups: out,
        unreached_area: unreached_area.max(0.0),
        unreached: (unreached_area / total).max(0.0),
    }
}
