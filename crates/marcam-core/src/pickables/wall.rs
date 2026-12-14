//! Walls: a vertical wall that closes all the way round (Mar's Gridfinity bin, 2026-12-14: its outer
//! side walls between a chamfered foot and a stepped lip, and the walls inside its pocket, could
//! not be picked for a contour). The faces picked give the loop the tool traces (as Fusion's face
//! contours and Kiri:Moto's outline do): the wall's own outline, seen from above, with the part
//! inside it (an outer wall: the tool runs outside) or outside it (a wall inside a pocket: the
//! tool runs inside), cut with the side of the mill from above down to the wall's foot.
//!
//! A wall is made of whole face regions whose every triangle stands vertical, joined edge to edge
//! (round corners, or several flat sides meeting at sharp ones) into a band: every point of it
//! lies on the loop of its top edge, seen from above.

use super::{
    close, drop_collinear, key, length, loops, r2, round_um, signed_area, tri_area, unit_normal,
    Key, Pickable, Region, WALL,
};
use crate::det::Det;
use crate::mesh::Mesh;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// How far a wall's points may lie off its loop, seen from above (mm): faceting, a draft of a few
/// microns.
const ON_LOOP: f64 = 0.02;
/// The lowest wall worth tracing (mm).
const MIN_HEIGHT: f64 = 0.2;
/// How near the part's top and bottom an outer wall's ends may be for it to be the part's whole
/// side (mm): then it is the part's outline, cut out through, not a wall.
const FULL_HEIGHT: f64 = 0.05;

fn find(p: &mut [usize], mut i: usize) -> usize {
    while p[i] != i {
        p[i] = p[p[i]];
        i = p[i];
    }
    i
}

/// Distance from `q` to the closed polyline `l` (XY).
fn dist_to_loop(l: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let n = l.len();
    let mut best = f64::INFINITY;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        best = best.min((a[0] + dx * t - q[0]).dhypot(a[1] + dy * t - q[1]));
    }
    best
}

/// Whether `q` is inside the closed polyline `l` (even-odd).
pub(super) fn inside(l: &[[f64; 2]], q: [f64; 2]) -> bool {
    let n = l.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a[1] > q[1]) != (b[1] > q[1]) {
            let x = a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if q[0] < x {
                c = !c;
            }
        }
    }
    c
}

