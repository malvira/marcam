//! Pockets and slots open at the part's side: cut down from an up-facing level, walls facing
//! each other, their floor (of any shape) running out to the part's edge. Found by all that
//! hangs from the level and is seen from above, up to the part's outer sides; its edge, seen from
//! above, is the outline, each part of it the rim, a wall that goes on up, or open. What other
//! levels' walls stand round it belongs to it: so a closed pocket whose rim crosses a step is found
//! from the lower level, and starts at the highest.

use super::rim::{kind_of, light_part, off, without_openings, Known, MIN_DEPTH, MIN_SIZE, STEEP};
use super::{
    bbox, close, fit_circle, key, loops, r2, round_um, signed_area, tri_area, unit_normal, Key,
    Pickable, FLAT, WALL,
};
use crate::det::Det;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Levels looked at (the largest), and the least part of the part's up-facing area one has.
const LEVELS: usize = 12;
const LEVEL_SHARE: f64 = 0.01;
/// nz of an outer side's draft, at most (27 degrees).
const DRAFT: f64 = 0.45;
/// A chamfer round the part's top edge is at most this deep (mm).
const CHAMFER: f64 = 3.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    /// The level's own face.
    Rim,
    /// The part's outer side: open.
    Open,
    /// A wall that goes on up, past the level.
    Wall,
    /// Something else (an overhang, a hole drilled in it).
    Other,
}

/// The part seen from above: where it is, and what of the rest is outside it (not an opening
/// through it).
pub(super) struct Plan {
    /// A fine grid: which cells are outside it.
    lo: [f64; 2],
    h: f64,
    n: [usize; 2],
    outside: Vec<bool>,
    /// Up-facing triangles by coarse cell.
    cell: f64,
    m: [usize; 2],
    bins: Vec<Vec<u32>>,
}

impl Plan {
    pub(super) fn new(k: &Known) -> Plan {
        let tris = &k.mesh.triangles;
        let (lo, hi) = k.mesh.bounds().unwrap_or(([0.0; 3], [1.0; 3]));
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        let big = size[0].max(size[1]).max(1e-3);
        let h = big / 1000.0;
        // (two empty cells all round)
        let lo = [lo[0] - 2.5 * h, lo[1] - 2.5 * h];
        let n = [0, 1].map(|c| (size[c] / h).ceil() as usize + 6);
        let cell = big / 100.0;
        let m = [0, 1].map(|c| ((size[c] + 6.0 * h) / cell).ceil() as usize + 1);
        let mut part = vec![false; n[0] * n[1]];
        let mut bins = vec![Vec::new(); m[0] * m[1]];
        for (i, t) in tris.iter().enumerate() {
            if (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])
                <= 1e-12
            {
                continue; // not facing up
            }
            let least = |c: usize| t[0][c].min(t[1][c]).min(t[2][c]) - lo[c];
            let most = |c: usize| t[0][c].max(t[1][c]).max(t[2][c]) - lo[c];
            for y in (least(1) / cell) as usize..=(most(1) / cell) as usize {
                for x in (least(0) / cell) as usize..=(most(0) / cell) as usize {
                    bins[y * m[0] + x].push(i as u32);
                }
            }
            // each row's middle: the triangle's span on it
            let first = (least(1) / h - 0.5).ceil().max(0.0) as usize;
            for y in first..n[1] {
                let v = lo[1] + (y as f64 + 0.5) * h;
                if v - lo[1] > most(1) {
                    break;
                }
                let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
                for e in 0..3 {
                    let (p, q) = (t[e], t[(e + 1) % 3]);
                    if (p[1] <= v) != (q[1] <= v) {
                        let x = p[0] + (v - p[1]) / (q[1] - p[1]) * (q[0] - p[0]);
                        a = a.min(x);
                        b = b.max(x);
                    }
                }
                let from = ((a - lo[0]) / h - 0.5).ceil().max(0.0) as usize;
                let to = ((b - lo[0]) / h - 0.5).floor();
                if a.is_finite() && to >= 0.0 {
                    for x in from..=(to as usize).min(n[0] - 1) {
                        part[y * n[0] + x] = true;
                    }
                }
            }
        }
        let mut outside = vec![false; part.len()];
        let mut list = vec![0usize];
        outside[0] = true;
        while let Some(c) = list.pop() {
            let (x, y) = (c % n[0], c / n[0]);
            let mut go = |c: usize| {
                if !outside[c] && !part[c] {
                    outside[c] = true;
                    list.push(c);
                }
            };
            if x > 0 {
                go(c - 1);
            }
            if x + 1 < n[0] {
                go(c + 1);
            }
            if y > 0 {
                go(c - n[0]);
            }
            if y + 1 < n[1] {
                go(c + n[0]);
            }
        }
        Plan {
            lo,
            h,
            n,
            outside,
            cell,
            m,
            bins,
        }
    }

    /// Nothing of the part at (x, y), and it is outside it.
    fn outside(&self, k: &Known, x: f64, y: f64) -> bool {
        let at = |c: f64, o: usize, h: f64| ((c - self.lo[o]) / h).floor();
        let (i, j) = (at(x, 0, self.cell), at(y, 1, self.cell));
        if i < 0.0 || j < 0.0 || i >= self.m[0] as f64 || j >= self.m[1] as f64 {
            return true;
        }
        let over = self.bins[j as usize * self.m[0] + i as usize]
            .iter()
            .any(|&i| {
                let t = &k.mesh.triangles[i as usize];
                (0..3).all(|e| {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) >= -1e-9
                })
            });
        if over {
            return false;
        }
        // (its cell's middle can be the part's: one beside it then)
        let (i, j) = (at(x, 0, self.h) as isize, at(y, 1, self.h) as isize);
        (-1..=1).any(|dj| {
            (-1..=1).any(|di| {
                let (a, b) = (i + di, j + dj);
                a < 0
                    || b < 0
                    || a >= self.n[0] as isize
                    || b >= self.n[1] as isize
                    || self.outside[b as usize * self.n[0] + a as usize]
            })
        })
    }
}

