//! Pockets found by their rim: an opening in an up-facing face, with all the part's surface
//! that hangs from it (walls, fillets, any floor). What [`super::xyz`] finds from a flat floor
//! stays as it is; these are added beside it, where the floor is not all flat or no floor is
//! flat: filleted, domed, sloped, stepped, or between sloped walls. Their outline is the rim's,
//! not a flat patch's, and an operation on one follows the part's floor
//! ([`crate::job::Pocket::follow_floor`]). One that goes through, or opens into another cavity, is
//! what of it is in its opening, seen from above.

use super::{
    bbox, close, drop_collinear, fit_circle, key, length, loops, r2, round_um, signed_area,
    tri_area, unit_normal, Key, Pickable, Region, FLAT, WALL,
};
use crate::det::Det;
use crate::mesh::Mesh;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The smallest opening (mm across, and deep): a dent in a texture is not a pocket.
pub(super) const MIN_SIZE: f64 = 1.0;
pub(super) const MIN_DEPTH: f64 = 0.25;
/// A round hole no wider than this with a cone in it (a drill point, a countersink) is a hole.
const DRILLED: f64 = 20.0;
/// |nz| of a steep face: a drafted wall, a boss's side.
pub(super) const STEEP: f64 = 0.26;

/// What the recogniser of flat floors knows, for this one.
pub(super) struct Known<'a> {
    pub mesh: &'a Mesh,
    pub regions: &'a [Region],
    pub of: &'a [usize],
    pub pos: &'a HashMap<Key, [f64; 3]>,
    pub edge_tri: &'a HashMap<(Key, Key), usize>,
    /// Round holes' walls: (region, centre, radius).
    pub holes: &'a [(usize, [f64; 2], f64)],
    /// What it found.
    pub found: &'a [Pickable],
}

fn xy(pos: &HashMap<Key, [f64; 3]>, l: &[Key]) -> Vec<[f64; 2]> {
    l.iter().map(|k| [pos[k][0], pos[k][1]]).collect()
}