/// The closed vertical walls of the part (Z up).
pub(super) fn walls(
    mesh: &Mesh,
    regions: &[Region],
    of: &[usize],
    edge_tri: &HashMap<(Key, Key), usize>,
) -> Vec<Pickable> {
    let tris = &mesh.triangles;
    // (the part's height: an outer wall over all of it is its outline)
    let (zmin, zmax) = tris
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p[2]), b.max(p[2]))
        });
    let vertical = |r: &Region| r.area > 1e-6 && r.nz[0] > -WALL && r.nz[1] < WALL;
    let cand: Vec<bool> = regions.iter().map(vertical).collect();
    if !cand.iter().any(|&c| c) {
        return Vec::new();
    }
    // regions joined where they share an edge
    let mut parent: Vec<usize> = (0..regions.len()).collect();
    for (k, r) in regions.iter().enumerate() {
        if !cand[k] {
            continue;
        }
        for &i in &r.tris {
            let t = &tris[i];
            for e in 0..3 {
                let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
                if let Some(&j) = edge_tri.get(&(b, a)) {
                    let o = of[j];
                    if o != k && cand[o] {
                        let (x, y) = (find(&mut parent, k), find(&mut parent, o));
                        if x != y {
                            parent[x] = y;
                        }
                    }
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &c) in cand.iter().enumerate().take(regions.len()) {
        if c {
            let g = find(&mut parent, k);
            groups.entry(g).or_default().push(k);
        }
    }
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    for g in &mut groups {
        g.sort_unstable();
    }
    groups.sort();
    // where every vertex is (an edge's ends by their keys)
    let mut pos: HashMap<Key, [f64; 3]> = HashMap::new();
    let mut out = Vec::new();
    for g in groups {
        let set: HashSet<usize> = g.iter().copied().collect();
        let in_g = |i: usize| set.contains(&of[i]);
        let mut edges: Vec<(Key, Key)> = Vec::new();
        let (mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut area = 0.0;
        for &k in &g {
            area += regions[k].area;
            z0 = z0.min(regions[k].z[0]);
            z1 = z1.max(regions[k].z[1]);
            for &i in &regions[k].tris {
                let t = &tris[i];
                for e in 0..3 {
                    let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
                    pos.insert(a, t[e]);
                    let across = edge_tri.get(&(b, a)).copied();
                    if across.is_none_or(|j| !in_g(j)) {
                        edges.push((a, b));
                    }
                }
            }
        }
        if z1 - z0 < MIN_HEIGHT {
            continue;
        }
        // the top edge's loop: the highest of the band's boundary loops
        let lps = loops(&edges);
        let Some((top, top_keys)) = lps
            .iter()
            .map(|l| {
                let xy: Vec<[f64; 2]> = l.iter().map(|k| [pos[k][0], pos[k][1]]).collect();
                let zm = l.iter().map(|k| pos[k][2]).sum::<f64>() / l.len() as f64;
                (xy, zm, l)
            })
            .filter(|(xy, _, _)| signed_area(xy).abs() > 1e-3)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(xy, _, l)| (xy, l.clone()))
        else {
            continue;
        };
        let lp = drop_collinear(&top);
        if lp.len() < 3 {
            continue;
        }
        // a band: all of it on the loop, seen from above
        let band = g.iter().all(|&k| {
            regions[k].tris.iter().all(|&i| {
                tris[i]
                    .iter()
                    .all(|p| dist_to_loop(&lp, [p[0], p[1]]) <= ON_LOOP)
            })
        });
        if !band {
            continue;
        }
        // which side the part is on: the wall faces away from it
        let (mut out_w, mut tot) = (0.0, 0.0);
        for &k in &g {
            for &i in &regions[k].tris {
                let t = &tris[i];
                let a = tri_area(t);
                if a < 1e-9 {
                    continue;
                }
                let n = unit_normal(t);
                let l = n[0].dhypot(n[1]);
                if l < 0.5 {
                    continue;
                }
                let m = [
                    (t[0][0] + t[1][0] + t[2][0]) / 3.0 + 0.05 * n[0] / l,
                    (t[0][1] + t[1][1] + t[2][1]) / 3.0 + 0.05 * n[1] / l,
                ];
                tot += a;
                if !inside(&lp, m) {
                    out_w += a;
                }
            }
        }
        if tot <= 0.0 {
            continue;
        }
        let outer = out_w / tot > 0.5;
        // (2026-12-14, full-31's e2e: the oval grip block's side, clicked for its cut-out, picked as a
        // wall traced to its foot, the part not cut free) an outer wall that runs the part's whole
        // height is its outline: a click there picks the outline, cut out through. One that stops
        // below the part's top (Mar's Gridfinity bin, the base's band over its outer wall) stays a
        // wall. Inner walls are walls.
        if outer && z0 <= zmin + FULL_HEIGHT && z1 >= zmax - FULL_HEIGHT {
            continue;
        }
        let side = if outer { "outside" } else { "inside" };
        // what of the part stands on the tool's side above the wall's foot (an overhang over an
        // outer wall, the ledge of a lip over a pocket's wall): how far it
        // comes out from the wall, at most. A cutter from above passes that much off the wall (as
        // close as it gets), or it would cut it.
        // (what hangs over it: the part's surface reached from the wall's top edge without
        // going below it; a boss elsewhere is not over it)
        let mut seen: HashSet<usize> = HashSet::new();
        let mut todo: Vec<usize> = Vec::new();
        let m = top_keys.len();
        for e in 0..m {
            let (a, b) = (top_keys[e], top_keys[(e + 1) % m]);
            for edge in [(b, a), (a, b)] {
                if let Some(&j) = edge_tri.get(&edge) {
                    if !in_g(j) && seen.insert(j) {
                        todo.push(j);
                    }
                }
            }
        }
        let above = |i: usize| tris[i].iter().all(|p| p[2] >= z1 - 0.01);
        let mut overhang: f64 = 0.0;
        while let Some(i) = todo.pop() {
            if !above(i) {
                continue;
            }
            let t = &tris[i];
            for p in t {
                if inside(&lp, [p[0], p[1]]) == outer {
                    continue;
                }
                let d = dist_to_loop(&lp, [p[0], p[1]]);
                if d > ON_LOOP {
                    overhang = overhang.max(d);
                }
            }
            for e in 0..3 {
                let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
                if let Some(&j) = edge_tri.get(&(b, a)) {
                    if !in_g(j) && seen.insert(j) {
                        todo.push(j);
                    }
                }
            }
        }
        let len = length(&lp);
        let ids: Vec<String> = g.iter().map(|&k| regions[k].info.id.clone()).collect();
        out.push(Pickable {
            id: format!("wall:{}", ids[0]),
            kind: "wall".into(),
            label: format!(
                "Wall Z{z0:.2}..{z1:.2} ({}, {len:.1} mm round)",
                if outer { "outer" } else { "inner" }
            ),
            faces: ids,
            similar: format!("wall:{side}:{}:{}", r2(len), r2(z1 - z0)),
            data: json!({
                "path": close(&lp), "side": side, "top": round_um(z1), "bottom": round_um(z0),
                "length": len, "area": area, "overhang": round_um(overhang),
                // (under an overhang: the loop the cutter can follow, that far off the wall)
                "reach": (overhang > 0.0).then(|| close(&crate::strategy::three_axis::offset_polygon(
                    &lp,
                    if outer { overhang } else { -overhang },
                ))),
            }),
            signature: Value::Null,
        });
    }
    out
}