struct Outer<'a> {
    k: &'a Known<'a>,
    plan: &'a Plan,
    known: Vec<Option<bool>>,
}

impl Outer<'_> {
    /// Triangle `i` is an outer side of the part: upright, or leaning out or in (drafted), outside
    /// the part beyond it (seen from above).
    fn is(&mut self, i: usize) -> bool {
        if let Some(v) = self.known[i] {
            return v;
        }
        let t = &self.k.mesh.triangles[i];
        let n = unit_normal(t);
        let mid = |c: usize| (t[0][c] + t[1][c] + t[2][c]) / 3.0;
        let v = if n[2].abs() < WALL {
            self.plan
                .outside(self.k, mid(0) + 0.02 * n[0], mid(1) + 0.02 * n[1])
        } else if n[2] > 0.0 && n[2] < DRAFT {
            // out to its foot, a wall of a pocket's being its floor
            let run = (mid(2) - self.k.regions[self.k.of[i]].z[0]).max(0.0) * n[2];
            let h = n[0].dhypot(n[1]);
            let far = run / h + 0.05;
            self.plan
                .outside(self.k, mid(0) + far * n[0] / h, mid(1) + far * n[1] / h)
        } else if n[2] < 0.0 && n[2] > -DRAFT {
            // leaning in below: beyond its top
            let q = t.iter().max_by(|a, b| a[2].total_cmp(&b[2])).unwrap();
            let h = n[0].dhypot(n[1]);
            let far = (q[2] - self.k.regions[self.k.of[i]].z[1]).abs() * -n[2] / h + 0.05;
            self.plan
                .outside(self.k, q[0] + far * n[0] / h, q[1] + far * n[1] / h)
        } else {
            false
        };
        self.known[i] = Some(v);
        v
    }
}