pub(super) fn within(l: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = l.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a[1] <= p[1]) != (b[1] <= p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

/// The up-facing patches an opening may be in: each flat one (its triangles at one height, be
/// they part of a larger smooth region: a rim rounded over), and each up-facing region that is
/// not flat (a domed top). `patch[i]`: triangle i's patches.
fn patches(k: &Known) -> Vec<Vec<usize>> {
    let tris = &k.mesh.triangles;
    let flat: Vec<bool> = tris
        .iter()
        .map(|t| tri_area(t) > 1e-12 && unit_normal(t)[2] > FLAT)
        .collect();
    let level = |i: usize, j: usize| {
        let z = |t: usize, f: fn(f64, f64) -> f64| {
            tris[t].iter().map(|p| p[2]).reduce(f).unwrap_or(0.0)
        };
        (z(i, f64::max) - z(j, f64::min)).abs() < 1e-3
            && (z(j, f64::max) - z(i, f64::min)).abs() < 1e-3
    };
    let mut seen = vec![false; tris.len()];
    let mut out = Vec::new();
    for s in 0..tris.len() {
        if seen[s] || !flat[s] {
            continue;
        }
        seen[s] = true;
        let mut list = vec![s];
        let mut at = 0;
        while at < list.len() {
            let i = list[at];
            at += 1;
            for e in 0..3 {
                let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
                if let Some(&j) = k.edge_tri.get(&(b, a)) {
                    if !seen[j] && flat[j] && level(i, j) {
                        seen[j] = true;
                        list.push(j);
                    }
                }
            }
        }
        out.push(list);
    }
    for r in k.regions {
        if r.nz[0] > 0.5 && r.nz[0] <= FLAT {
            out.push(r.tris.clone());
        }
    }
    out
}

/// The loops of a patch's edge, and the triangle across each of its edges, by its start.
type Edge = (Vec<Vec<Key>>, HashMap<(Key, Key), usize>);
fn edge_of(k: &Known, patch: &[usize]) -> Edge {
    let mine: HashSet<usize> = patch.iter().copied().collect();
    let mut edges = Vec::new();
    let mut across = HashMap::new();
    for &i in patch {
        let t = &k.mesh.triangles[i];
        for e in 0..3 {
            let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
            if a == b {
                continue;
            }
            match k.edge_tri.get(&(b, a)) {
                Some(j) if mine.contains(j) => {}
                Some(&j) => {
                    edges.push((a, b));
                    across.insert((a, b), j);
                }
                None => edges.push((a, b)),
            }
        }
    }
    (loops(&edges), across)
}

/// The pockets found by their rim (see the module).
pub(super) fn pockets(k: &Known) -> Vec<Pickable> {
    let tris = &k.mesh.triangles;
    let round: HashSet<usize> = k.holes.iter().map(|h| h.0).collect();
    let through: HashSet<&str> = k
        .found
        .iter()
        .filter(|p| p.kind == "hole" && p.data["through"] == true)
        .filter_map(|p| p.faces.first().map(String::as_str))
        .collect();
    let low = |i: usize| tris[i].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let all = patches(k);
    // (a flat patch's edge: its loops and what is across them, for its bosses)
    let mut edges: Vec<Option<Edge>> = Vec::new();
    let mut patch_of: HashMap<usize, usize> = HashMap::new();
    for (n, p) in all.iter().enumerate() {
        for &i in p {
            patch_of.entry(i).or_insert(n);
        }
        edges.push(Some(edge_of(k, p)));
    }
    let mut out: Vec<Pickable> = Vec::new();
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut done: HashSet<Vec<Key>> = HashSet::new();
    for (patch, edge) in all.iter().zip(&edges) {
        let Some((lps, across)) = edge else { continue };
        if lps.len() < 2 {
            continue; // an outline alone: no opening
        }
        let mine: HashSet<usize> = patch.iter().copied().collect();
        for lp in lps {
            // an opening: it runs clockwise (the patch on its left)
            let mut outline = xy(k.pos, lp);
            if signed_area(&outline) >= 0.0 {
                continue;
            }
            outline.reverse();
            let area = signed_area(&outline);
            let (lo, hi) = bbox(&outline);
            if (hi[0] - lo[0]).min(hi[1] - lo[1]) < MIN_SIZE {
                continue;
            }
            // down from it, all the way round
            let n = lp.len();
            let mut first: Vec<usize> = Vec::new();
            let mut falls = true;
            for i in 0..n {
                let (a, b) = (lp[i], lp[(i + 1) % n]);
                match across.get(&(a, b)) {
                    Some(&j) if low(j) < k.pos[&a][2].min(k.pos[&b][2]) - 1e-4 => first.push(j),
                    _ => {
                        falls = false;
                        break;
                    }
                }
            }
            if !falls
                || first
                    .iter()
                    .all(|&j| through.contains(k.regions[k.of[j]].info.id.as_str()))
            {
                continue;
            }
            // what hangs from it: everything reached without crossing it again, round holes
            // in it left out (they are drilled). Reaching the patch: through, not a pocket
            let rim: HashSet<(Key, Key)> = (0..n).map(|i| (lp[i], lp[(i + 1) % n])).collect();
            let at_rim: HashSet<usize> = first.iter().map(|&j| k.of[j]).collect();
            let mut part: HashSet<usize> = HashSet::new();
            let mut list: Vec<usize> = Vec::new();
            for &j in &first {
                if part.insert(j) {
                    list.push(j);
                }
            }
            let mut at = 0;
            let mut leaks = false;
            let mut blocked: BTreeSet<usize> = BTreeSet::new();
            'flood: while at < list.len() {
                let i = list[at];
                at += 1;
                for e in 0..3 {
                    let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
                    if rim.contains(&(b, a)) {
                        continue;
                    }
                    let Some(&j) = k.edge_tri.get(&(b, a)) else {
                        continue;
                    };
                    if mine.contains(&j) {
                        leaks = true;
                        break 'flood;
                    }
                    let w = k.of[j];
                    if round.contains(&w) && !at_rim.contains(&w) {
                        blocked.insert(w);
                        continue;
                    }
                    if part.insert(j) {
                        list.push(j);
                    }
                }
            }
            // it goes through, or opens into another cavity: only what is in the opening, seen
            // from above, and what opens below left to itself
            let mut through = false;
            if leaks {
                (list, blocked) = in_opening(k, &first, &outline, &mine, &rim, &round, &at_rim);
                (list, through) = without_openings(k, list, &first);
            }
            list.sort_unstable();
            let top = lp.iter().map(|q| k.pos[q][2]).fold(f64::MIN, f64::max);
            let bottom = list.iter().map(|&i| low(i)).fold(f64::INFINITY, f64::min);
            let depth = top - bottom;
            if depth < MIN_DEPTH {
                continue;
            }
            // (one opening can be a loop of a flat patch and of its region)
            let mut name = lp.clone();
            name.sort();
            if !done.insert(name) {
                continue;
            }
            let kind = if through {
                (!round_hole(k, &list, &outline, &blocked)).then_some("through")
            } else {
                floor_kind(k, &list, &outline, area, top, bottom, &blocked)
            };
            let Some(kind) = kind else {
                continue;
            };

            // the regions that hang from it. Those of a pocket inside it with walls of its
            // own (a sump in the floor) stay that pocket's
            let mut faces: Vec<usize> = list.iter().map(|&i| k.of[i]).collect();
            faces.sort_unstable();
            faces.dedup();
            let own: HashSet<&str> = k
                .found
                .iter()
                .filter(|p| p.kind == "pocket" && p.faces.len() > 1)
                .filter(|p| {
                    p.faces[1..].iter().all(|f| {
                        k.regions
                            .iter()
                            .any(|r| &r.info.id == f && r.nz[0] > -WALL && r.nz[1] < WALL)
                    })
                })
                .map(|p| p.faces[0].as_str())
                .collect();
            let ids: Vec<String> = faces
                .iter()
                .map(|&w| k.regions[w].info.id.clone())
                .filter(|id| !own.contains(id.as_str()))
                .collect();
            let is_floor = |w: usize| k.regions[w].nz[1] > STEEP;
            let floors: Vec<&String> = faces
                .iter()
                .filter(|&&w| is_floor(w))
                .map(|&w| &k.regions[w].info.id)
                .collect();
            // bosses: flat tops that steep sides fall from all round
            let mut islands: Vec<Vec<[f64; 2]>> = Vec::new();
            let mut heights: Vec<f64> = Vec::new();
            let inner: BTreeSet<usize> = list
                .iter()
                .filter_map(|i| patch_of.get(i).copied())
                .collect();
            for p in inner {
                let Some((ls, over)) = &edges[p] else {
                    continue;
                };
                let Some(l) = ls.iter().find(|l| signed_area(&xy(k.pos, l)) > 0.0) else {
                    continue;
                };
                let z = k.pos[&l[0]][2];
                let m = l.len();
                let boss = (0..m).all(|i| {
                    over.get(&(l[i], l[(i + 1) % m])).is_some_and(|&j| {
                        low(j) < z - 0.05 && unit_normal(&tris[j])[2].abs() < STEEP
                    })
                });
                if boss && patch_level(k, &all[p]) && z > bottom + MIN_DEPTH {
                    islands.push(drop_collinear(&xy(k.pos, l)));
                    heights.push(round_um(z));
                }
            }
            let id = ids.first().cloned().unwrap_or_default();
            let nth = taken.entry(id.clone()).or_insert(0);
            *nth += 1;
            let id = if *nth > 1 {
                format!("pocket_rim:{id}:{nth}")
            } else {
                format!("pocket_rim:{id}")
            };
            let outline = drop_collinear(&outline);
            out.push(Pickable {
                id,
                kind: "pocket".into(),
                label: format!(
                    "Pocket {:.2} x {:.2}{}, {depth:.2} deep{}{}",
                    hi[0] - lo[0],
                    hi[1] - lo[1],
                    if through { " through" } else { "" },
                    match islands.len() {
                        0 => String::new(),
                        1 => ", 1 island".into(),
                        n => format!(", {n} islands"),
                    },
                    match kind {
                        "through" => "",
                        "sloped" => ", sloped floor",
                        "stepped" => ", stepped floor",
                        "drafted" => ", sloped walls",
                        _ => ", curved floor",
                    }
                ),
                faces: ids,
                similar: format!(
                    "pocket:{kind}:{}:{}:{}:{}",
                    r2(hi[0] - lo[0]),
                    r2(hi[1] - lo[1]),
                    r2(depth),
                    islands.len()
                ),
                data: json!({
                    "floor": round_um(bottom), "top": top, "depth": depth, "outline": close(&outline),
                    "islands": islands.iter().map(|l| close(l)).collect::<Vec<_>>(),
                    "island_tops": heights, "floor_kind": kind, "floor_faces": floors
                }),
                signature: Value::Null,
            });
            if let Some(p) = out.last_mut() {
                if through {
                    p.data["through"] = json!(true);
                }
                light_part(k, &list, p);
            }
        }
    }
    out
}

