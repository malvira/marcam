//! The exact stock's mesh: its points on the exact stock, the exact stock's surface all on it, facing
//! out; a foil thinner than its grid there as well, both its sides, out to its rim.

use marcam::dexel::ToolSolid;
use marcam::exact::{Near, Scene, Shape, Solid};
use marcam::exact_mesh::Mesher;
use marcam::exact_patch::Patcher;
use marcam::sim::Segment;
use std::collections::HashMap;

struct Rnd(u64);
impl Rnd {
    fn f(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn cross(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// A mesh: its corners, three a triangle.
fn mesh(sc: &Scene, cut: u32, h: f64) -> Vec<[[f64; 3]; 3]> {
    let m = Mesher::new(sc, cut, h);
    let mut out = Vec::new();
    for c in (0..m.chunks()).filter_map(|c| m.chunk(c)) {
        let p = |i: u32| [0, 1, 2].map(|k| c.pos[3 * i as usize + k] as f64);
        out.extend(c.idx.chunks(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]));
        assert_eq!(c.pos.len(), c.nrm.len());
        assert_eq!(c.pos.len(), 3 * c.op.len());
    }
    out
}

fn distance(p: [f64; 3], t: &[[f64; 3]; 3]) -> f64 {
    let (u, v, w) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0]));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let det = uu * vv - uv * uv;
    if det > 1e-14 {
        let (s, r) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
        if s >= 0.0 && r >= 0.0 && s + r <= 1.0 {
            let q = sub(w, [0, 1, 2].map(|k| s * u[k] + r * v[k]));
            return dot(q, q).sqrt();
        }
    }
    (0..3)
        .map(|k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let e = sub(b, a);
            let s = (dot(sub(p, a), e) / dot(e, e).max(1e-14)).clamp(0.0, 1.0);
            let q = sub(p, [0, 1, 2].map(|i| a[i] + s * e[i]));
            dot(q, q).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The furthest, and the 99th of a hundred, of the exact surface's points (as rays from all round
/// meet it) from the mesh; where a ray meets the mesh first it faces the ray there.
fn off(sc: &Scene, cut: u32, tris: &[[[f64; 3]; 3]], rays: usize, cell: f64) -> (f64, f64, usize) {
    let mut grid: std::collections::HashMap<[i32; 3], Vec<u32>> = std::collections::HashMap::new();
    let key = |v: f64| (v / cell).floor() as i32;
    for (k, t) in tris.iter().enumerate() {
        let lo = [0, 1, 2].map(|c| key(t[0][c].min(t[1][c]).min(t[2][c])));
        let hi = [0, 1, 2].map(|c| key(t[0][c].max(t[1][c]).max(t[2][c])));
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    grid.entry([x, y, z]).or_default().push(k as u32);
                }
            }
        }
    }
    let mut rnd = Rnd(17);
    let mut d = Vec::new();
    let mut back = 0;
    for _ in 0..rays {
        let at = [0, 1, 2].map(|k| sc.shape.lo[k] + (sc.shape.hi[k] - sc.shape.lo[k]) * rnd.f());
        let w = [rnd.f() - 0.5, rnd.f() - 0.5, rnd.f() - 0.5];
        let l = dot(w, w).sqrt();
        let w = w.map(|v| v / l);
        let o = [0, 1, 2].map(|k| at[k] - 200.0 * w[k]);
        let Some(hit) = sc.cast(o, w, cut) else {
            continue;
        };
        let x = [0, 1, 2].map(|k| o[k] + hit.t * w[k]);
        let (mut best, mut n) = (f64::INFINITY, [0.0; 3]);
        for a in -1..=1 {
            for b in -1..=1 {
                for c in -1..=1 {
                    for &k in grid
                        .get(&[key(x[0]) + a, key(x[1]) + b, key(x[2]) + c])
                        .into_iter()
                        .flatten()
                    {
                        let t = &tris[k as usize];
                        let e = distance(x, t);
                        if e < best {
                            (best, n) = (e, cross(sub(t[1], t[0]), sub(t[2], t[0])));
                        }
                    }
                }
            }
        }
        // (well inside a face: it faces as the exact surface does)
        if best < 1e-3 && dot(n, hit.normal) < 0.0 {
            back += 1;
        }
        d.push(best);
    }
    assert!(d.len() > rays / 3, "{}", d.len());
    d.sort_by(f64::total_cmp);
    (d[d.len() - 1], d[d.len() * 99 / 100], back * 1000 / d.len())
}