/// The pockets open at the part's side (see the module). `found`: what the others found.
pub(super) fn pockets(k: &Known) -> Vec<Pickable> {
    let tris = &k.mesh.triangles;
    let nz: Vec<f64> = tris
        .iter()
        .map(|t| {
            if tri_area(t) > 1e-12 {
                unit_normal(t)[2]
            } else {
                0.0
            }
        })
        .collect();
    let low = |i: usize| tris[i].iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let high = |i: usize| tris[i].iter().map(|p| p[2]).fold(f64::MIN, f64::max);
    // the flat levels, the largest of them, from the top down
    let mut levels: BTreeMap<i64, (f64, Vec<usize>)> = BTreeMap::new();
    let mut up = 0.0;
    for i in 0..tris.len() {
        if nz[i] > WALL {
            up += tri_area(&tris[i]) * nz[i];
        }
        if nz[i] > FLAT && high(i) - low(i) < 1e-3 {
            let e = levels.entry((high(i) * 1e3).round() as i64).or_default();
            e.0 += tri_area(&tris[i]);
            e.1.push(i);
        }
    }
    let mut levels: Vec<(i64, f64, Vec<usize>)> = levels
        .into_iter()
        .filter(|(_, (a, _))| *a >= LEVEL_SHARE * up)
        .map(|(z, (a, l))| (z, a, l))
        .collect();
    levels.sort_by(|a, b| b.1.total_cmp(&a.1));
    levels.truncate(LEVELS);
    levels.sort_by_key(|l| -l.0);
    let bottom = tris
        .iter()
        .flatten()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    let round: HashSet<usize> = k.holes.iter().map(|h| h.0).collect();
    if levels.is_empty() {
        return Vec::new();
    }
    let plan = Plan::new(k);
    let mut outer = Outer {
        k,
        plan: &plan,
        known: vec![None; tris.len()],
    };
    let mut out: Vec<(Pickable, Vec<[f64; 2]>)> = Vec::new();
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut columns: HashMap<usize, HashMap<(i64, i64), f64>> = HashMap::new();
    for (zk, _, level) in levels {
        let z = zk as f64 / 1e3;
        if z < bottom + MIN_DEPTH {
            continue;
        }
        let mine: HashSet<usize> = level.iter().copied().collect();
        // what falls from it, but its outer sides and the chamfers along them
        let mut seeds: Vec<usize> = Vec::new();
        let mut chamfers: HashMap<usize, bool> = HashMap::new();
        for &i in &level {
            for e in 0..3 {
                let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
                if let Some(&j) = k.edge_tri.get(&(b, a)) {
                    if mine.contains(&j) || low(j) > z - 1e-4 || outer.is(j) || nz[j] < -WALL {
                        continue;
                    }
                    let w = k.of[j];
                    let c = match chamfers.get(&w) {
                        Some(&c) => c,
                        None => {
                            let c = chamfer(k, w, z, &mine, &mut outer);
                            chamfers.insert(w, c);
                            c
                        }
                    };
                    if !c {
                        seeds.push(j);
                    }
                }
            }
        }
        let edge_chamfer = |w: usize| chamfers.get(&w) == Some(&true);
        let at_rim: HashSet<usize> = seeds.iter().map(|&j| k.of[j]).collect();
        let mut part_of: HashMap<usize, usize> = HashMap::new();
        for (n, &s) in seeds.iter().enumerate() {
            if part_of.contains_key(&s) {
                continue;
            }
            // all that hangs from it here, and is seen from above (or stands upright)
            part_of.insert(s, n);
            let mut list = vec![s];
            let mut at = 0;
            let mut edges: Vec<(Key, Key)> = Vec::new();
            let mut side: HashMap<(Key, Key), Side> = HashMap::new();
            // how high the wall over an edge goes, and the round holes left out
            let mut rise: HashMap<(Key, Key), f64> = HashMap::new();
            let mut drilled: BTreeSet<usize> = BTreeSet::new();
            while at < list.len() {
                let i = list[at];
                at += 1;
                for e in 0..3 {
                    let (a, b) = (key(&tris[i][e]), key(&tris[i][(e + 1) % 3]));
                    if a == b {
                        continue;
                    }
                    let what = match k.edge_tri.get(&(b, a)) {
                        None => Side::Other,
                        Some(&j) if mine.contains(&j) => Side::Rim,
                        Some(&j) if edge_chamfer(k.of[j]) => Side::Open,
                        Some(&j) if low(j) > z - 1e-4 => {
                            // (its highest point over the edge's ends: the region can be
                            // higher elsewhere)
                            let w = k.of[j];
                            let over = columns.entry(w).or_insert_with(|| {
                                let mut m: HashMap<(i64, i64), f64> = HashMap::new();
                                for &i in &k.regions[w].tris {
                                    for p in &tris[i] {
                                        let q = key(p);
                                        let z = m.entry((q.0, q.1)).or_insert(f64::MIN);
                                        *z = z.max(p[2]);
                                    }
                                }
                                m
                            });
                            let at = |q: Key| over.get(&(q.0, q.1)).copied().unwrap_or(f64::MIN);
                            rise.insert((a, b), at(a).max(at(b)));
                            Side::Wall
                        }
                        // (the end of a wall on a drafted side: the wall goes on to the floor)
                        Some(&j) if outer.is(j) => {
                            let n = unit_normal(&tris[j]);
                            let (p, q) = (tris[i][e], tris[i][(e + 1) % 3]);
                            let d = [q[0] - p[0], q[1] - p[1]];
                            let along = d[0] * n[0] + d[1] * n[1];
                            let l = d[0].dhypot(d[1]) * n[0].dhypot(n[1]);
                            if nz[i].abs() < STEEP && along.abs() > 0.7 * l && l > 1e-9 {
                                Side::Wall
                            } else {
                                Side::Open
                            }
                        }
                        Some(&j) if nz[j] < -WALL => Side::Other,
                        Some(&j) if round.contains(&k.of[j]) && !at_rim.contains(&k.of[j]) => {
                            drilled.insert(k.of[j]);
                            Side::Other
                        }
                        Some(&j) => {
                            if let std::collections::hash_map::Entry::Vacant(v) = part_of.entry(j) {
                                v.insert(n);
                                list.push(j);
                            }
                            continue;
                        }
                    };
                    edges.push((a, b));
                    side.insert((a, b), what);
                }
            }
            let any = |s: Side| side.values().any(|&o| o == s);
            if !any(Side::Open) && !any(Side::Wall) {
                continue; // closed, its rim at one level: found by it
            }
            let Some((outline, sides, top)) = outline(k, &edges, &side, &rise) else {
                continue;
            };
            let open_side = sides.contains(&Side::Open);
            // (closed: on both sides of a step)
            if !open_side && !(sides.contains(&Side::Wall) && top > z + MIN_DEPTH) {
                continue;
            }
            let area = signed_area(&outline);
            let (lo, hi) = bbox(&outline);
            if (hi[0] - lo[0]).min(hi[1] - lo[1]) < MIN_SIZE || !enclosed(&outline, &sides) {
                continue;
            }
            let rim: Vec<usize> = seeds
                .iter()
                .copied()
                .filter(|s| part_of.get(s) == Some(&n))
                .collect();
            let (mut list, through) = without_openings(k, list, &rim);
            list.sort_unstable();
            let floor = list.iter().map(|&i| low(i)).fold(f64::INFINITY, f64::min);
            let depth = top - floor;
            let seen: f64 = list
                .iter()
                .filter(|&&i| nz[i] > WALL)
                .map(|&i| tri_area(&tris[i]) * nz[i])
                .sum();
            if depth < MIN_DEPTH || seen < 0.5 * area {
                continue;
            }
            let mid = middle(&outline);
            let inside = |p: &Pickable, l: &[[f64; 2]]| {
                let f = |k: &str| p.data[k].as_f64().unwrap_or(f64::NAN);
                super::rim::within(l, mid) && f("top") >= top - 1e-3 && f("floor") <= floor + 1e-3
            };
            // (one inside an open one, a pocket in a slot's floor, is its own)
            if out.iter().any(|(p, l)| {
                inside(p, l) && (p.data["open"].is_null() || area > 0.3 * signed_area(l))
            }) {
                continue;
            }
            let kind = kind_of(k, &list, area, floor).unwrap_or("flat");
            if !open_side {
                // part of a pocket found already (a ledge in it), or a round hole
                let known = k.found.iter().filter(|p| p.kind == "pocket").any(|p| {
                    let l: Vec<[f64; 2]> =
                        serde_json::from_value(p.data["outline"].clone()).unwrap_or_default();
                    l.len() > 3 && inside(p, &l)
                });
                let hole = fit_circle(&outline).is_some_and(|(c, r, misfit)| {
                    misfit < (0.01 * r).max(0.02)
                        && kind != "curved"
                        && k.holes.iter().any(|h| {
                            (h.1[0] - c[0]).dhypot(h.1[1] - c[1]) < 0.05
                                && (drilled.contains(&h.0) || faces_of(k, &list).contains(&h.0))
                        })
                });
                if known || hole {
                    continue;
                }
            }
            let faces = faces_of(k, &list);
            let ids: Vec<String> = faces
                .iter()
                .map(|&w| k.regions[w].info.id.clone())
                .collect();
            let id = ids.first().cloned().unwrap_or_default();
            let kind_id = if open_side {
                "pocket_open"
            } else {
                "pocket_step"
            };
            let nth = taken.entry(format!("{kind_id}:{id}")).or_insert(0);
            *nth += 1;
            let id = if *nth > 1 {
                format!("{kind_id}:{id}:{nth}")
            } else {
                format!("{kind_id}:{id}")
            };
            let open: Vec<bool> = sides.iter().map(|&s| s == Side::Open).collect();
            let mut p = Pickable {
                id,
                kind: "pocket".into(),
                label: format!(
                    "Pocket {:.2} x {:.2}, {depth:.2} deep, {}{}",
                    hi[0] - lo[0],
                    hi[1] - lo[1],
                    if open_side {
                        "open at the side"
                    } else {
                        "rim over a step"
                    },
                    match kind {
                        "flat" => "",
                        "sloped" => ", sloped floor",
                        "stepped" => ", stepped floor",
                        "drafted" => ", sloped walls",
                        _ => ", curved floor",
                    }
                ),
                faces: ids,
                similar: format!(
                    "{kind_id}:{kind}:{}:{}:{}",
                    r2(hi[0] - lo[0]),
                    r2(hi[1] - lo[1]),
                    r2(depth)
                ),
                data: if open_side {
                    json!({
                        "floor": round_um(floor), "top": top, "depth": depth, "outline": close(&outline),
                        "open": open, "islands": [], "floor_kind": kind
                    })
                } else {
                    json!({
                        "floor": round_um(floor), "top": top, "depth": depth, "outline": close(&outline),
                        "rim_low": round_um(z), "islands": [], "floor_kind": kind
                    })
                },
                signature: Value::Null,
            };
            if through {
                p.data["through"] = json!(true);
            }
            // (and its walls that go on up past the level)
            let mut lit = list.clone();
            for &w in &faces {
                lit.extend(k.regions[w].tris.iter().copied().filter(|&i| {
                    nz[i].abs() < WALL && low(i) > z - 1e-4 && {
                        let t = &tris[i];
                        let m = |c: usize| (t[0][c] + t[1][c] + t[2][c]) / 3.0;
                        off(&outline, [m(0), m(1)]) < 0.02
                    }
                }));
            }
            light_part(k, &lit, &mut p);
            out.push((p, outline));
        }
    }
    out.into_iter().map(|(p, _)| p).collect()
}

