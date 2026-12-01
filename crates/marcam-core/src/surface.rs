//! Picking a surface finer than the part's faces ([`crate::geometry::face_regions`], split at
//! sharp edges only: a blade and the hub it runs into are one face). How much the part turns
//! at each triangle's edges, patches split where it turns, and a set of triangles kept in a
//! project as one face id (`tri:...`), painted, grown or picked patch by patch.

use crate::det::Det;
use crate::mesh::{cross, sub, Mesh};

/// What a face id of painted triangles starts with.
pub const PAINTED: &str = "tri:";
/// ... and of those of a picked feature that are only part of a face (a pocket whose rim is rounded
/// over into the top): set by picking, not painted.
pub const PICKED: &str = "pick:";

/// Whether a face id is a set of triangles (painted, or a picked feature's).
pub fn is_triangles(id: &str) -> bool {
    id.starts_with(PAINTED) || id.starts_with(PICKED)
}

/// [`painted_id`] of a picked feature's triangles.
pub fn picked_id(on: &[bool]) -> String {
    painted_id(on).replacen(PAINTED, PICKED, 1)
}

/// The id of a set of triangles (`on`: each of the part's, in order): how many triangles the part
/// has, then by turns how many are out and in, in base 36.
pub fn painted_id(on: &[bool]) -> String {
    let mut out = format!("{PAINTED}{}:", on.len());
    let mut runs: Vec<String> = Vec::new();
    let (mut now, mut n) = (false, 0usize);
    for &b in on {
        if b != now {
            runs.push(base36(n));
            (now, n) = (b, 0);
        }
        n += 1;
    }
    if now {
        runs.push(base36(n));
    }
    out.push_str(&runs.join("."));
    out
}