/// The triangles that hang from a rim (`first`) and are in its `outline`, seen from above: not
/// what faces down, nor round holes in it (those it meets: the second).
fn in_opening(
    k: &Known,
    first: &[usize],
    outline: &[[f64; 2]],
    level: &HashSet<usize>,
    rim: &HashSet<(Key, Key)>,
    round: &HashSet<usize>,
    at_rim: &HashSet<usize>,
) -> (Vec<usize>, BTreeSet<usize>) {
    let tris = &k.mesh.triangles;
    let inside = |i: usize| {
        let t = &tris[i];
        let mid = |c: usize| (t[0][c] + t[1][c] + t[2][c]) / 3.0;
        let p = [mid(0), mid(1)];
        within(outline, p) || off(outline, p) < 0.01
    };
    let mut seen: HashSet<usize> = HashSet::new();
    let mut list: Vec<usize> = Vec::new();
    for &j in first {
        if seen.insert(j) {
            list.push(j);
        }
    }
    let mut blocked = BTreeSet::new();
    let mut at = 0;
    while at < list.len() {
        let i = list[at];
        at += 1;
        for e in 0..3 {
            let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
            if rim.contains(&(b, a)) {
                continue;
            }
            let Some(&j) = k.edge_tri.get(&(b, a)) else {
                continue;
            };
            if level.contains(&j) || seen.contains(&j) || down(k, j) || !inside(j) {
                continue;
            }
            let w = k.of[j];
            if round.contains(&w) && !at_rim.contains(&w) {
                blocked.insert(w);
                continue;
            }
            seen.insert(j);
            list.push(j);
        }
    }
    (list, blocked)
}