/// The regions of triangles `list`.
fn faces_of(k: &Known, list: &[usize]) -> Vec<usize> {
    let mut f: Vec<usize> = list.iter().map(|&i| k.of[i]).collect();
    f.sort_unstable();
    f.dedup();
    f
}

/// Region `w` is a chamfer (a rounded edge) along the part's outer sides: bordered by the level
/// above and by outer sides, hardly by anything else.
fn chamfer(k: &Known, w: usize, z: f64, level: &HashSet<usize>, outer: &mut Outer) -> bool {
    let r = &k.regions[w];
    if r.z[0] < z - CHAMFER || r.nz[0] < 0.02 || r.nz[1] > 0.9999 {
        return false;
    }
    let tris = &k.mesh.triangles;
    let (mut all, mut edge, mut beside) = (0.0, 0.0, 0.0);
    for &i in &r.tris {
        for e in 0..3 {
            let (a, b) = (tris[i][e], tris[i][(e + 1) % 3]);
            let j = k.edge_tri.get(&(key(&b), key(&a))).copied();
            if j.is_some_and(|j| k.of[j] == w) {
                continue;
            }
            let l = (b[0] - a[0]).dhypot(b[1] - a[1]);
            all += l;
            if let Some(j) = j {
                if level.contains(&j) {
                    edge += l;
                } else if outer.is(j) {
                    beside += l;
                }
            }
        }
    }
    edge > 0.0 && beside > 0.0 && edge + beside >= 0.9 * all
}