fn base36(mut n: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[n % 36]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// The triangles of a painted face id on a part of `count` triangles; None: not such an id.
pub fn painted(id: &str, count: usize) -> Option<Result<Vec<usize>, String>> {
    let (n, runs) = id
        .strip_prefix(PAINTED)
        .or_else(|| id.strip_prefix(PICKED))?
        .split_once(':')?;
    let of: usize = match n.parse() {
        Ok(n) => n,
        Err(_) => return Some(Err("a painted surface that cannot be read".into())),
    };
    if of != count {
        return Some(Err(format!(
            "the painted surface is of a part of {of} triangles, this one has {count}: paint it again"
        )));
    }
    let (mut at, mut on) = (0usize, false);
    let mut out = Vec::new();
    for r in runs.split('.').filter(|r| !r.is_empty()) {
        let Ok(k) = usize::from_str_radix(r, 36) else {
            return Some(Err("a painted surface that cannot be read".into()));
        };
        if k > count - at {
            return Some(Err("a painted surface past the part's triangles".into()));
        }
        if on {
            out.extend(at..at + k);
        }
        at += k;
        on = !on;
    }
    Some(Ok(out))
}

/// The triangles next to each other, and how much the part turns there.
pub struct Surface {
    /// Each triangle's three neighbours (over the edge from its corner k to the next; -1: none, or
    /// more than one).
    pub next: Vec<i32>,
    /// How much the part turns over that edge (degrees): its own angle, or (on a fillet, many
    /// small turns) what it adds up to over [`Surface::window`].
    pub turn: Vec<f32>,
    /// Each triangle's normal, smoothed over its neighbours (not over sharp edges).
    pub normal: Vec<[f64; 3]>,
    /// The length the part's turning is added up over (mm): a hundredth of the part's size.
    pub window: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The angle between two unit vectors (degrees; by the sine near 0, where a cosine has no digits).
fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    let s = cross(a, b);
    dot(s, s).sqrt().datan2(dot(a, b)).to_degrees()
}

/// The normals are not smoothed over an edge sharper than this (degrees).
const SHARP: f64 = 20.0;
/// How often they are.
const SMOOTH: usize = 2;

impl Surface {
    pub fn of(mesh: &Mesh) -> Surface {
        let n = mesh.triangles.len();
        let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
        let size = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
        let window = (0.01 * size).max(1e-6);
        // the corners, numbered by where they are
        let mut of: std::collections::HashMap<[i64; 3], u32> = std::collections::HashMap::new();
        let mut corner = Vec::with_capacity(3 * n);
        for t in &mesh.triangles {
            for p in t {
                let k = p.map(|v| (v * 1e4).round() as i64);
                let next = of.len() as u32;
                corner.push(*of.entry(k).or_insert(next));
            }
        }
        // the edges: the two triangles that share each
        let mut edges: std::collections::HashMap<(u32, u32), [i32; 2]> =
            std::collections::HashMap::new();
        for i in 0..n {
            for e in 0..3 {
                let (a, b) = (corner[3 * i + e], corner[3 * i + (e + 1) % 3]);
                if a == b {
                    continue;
                }
                let at = (3 * i + e) as i32;
                let v = edges.entry((a.min(b), a.max(b))).or_insert([-1, -1]);
                // (a third triangle on one edge: none of them go on over it)
                *v = match *v {
                    [-1, -1] => [at, -1],
                    [p, -1] => [p, at],
                    _ => [-2, -2],
                };
            }
        }
        let mut next = vec![-1i32; 3 * n];
        for v in edges.values() {
            if v[0] >= 0 && v[1] >= 0 {
                next[v[0] as usize] = v[1] / 3;
                next[v[1] as usize] = v[0] / 3;
            }
        }
        let raw: Vec<([f64; 3], f64)> = mesh
            .triangles
            .iter()
            .map(|t| {
                let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                let l = dot(c, c).sqrt();
                (
                    if l > 1e-15 {
                        c.map(|v| v / l)
                    } else {
                        [0.0; 3]
                    },
                    0.5 * l,
                )
            })
            .collect();
        let mut turn = vec![0f32; 3 * n];
        for i in 0..n {
            for e in 0..3 {
                let j = next[3 * i + e];
                if j >= 0 && raw[i].1 > 0.0 && raw[j as usize].1 > 0.0 {
                    turn[3 * i + e] = angle(raw[i].0, raw[j as usize].0) as f32;
                }
            }
        }
        // the normals smoothed, over edges that are not sharp
        let mut normal: Vec<[f64; 3]> = raw.iter().map(|r| r.0).collect();
        for _ in 0..SMOOTH {
            normal = (0..n)
                .map(|i| {
                    let mut s = normal[i].map(|v| v * raw[i].1);
                    for e in 0..3 {
                        let j = next[3 * i + e];
                        if j >= 0 && (turn[3 * i + e] as f64) < SHARP {
                            let j = j as usize;
                            for k in 0..3 {
                                s[k] += normal[j][k] * raw[j].1;
                            }
                        }
                    }
                    let l = dot(s, s).sqrt();
                    if l > 1e-15 {
                        s.map(|v| v / l)
                    } else {
                        normal[i]
                    }
                })
                .collect();
        }
        let middle = |i: usize| {
            let t = &mesh.triangles[i];
            [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0)
        };
        for i in 0..n {
            for e in 0..3 {
                let j = next[3 * i + e];
                if j < 0 || (turn[3 * i + e] as f64) >= SHARP {
                    continue;
                }
                let j = j as usize;
                let d = sub(middle(i), middle(j));
                let d = dot(d, d).sqrt();
                // (smaller triangles than the window: as much again for each that fits in it)
                if d > 1e-9 && d < window {
                    let t = angle(normal[i], normal[j]) * window / d;
                    turn[3 * i + e] = turn[3 * i + e].max(t.min(180.0) as f32);
                }
            }
        }
        Surface {
            next,
            turn,
            normal,
            window,
        }
    }

    /// The part split into patches: none goes on over an edge where the part turns more than
    /// `edge` degrees, and none turns more than `spread` from where it began. Each triangle's
    /// patch (0, 1, ... from the flattest), and how many.
    pub fn patches(&self, mesh: &Mesh, edge: f64, spread: f64) -> (Vec<u32>, usize) {
        let n = self.normal.len();
        let cos = spread.clamp(0.0, 180.0).to_radians().dcos();
        // begun where it turns least
        let worst = |i: usize| (0..3).map(|e| self.turn[3 * i + e]).fold(0f32, f32::max);
        let mut seeds: Vec<(i64, u32)> = (0..n)
            .map(|i| ((worst(i) as f64 * 4.0).round() as i64, i as u32))
            .collect();
        seeds.sort_unstable();
        const NONE: u32 = u32::MAX;
        let mut of = vec![NONE; n];
        let mut count = 0usize;
        let mut todo = std::collections::VecDeque::new();
        for (_, s) in seeds {
            if of[s as usize] != NONE {
                continue;
            }
            let began = self.normal[s as usize];
            of[s as usize] = count as u32;
            todo.push_back(s as usize);
            while let Some(i) = todo.pop_front() {
                for e in 0..3 {
                    let j = self.next[3 * i + e];
                    if j < 0 || of[j as usize] != NONE || self.turn[3 * i + e] as f64 > edge {
                        continue;
                    }
                    let j = j as usize;
                    if dot(self.normal[j], began) < cos {
                        continue;
                    }
                    of[j] = count as u32;
                    todo.push_back(j);
                }
            }
            count += 1;
        }
        self.merge_slivers(mesh, &mut of, &mut count);
        (of, count)
    }

    /// Patches too small to click joined to the neighbour they share the most edge with.
    fn merge_slivers(&self, mesh: &Mesh, of: &mut [u32], count: &mut usize) {
        let area: Vec<f64> = mesh
            .triangles
            .iter()
            .map(|t| {
                let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                0.5 * dot(c, c).sqrt()
            })
            .collect();
        let small = self.window * self.window;
        for _ in 0..12 {
            let mut total = vec![0.0; *count];
            for (i, &p) in of.iter().enumerate() {
                total[p as usize] += area[i];
            }
            let mut shared: std::collections::BTreeMap<(u32, u32), f64> =
                std::collections::BTreeMap::new();
            for i in 0..of.len() {
                if total[of[i] as usize] >= small {
                    continue;
                }
                for e in 0..3 {
                    let j = self.next[3 * i + e];
                    if j >= 0 && of[j as usize] != of[i] {
                        let t = &mesh.triangles[i];
                        let d = sub(t[e], t[(e + 1) % 3]);
                        // (over a smooth edge rather than a sharp one)
                        let much = if (self.turn[3 * i + e] as f64) < SHARP {
                            10.0
                        } else {
                            1.0
                        };
                        *shared.entry((of[i], of[j as usize])).or_insert(0.0) +=
                            much * dot(d, d).sqrt();
                    }
                }
            }
            let mut to: std::collections::BTreeMap<u32, (f64, u32)> =
                std::collections::BTreeMap::new();
            for ((p, q), len) in shared {
                // (into one that is bigger: never round and round)
                if (total[q as usize], q) <= (total[p as usize], p) {
                    continue;
                }
                let b = to.entry(p).or_insert((0.0, q));
                if len > b.0 {
                    *b = (len, q);
                }
            }
            if to.is_empty() {
                break;
            }
            for p in of.iter_mut() {
                let mut q = *p;
                while let Some(&(_, r)) = to.get(&q) {
                    q = r;
                }
                *p = q;
            }
            // numbered again
            let mut new: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
            for p in of.iter_mut() {
                let k = new.len() as u32;
                *p = *new.entry(*p).or_insert(k);
            }
            *count = new.len();
        }
    }

    /// The triangles reached from `from` without going over an edge where the part turns more
    /// than `edge` degrees.
    pub fn grow(&self, from: usize, edge: f64) -> Vec<bool> {
        let mut on = vec![false; self.normal.len()];
        let mut todo = vec![from];
        on[from] = true;
        while let Some(i) = todo.pop() {
            for e in 0..3 {
                let j = self.next[3 * i + e];
                if j >= 0 && !on[j as usize] && self.turn[3 * i + e] as f64 <= edge {
                    on[j as usize] = true;
                    todo.push(j as usize);
                }
            }
        }
        on
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Profile;

    /// A shaft with a fillet (radius 1) up to a flange.
    fn shaft() -> Mesh {
        let mut points = vec![[-20.0, 5.0], [-11.0, 5.0]];
        for k in 1..=20 {
            let t = k as f64 / 20.0 * std::f64::consts::FRAC_PI_2;
            points.push([-11.0 + t.sin(), 6.0 - t.cos()]);
        }
        points.extend([[-10.0, 12.0], [0.0, 12.0]]);
        Mesh::revolve(
            &Profile {
                points,
                beyond_front: None,
            },
            180,
        )
    }

    fn at(m: &Mesh, x: f64, r: f64) -> usize {
        let d = |t: &crate::mesh::Triangle| {
            let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
            (c[0] - x).abs() + (c[1].hypot(c[2]) - r).abs()
        };
        (0..m.triangles.len())
            .min_by(|&a, &b| d(&m.triangles[a]).total_cmp(&d(&m.triangles[b])))
            .unwrap()
    }

    #[test]
    fn a_painted_set_is_kept_and_read_back() {
        for on in [
            vec![true, true, false, true, false],
            vec![false, false, false],
            vec![true],
            (0..1000)
                .map(|k| k % 7 < 3 || k > 900)
                .collect::<Vec<bool>>(),
        ] {
            let id = painted_id(&on);
            let back = painted(&id, on.len()).unwrap().unwrap();
            let want: Vec<usize> = (0..on.len()).filter(|&k| on[k]).collect();
            assert_eq!(back, want, "{id}");
            // another part's: said
            assert!(painted(&id, on.len() + 1).unwrap().is_err());
        }
        assert!(painted("f0123", 5).is_none());
        assert!(painted("tri:5:zz", 5).unwrap().is_err());
        assert!(painted("tri:5:!", 5).unwrap().is_err());
    }

    #[test]
    fn a_fillet_is_an_edge_where_its_triangles_turn_little() {
        let m = shaft();
        // one face, all of it, at 30 degrees but the ends
        let (faces, _) = crate::geometry::face_regions(&m, 30.0);
        assert!(
            faces.iter().any(|f| f.x[0] < -19.9 && f.r[1] > 11.9),
            "{faces:?}"
        );
        let s = Surface::of(&m);
        let (cyl, fillet, flange) = (at(&m, -15.0, 5.0), at(&m, -10.3, 5.3), at(&m, -10.0, 9.0));
        // the shaft grows to the fillet and not over it
        let g = s.grow(cyl, 8.0);
        assert!(g[cyl] && !g[fillet] && !g[flange]);
        assert!(g.iter().filter(|b| **b).count() >= 360);
        // further, with a wider angle
        let g = s.grow(cyl, 60.0);
        assert!(g[fillet] && g[flange]);
        // patches: the same three apart
        let (of, n) = s.patches(&m, 8.0, 180.0);
        assert!(of[cyl] != of[fillet] && of[cyl] != of[flange] && of[fillet] != of[flange]);
        assert!(n >= 5, "{n}");
        // a smaller spread cuts the shaft round into pieces
        let (of2, n2) = s.patches(&m, 8.0, 30.0);
        assert!(n2 > n + 3, "{n2} {n}");
        let round: std::collections::HashSet<u32> = (0..of2.len())
            .filter(|&k| g[k] && of[k] == of[cyl])
            .map(|k| of2[k])
            .collect();
        assert!((6..=18).contains(&round.len()), "{}", round.len());
        // the same on another run
        assert_eq!(s.patches(&m, 8.0, 30.0).0, of2);
    }

    #[test]
    fn an_empty_part_has_none() {
        let s = Surface::of(&Mesh::default());
        assert_eq!(s.patches(&Mesh::default(), 10.0, 30.0).1, 0);
    }
}