#[test]
fn the_knobs_mesh_is_its_exact_stock() {
    let job: marcam::Job =
        serde_json::from_str(include_str!("../../../../examples/knob/knob.job.json")).unwrap();
    let tps = marcam::plan_with_mesh(&job, None).unwrap();
    let sc = Scene::of_job(&job, &tps).unwrap();
    // (as the page's workers have it: its pieces in 32 bits, the hierarchy over them again)
    let (pieces, _, _) = sc.packed();
    let tools: Vec<[f64; 4]> = sc
        .tools
        .iter()
        .map(|t| [t.radius, f64::from(t.ball), t.cone, t.tip])
        .collect();
    let sc2 = Scene::of_packed_stock(&sc.stock_json(), &tools, &pieces).unwrap();
    for (cut, what) in [(u32::MAX, "all"), (12_000, "in part"), (0, "none")] {
        let tris = mesh(&sc2, cut, 0.25);
        let (most, p99, back) = off(&sc, cut, &tris, 1500, 0.5);
        eprintln!(
            "{what}: {} triangles, 99% {p99:.4}, most {most:.4}, back {back}",
            tris.len()
        );
        assert!(p99 < 0.03 && most < 0.2, "{what}: {p99} {most}");
        assert!(back < 5, "{what}: {back} of 1000 facing in");
    }
}

/// A block with a slot either side of X 10, leaving a foil `thin` thick between, 5 mm deep.
fn foiled(thin: f64, tilt: f64) -> Scene {
    let r = 1.5;
    let seg = |x: f64, k: usize| Segment {
        from: Some([x - tilt * 8.0, -3.0, -5.0]),
        to: [x + tilt * 8.0, 13.0, -5.0],
        rapid: false,
        tool: Some(1),
        op: k as u16 + 1,
        program: 0,
        move_index: k,
        index_a: Some(0.0),
        a_from: None,
    };
    let c = 1.0 / (1.0 + tilt * tilt).sqrt();
    let (a, b) = (10.0 - (r + 0.5 * thin) / c, 10.0 + (r + 0.5 * thin) / c);
    let segs = [seg(a, 0), seg(b, 1)];
    let (lo, hi) = ([0.0, 0.0, -10.0], [20.0, 10.0, 0.0]);
    let t = Solid::from(ToolSolid {
        radius: r,
        ball: false,
        height: 40.0,
        cone: 0.0,
        tip: 0.0,
    });
    let (tools, pieces) = marcam::exact::pieces(&Near::Box { lo, hi }, &segs, &|_| Some(t), 0.0005);
    Scene::new(Shape::block(lo, hi), tools, pieces)
}

#[test]
fn a_foil_thinner_than_the_grid_is_in_it() {
    for thin in [0.02, 0.05, 0.12] {
        for tilt in [0.0, 0.03, 0.4] {
            let sc = foiled(thin, tilt);
            let tris = mesh(&sc, u32::MAX, 0.2);
            // rays at the foil's sides, and down on its top edge and near it
            let mut rnd = Rnd(3);
            let mut worst = 0.0f64;
            for k in 0..400 {
                let y = 0.1 + 9.8 * rnd.f();
                let z = -0.02 - 4.9 * rnd.f();
                let x = 10.0 + tilt * (y - 5.0);
                let o = if k % 2 == 0 {
                    [x - 1.0, y, z]
                } else {
                    [x + 1.0, y, z]
                };
                let d = [if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0];
                let hit = sc.cast(o, d, u32::MAX).expect("the foil");
                assert!(hit.t < 1.5, "{thin} {tilt}: {}", hit.t);
                let p = [o[0] + d[0] * hit.t, y, z];
                let near = tris
                    .iter()
                    .filter(|t| {
                        (0..3).all(|c| {
                            let v = [t[0][c], t[1][c], t[2][c]];
                            v.iter().any(|q| (q - p[c]).abs() < 0.5)
                        })
                    })
                    .map(|t| distance(p, t))
                    .fold(f64::INFINITY, f64::min);
                worst = worst.max(near);
            }
            eprintln!("foil {thin}, tilted {tilt}: {worst:.4}");
            assert!(worst < 0.06, "foil {thin} tilted {tilt}: {worst}");
        }
    }
}

/// The mesh kept for a playback ([`marcam::exact_patch`]), its chunks in two shares.
struct Kept(Vec<Patcher>, HashMap<u32, Vec<[[f64; 3]; 3]>>);