/// The edge of what hangs from a level, seen from above: the largest of its loops, counter-
/// clockwise, without what is upright in it; what each of its edges is; its highest point.
type Outline = (Vec<[f64; 2]>, Vec<Side>, f64);
fn outline(
    k: &Known,
    edges: &[(Key, Key)],
    side: &HashMap<(Key, Key), Side>,
    rise: &HashMap<(Key, Key), f64>,
) -> Option<Outline> {
    let best = loops(edges)
        .into_iter()
        .map(|l| {
            let p: Vec<[f64; 2]> = l.iter().map(|q| [k.pos[q][0], k.pos[q][1]]).collect();
            (signed_area(&p), l)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    if best.0 < 1e-3 {
        return None;
    }
    let l = best.1;
    let n = l.len();
    let mut top = l.iter().map(|q| k.pos[q][2]).fold(f64::MIN, f64::max);
    let (mut pts, mut sides): (Vec<[f64; 2]>, Vec<Side>) = (Vec::new(), Vec::new());
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let (p, q) = (k.pos[&a], k.pos[&b]);
        if (q[0] - p[0]).dhypot(q[1] - p[1]) < 1e-4 {
            continue; // upright
        }
        top = top.max(rise.get(&(a, b)).copied().unwrap_or(f64::MIN));
        pts.push([p[0], p[1]]);
        sides.push(*side.get(&(a, b))?);
    }
    // (points in a straight line between edges alike)
    let mut i = 0;
    while pts.len() > 3 && i < pts.len() {
        let m = pts.len();
        let (a, b, c) = (pts[(i + m - 1) % m], pts[i], pts[(i + 1) % m]);
        let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        let len = (c[0] - a[0]).dhypot(c[1] - a[1]).max(1e-9);
        if sides[(i + m - 1) % m] == sides[i] && cross.abs() / len < 1e-5 {
            pts.remove(i);
            sides.remove(i);
        } else {
            i += 1;
        }
    }
    let of = |s: Side| -> f64 {
        (0..pts.len())
            .filter(|&i| sides[i] == s)
            .map(|i| {
                let q = pts[(i + 1) % pts.len()];
                (q[0] - pts[i][0]).dhypot(q[1] - pts[i][1])
            })
            .sum()
    };
    let walls = of(Side::Rim) + of(Side::Wall);
    let all = walls + of(Side::Open) + of(Side::Other);
    // (a terrace beside the level, a pocket in it: open round the part's corners)
    if walls < 0.6 * all && turns(&pts, &sides) {
        return None;
    }
    (of(Side::Rim) > 0.0 && walls >= 0.35 * all && of(Side::Other) < 0.05 * all)
        .then_some((pts, sides, top))
}

/// An open run of it goes round a corner of the part.
fn turns(l: &[[f64; 2]], sides: &[Side]) -> bool {
    let n = l.len();
    let dir = |i: usize| {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].dhypot(d[1]).max(1e-12);
        [d[0] / len, d[1] / len]
    };
    let open = |i: usize| sides[i] == Side::Open;
    (0..n)
        .filter(|&i| open(i) && !open((i + n - 1) % n))
        .any(|i| {
            let first = dir(i);
            (i + 1..i + n).take_while(|&j| open(j % n)).any(|j| {
                let d = dir(j % n);
                first[0] * d[0] + first[1] * d[1] < 0.2
            })
        })
}