fn down(k: &Known, i: usize) -> bool {
    tri_area(&k.mesh.triangles[i]) > 1e-12 && unit_normal(&k.mesh.triangles[i])[2] < -WALL
}

/// How far a point is from a closed line.
pub(super) fn off(l: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p[0] - a[0] - t * d[0]).dhypot(p[1] - a[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// A pocket's triangles where some end on a face looking down (an opening out below): whether its
/// own walls, from the rim (`first`) down, do (it goes through); else those of an opening in its
/// floor left out, which is a pocket of its own.
pub(super) fn without_openings(k: &Known, list: Vec<usize>, first: &[usize]) -> (Vec<usize>, bool) {
    let tris = &k.mesh.triangles;
    let mine: HashSet<usize> = list.iter().copied().collect();
    let next = |i: usize| {
        (0..3).filter_map(move |e| {
            let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
            k.edge_tri.get(&(b, a)).copied()
        })
    };
    let upright = |i: usize| unit_normal(&tris[i])[2].abs() < STEEP;
    let mut out: HashSet<usize> = list
        .iter()
        .copied()
        .filter(|&i| upright(i) && next(i).any(|j| !mine.contains(&j) && down(k, j)))
        .collect();
    if out.is_empty() {
        return (list, false);
    }
    let mut walk: Vec<usize> = out.iter().copied().collect();
    while let Some(i) = walk.pop() {
        for j in next(i) {
            if mine.contains(&j) && upright(j) && out.insert(j) {
                walk.push(j);
            }
        }
    }
    if first.iter().any(|j| out.contains(j)) {
        return (list, true);
    }
    (
        list.into_iter().filter(|i| !out.contains(i)).collect(),
        false,
    )
}

/// (a rim rounded over: the top and the pocket are one face) What of its faces lights up, when not
/// all of them: its triangles, as a painted face's id (`lit`; not in its signature).
pub(super) fn light_part(k: &Known, list: &[usize], p: &mut Pickable) {
    let mine: HashSet<usize> = list.iter().copied().collect();
    let regions: Vec<&Region> = k
        .regions
        .iter()
        .filter(|r| p.faces.contains(&r.info.id))
        .collect();
    if regions
        .iter()
        .all(|r| r.tris.iter().all(|i| mine.contains(i)))
    {
        return;
    }
    let mut on = vec![false; k.mesh.triangles.len()];
    for r in regions {
        for &i in &r.tris {
            on[i] = mine.contains(&i);
        }
    }
    p.data["lit"] = json!(crate::surface::picked_id(&on));
}

/// A round hole: its opening a circle about a round hole's wall of its own, whatever cones are in it.
fn round_hole(k: &Known, list: &[usize], outline: &[[f64; 2]], blocked: &BTreeSet<usize>) -> bool {
    fit_circle(outline).is_some_and(|(c, r, misfit)| {
        misfit < (0.01 * r).max(0.02)
            && k.holes.iter().any(|h| {
                (h.1[0] - c[0]).dhypot(h.1[1] - c[1]) < 0.05
                    && (blocked.contains(&h.0) || list.iter().any(|&i| k.of[i] == h.0))
            })
    })
}

/// Its triangles all at one height.
fn patch_level(k: &Known, p: &[usize]) -> bool {
    let z = |f: fn(f64, f64) -> f64| {
        p.iter()
            .flat_map(|&i| k.mesh.triangles[i].iter().map(|q| q[2]))
            .reduce(f)
            .unwrap_or(0.0)
    };
    z(f64::max) - z(f64::min) < 0.01
}

/// What the floor of the pocket `list` (its triangles) inside `outline` is, or None: flat (as
/// the recogniser of flat floors has it), or a round hole.
fn floor_kind(
    k: &Known,
    list: &[usize],
    outline: &[[f64; 2]],
    area: f64,
    top: f64,
    bottom: f64,
    blocked: &BTreeSet<usize>,
) -> Option<&'static str> {
    let tris = &k.mesh.triangles;
    let nz = |i: usize| unit_normal(&tris[i])[2];
    let low = |i: usize| tris[i].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let mid = |i: usize| {
        let t = &tris[i];
        [
            (t[0][0] + t[1][0] + t[2][0]) / 3.0,
            (t[0][1] + t[1][1] + t[2][1]) / 3.0,
        ]
    };
    let real = |i: &&usize| tri_area(&tris[**i]) > 1e-9;
    let curvy: Vec<usize> = list
        .iter()
        .filter(real)
        .copied()
        .filter(|&i| nz(i) > WALL && nz(i) <= FLAT)
        .collect();
    let flat: Vec<usize> = list
        .iter()
        .filter(real)
        .copied()
        .filter(|&i| nz(i) > FLAT)
        .collect();
    // (the area it covers, seen from above: the shading of a wall's facets is not a floor)
    let seen = |v: &[usize]| v.iter().map(|&i| tri_area(&tris[i]) * nz(i)).sum::<f64>();
    if seen(&curvy) + seen(&flat) < 0.2 * area {
        return None;
    }
    let depth = top - bottom;
    for p in k.found.iter().filter(|p| p.kind == "pocket") {
        let z = p.data["floor"].as_f64().unwrap_or(f64::NAN);
        if z.is_nan() || z < bottom - 1e-3 || z > top {
            continue;
        }
        let l: Vec<[f64; 2]> =
            serde_json::from_value(p.data["outline"].clone()).unwrap_or_default();
        if l.len() < 4
            || !flat
                .iter()
                .any(|&i| k.regions[k.of[i]].info.id == p.faces[0])
        {
            continue;
        }
        let l = &l[..l.len() - 1];
        let a = signed_area(l).abs();
        // a flat floor out to the walls
        if a >= 0.995 * area {
            return None;
        }
        // or short of the rim only by what is at the rim (a chamfer, a rounded edge)
        let band = (area - a) / length(outline).max(1e-9);
        let beside = curvy
            .iter()
            .chain(&flat)
            .filter(|&&i| !within(l, mid(i)))
            .map(|&i| low(i))
            .fold(f64::INFINITY, f64::min);
        if (z - bottom).abs() < 1e-3 && band <= 2.0 && beside >= z + 0.5 * depth {
            return None;
        }
    }
    // a round hole: its floor flat, or a drill's point, or a countersink over a hole
    if let Some((c, rad, misfit)) = fit_circle(outline) {
        let coaxial = |w: &usize| {
            k.holes
                .iter()
                .any(|h| h.0 == *w && (h.1[0] - c[0]).dhypot(h.1[1] - c[1]) < 0.05)
        };
        if misfit < (0.01 * rad).max(0.02) {
            let mut slopes: HashMap<usize, [f64; 2]> = HashMap::new();
            for &i in &curvy {
                let e = slopes
                    .entry(k.of[i])
                    .or_insert([f64::INFINITY, f64::NEG_INFINITY]);
                *e = [e[0].min(nz(i)), e[1].max(nz(i))];
            }
            let cones = slopes.values().all(|s| s[1] - s[0] < 0.02);
            let hole = blocked.iter().any(coaxial) || list.iter().any(|&i| coaxial(&k.of[i]));
            if cones && hole && 2.0 * rad <= DRILLED {
                return None;
            }
        }
    }
    kind_of(k, list, area, bottom)
}

/// What the floor of `list` (a pocket's triangles, `area` seen from above) is, or None: one flat.
pub(super) fn kind_of(k: &Known, list: &[usize], area: f64, bottom: f64) -> Option<&'static str> {
    let tris = &k.mesh.triangles;
    let nz = |i: usize| unit_normal(&tris[i])[2];
    let low = |i: usize| tris[i].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let some = |lo: f64, hi: f64| -> Vec<usize> {
        list.iter()
            .copied()
            .filter(|&i| tri_area(&tris[i]) > 1e-9 && nz(i) > lo && nz(i) <= hi)
            .collect()
    };
    let (curvy, flat) = (some(WALL, FLAT), some(FLAT, 2.0));
    let seen = |v: &[usize]| v.iter().map(|&i| tri_area(&tris[i]) * nz(i)).sum::<f64>();
    let lowest_flat = flat.iter().any(|&i| (low(i) - bottom).abs() < 1e-3);
    if seen(&curvy) < 0.005 * area {
        // flat all over: one floor that the other recogniser has not (or a hole's), or several
        let mut zs: Vec<f64> = flat.iter().map(|&i| low(i)).collect();
        zs.sort_by(f64::total_cmp);
        zs.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        return (zs.len() > 1).then_some("stepped");
    }
    let steep = curvy.iter().all(|&i| nz(i) < STEEP);
    // every sloped region one plane
    let mut plane: HashMap<usize, [f64; 3]> = HashMap::new();
    let planar = curvy.iter().all(|&i| {
        let n = unit_normal(&tris[i]);
        let m = plane.entry(k.of[i]).or_insert(n);
        n[0] * m[0] + n[1] * m[1] + n[2] * m[2] > 0.9999
    });
    Some(if steep && lowest_flat {
        "drafted"
    } else if planar {
        "sloped"
    } else {
        "curved"
    })
}