impl Kept {
    fn new(sc: &Scene, h: f64) -> Kept {
        Kept(
            (0..2).map(|k| Patcher::new(sc, h, k, 2)).collect(),
            HashMap::new(),
        )
    }
    fn take(&mut self, told: Vec<(u32, Option<marcam::exact_mesh::Chunk>)>) {
        for (k, t) in told {
            self.1.remove(&k);
            if let Some(t) = t {
                let p = |i: u32| [0, 1, 2].map(|c| t.pos[3 * i as usize + c] as f64);
                let tris = t.idx.chunks(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]);
                self.1.insert(k, tris.collect());
            }
        }
    }
    fn go(&mut self, sc: &Scene, cut: u32) -> usize {
        let told: Vec<_> = self
            .0
            .iter_mut()
            .flat_map(|p| {
                p.go(sc, cut);
                p.changed(sc)
            })
            .collect();
        let n = told.len();
        self.take(told);
        n
    }
    fn refine(&mut self, sc: &Scene) -> usize {
        let mut n = 0;
        for k in 0..self.0.len() {
            loop {
                let (t, left) = self.0[k].refine(sc);
                n += t.iter().count();
                self.take(t.into_iter().collect());
                if left == 0 {
                    break;
                }
            }
        }
        n
    }
    fn tris(&self) -> Vec<[[f64; 3]; 3]> {
        self.1.values().flatten().copied().collect()
    }
}

#[test]
fn the_mesh_kept_for_a_playback_is_the_exact_stock_wherever_it_goes() {
    let job: marcam::Job =
        serde_json::from_str(include_str!("../../../../examples/knob/knob.job.json")).unwrap();
    let tps = marcam::plan_with_mesh(&job, None).unwrap();
    let sc = Scene::of_job(&job, &tps).unwrap();
    let mut kept = Kept::new(&sc, 0.25);
    kept.go(&sc, 0);
    for cut in [4_000, 12_000] {
        for p in &mut kept.0 {
            p.snapshot(&sc, cut, false);
        }
    }
    let check = |kept: &Kept, cut: u32, what: &str| {
        let (most, p99, back) = off(&sc, cut, &kept.tris(), 1500, 0.5);
        eprintln!("{what}, at {cut}: 99% {p99:.4}, most {most:.4}, back {back}");
        assert!(p99 < 0.03 && most < 0.2, "{what} {cut}: {p99} {most}");
        assert!(back < 5, "{what} {cut}: {back} of 1000 facing in");
    };
    check(&kept, 0, "uncut");
    // on, a little and a lot at a time; back to before a snapshot and on again; to the end
    kept.go(&sc, 5_000);
    for k in 1..60 {
        let n = kept.go(&sc, 5_000 + 7 * k);
        assert!(n < 60, "{n} chunks for seven moves");
    }
    check(&kept, 5_413, "on");
    kept.go(&sc, 12_500);
    check(&kept, 12_500, "further on");
    kept.go(&sc, 3_000);
    check(&kept, 3_000, "back");
    kept.go(&sc, 12_100);
    check(&kept, 12_100, "on again");
    kept.go(&sc, u32::MAX);
    check(&kept, u32::MAX, "the end");
    let n = kept.refine(&sc);
    check(&kept, u32::MAX, "its foils finer");
    eprintln!("{n} refined");
}

#[test]
fn the_mesh_kept_for_a_playback_has_the_foils() {
    for thin in [0.02, 0.05, 0.12] {
        let sc = foiled(thin, 0.03);
        let mut kept = Kept::new(&sc, 0.2);
        kept.go(&sc, 1);
        kept.go(&sc, 2);
        assert!(kept.refine(&sc) > 0);
        assert_eq!(kept.refine(&sc), 0);
        let tris = kept.tris();
        let mut rnd = Rnd(3);
        let mut worst = 0.0f64;
        for k in 0..400 {
            let (y, z) = (0.1 + 9.8 * rnd.f(), -0.02 - 4.9 * rnd.f());
            let x = 10.0 + 0.03 * (y - 5.0);
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            let o = [x + s, y, z];
            let hit = sc.cast(o, [-s, 0.0, 0.0], u32::MAX).expect("the foil");
            let p = [o[0] - s * hit.t, y, z];
            let near = tris.iter().map(|t| distance(p, t));
            worst = worst.max(near.fold(f64::INFINITY, f64::min));
        }
        eprintln!("foil {thin}: {worst:.4}");
        assert!(worst < 0.06, "foil {thin}: {worst}");
    }
}