/// Walls that face each other across it: a shoulder or a corner has none.
fn enclosed(l: &[[f64; 2]], sides: &[Side]) -> bool {
    let n = l.len();
    let walls: Vec<([f64; 2], [f64; 2], f64)> = (0..n)
        .filter(|&i| matches!(sides[i], Side::Rim | Side::Wall))
        .map(|i| {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len = d[0].dhypot(d[1]).max(1e-12);
            (
                [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                // (inwards: to the left)
                [-d[1] / len, d[0] / len],
                len,
            )
        })
        .collect();
    // (of very many, some)
    let step = walls.len().div_ceil(300).max(1);
    let total: f64 = walls.iter().map(|w| w.2).sum();
    let facing: f64 = walls
        .iter()
        .step_by(step)
        .filter(|a| {
            walls.iter().any(|b| {
                a.1[0] * b.1[0] + a.1[1] * b.1[1] < -0.7
                    && (b.0[0] - a.0[0]) * a.1[0] + (b.0[1] - a.0[1]) * a.1[1] > 1e-3
            })
        })
        .map(|w| w.2)
        .sum::<f64>()
        * step as f64;
    facing >= 0.3 * total
}

/// The middle of its area.
fn middle(l: &[[f64; 2]]) -> [f64; 2] {
    let n = l.len();
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (l[i], l[(i + 1) % n]);
        let c = p[0] * q[1] - q[0] * p[1];
        a += c;
        x += (p[0] + q[0]) * c;
        y += (p[1] + q[1]) * c;
    }
    [x / (3.0 * a), y / (3.0 * a)]
}

/// The outline of a pocket open at the part's side, for a tool of radius `r`: its open edges moved
/// out far enough that the tool runs past them, its walls carried on out.
pub(super) fn past_the_side(outline: &[[f64; 2]], open: &[bool], r: f64) -> Vec<[f64; 2]> {
    let n = open.len();
    if n < 3 || outline.len() < n || !open.iter().any(|&o| o) || open.iter().all(|&o| o) {
        return outline.to_vec();
    }
    let far = 1.5 * r + 0.1;
    let normal = |i: usize| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.dhypot(dy).max(1e-12);
        [dy / l, -dx / l]
    };
    let moved = |p: [f64; 2], m: [f64; 2]| [p[0] + far * m[0], p[1] + far * m[1]];
    let mut out = Vec::new();
    for i in 0..n {
        let before = (i + n - 1) % n;
        match (open[before], open[i]) {
            (false, false) => out.push(outline[i]),
            (false, true) => {
                out.push(outline[i]);
                out.push(moved(outline[i], normal(i)));
            }
            (true, false) => {
                out.push(moved(outline[i], normal(before)));
                out.push(outline[i]);
            }
            (true, true) => {
                let (a, b) = (normal(before), normal(i));
                let m = [a[0] + b[0], a[1] + b[1]];
                let l = m[0].dhypot(m[1]);
                if l > 1e-9 {
                    // (a corner's point further, up to twice as far)
                    let s = (2.0 / l).min(2.0) / l;
                    out.push(moved(outline[i], [m[0] * s, m[1] * s]));
                }
            }
        }
    }
    out.push(out[0]);
    out
}
