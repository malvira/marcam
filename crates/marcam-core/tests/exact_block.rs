//! The exact view's stock in a vise: a block or a bar lying or standing in it, and what a setup
//! before left, turned and moved as it was carried. What it says is empty is what the moves
//! themselves clear (worked out here from the cutters' own profiles, without its pieces), and a
//! ray stops where that begins.

use marcam::carry::{carry_stock, Carried};
use marcam::dropcutter::Cutter;
use marcam::exact::{Frame, Scene, Shape, Solid};
use marcam::job::Job;
use marcam::project::Project;
use marcam::sim::Segment;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Rnd(u64);
impl Rnd {
    fn f(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
    fn within(&mut self, lo: [f64; 3], hi: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * self.f())
    }
}

/// How far outside the cut of `segs` a point is (below 0: cleared): along each move the
/// least.
fn cleared(segs: &[Segment], cutter: &dyn Fn(u32) -> Option<Cutter>, x: [f64; 3]) -> f64 {
    let mut best = f64::INFINITY;
    for s in segs.iter().filter(|s| !s.rapid) {
        let (Some(a), Some(c)) = (s.from, s.tool.and_then(cutter)) else {
            continue;
        };
        let r = c.radius();
        let far = (0..2)
            .any(|k| x[k] < a[k].min(s.to[k]) - r - 0.1 || x[k] > a[k].max(s.to[k]) + r + 0.1);
        if far {
            continue;
        }
        let f = |u: f64| {
            let p = [0, 1, 2].map(|k| a[k] + (s.to[k] - a[k]) * u);
            let d = ((x[0] - p[0]).powi(2) + (x[1] - p[1]).powi(2)).sqrt();
            // (a flat's wall and floor, a point on the rim of anything else)
            (d - r).max(c.height(d.min(r)) - (x[2] - p[2]))
        };
        // (the deepest of many places, then between its neighbours)
        let n = 64;
        let k = (0..=n)
            .min_by(|&i, &j| f(i as f64 / n as f64).total_cmp(&f(j as f64 / n as f64)))
            .unwrap() as f64;
        let (mut lo, mut hi) = (
            ((k - 1.0) / n as f64).max(0.0),
            ((k + 1.0) / n as f64).min(1.0),
        );
        for _ in 0..60 {
            let (u, v) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if f(u) < f(v) {
                hi = v;
            } else {
                lo = u;
            }
        }
        best = best.min(f(lo)).min(f(0.0)).min(f(1.0));
    }
    best
}

fn held(sc: &Scene, x: [f64; 3], cut: u32) -> bool {
    let mut h = false;
    sc.query(x, cut, &mut |i| {
        h |= sc.held(&sc.pieces[i], x, 1e-9).is_some();
    });
    h
}

/// Rays from all round: up to where each stops there is no stock, and just past it there is.
fn rays_stop_at_the_stock(sc: &Scene, cut: u32, solid: &dyn Fn([f64; 3]) -> Option<bool>) -> usize {
    let mut rnd = Rnd(11);
    let (lo, hi) = (sc.shape.lo, sc.shape.hi);
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
    let mut hits = 0;
    for _ in 0..600 {
        let at = rnd.within(lo, hi);
        let dir = [rnd.f() - 0.5, rnd.f() - 0.5, rnd.f() - 0.5];
        let l = dir.iter().map(|v| v * v).sum::<f64>().sqrt();
        let d = dir.map(|v| v / l);
        let o = [0, 1, 2].map(|k| at[k] - 3.0 * size * d[k]);
        let on = |t: f64| [0, 1, 2].map(|k| o[k] + t * d[k]);
        let h = sc.cast(o, d, cut);
        let end = h.as_ref().map_or(6.0 * size, |h| h.t);
        for _ in 0..40 {
            let t = end * rnd.f();
            if solid(on(t)) == Some(true) && t < end - 2e-3 {
                panic!("through stock at {:?} on the way to {end}", on(t));
            }
        }
        if let Some(h) = h {
            hits += 1;
            // (a graze aside: nothing said so near an edge)
            let inside = (1..=8)
                .filter_map(|k| solid(on(h.t + 4e-3 * k as f64)))
                .next();
            if inside == Some(false) {
                // a sliver thinner than that at most: the hit itself is on the stock's surface
                assert!(
                    (1..200).any(|k| solid(on(h.t + 2e-5 * k as f64)) != Some(false)),
                    "stopped at nothing: {:?} along {d:?}",
                    on(h.t)
                );
            }
            let n: f64 = (0..3).map(|k| h.normal[k] * d[k]).sum();
            assert!(
                n < 1e-6,
                "its normal away from the ray: {n} {:?} at {:?} along {d:?}, {:?}",
                h.normal,
                on(h.t),
                h.piece
                    .map(|i| (sc.pieces[i], sc.tools[sc.pieces[i].tool as usize]))
            );
        }
    }
    hits
}

fn jobs(v: &Value, dir: &Path) -> Vec<(String, Job)> {
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(dir).ok()).unwrap()
}

fn plate() -> (Value, PathBuf) {
    let text = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    (
        serde_json::to_value(&p).unwrap(),
        root().join("examples/plate"),
    )
}

fn planned(job: &Job, dir: &Path) -> Vec<marcam::Toolpath> {
    let m = marcam::load_mesh(job, dir).ok().flatten();
    marcam::plan_with_mesh(job, m.as_ref()).unwrap()
}

#[test]
fn the_plates_block_is_cut_where_its_moves_go() {
    let (v, dir) = plate();
    let js = jobs(&v, &dir);
    let job = &js[0].1;
    let tps = planned(job, &dir);
    let sc = Scene::of_job(job, &tps).unwrap();
    let segs = marcam::sim3::segments3(&tps);
    let cutter = |t: u32| {
        job.tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    assert!(sc.pieces.len() > 100);
    assert_eq!(sc.base, 0);
    let mut rnd = Rnd(5);
    let (lo, hi) = (sc.shape.lo, sc.shape.hi);
    let n = segs.len();
    let mut counts = [0; 2];
    for cut in [n, n / 2, n / 5, 0] {
        let solid = |x: [f64; 3]| -> Option<bool> {
            if !sc.shape.holds(x) {
                return Some(false);
            }
            let c = cleared(&segs[..cut], &cutter, x);
            (c.abs() > 1e-4).then_some(c > 0.0)
        };
        for _ in 0..1500 {
            let x = rnd.within(lo, hi);
            if let Some(s) = solid(x) {
                assert_eq!(held(&sc, x, cut as u32), !s, "cut {cut} at {x:?}");
                counts[s as usize] += 1;
            }
        }
        assert!(rays_stop_at_the_stock(&sc, cut as u32, &solid) > 300);
    }
    assert!(counts[0] > 200 && counts[1] > 200, "{counts:?}");
}

#[test]
fn every_cutters_profile_is_the_heightmaps() {
    // flat, ball, V and tapered ball, level, ramping and plunging
    let cutters = [
        Cutter::Flat { radius: 1.5 },
        Cutter::Ball { radius: 2.0 },
        Cutter::Cone {
            radius: 1.6,
            half_angle: 30f64.to_radians(),
        },
        Cutter::TaperedBall {
            tip_radius: 1.0,
            half_angle: 5f64.to_radians(),
            radius: 1.5875,
        },
        Cutter::TaperedBall {
            tip_radius: 0.25,
            half_angle: 20f64.to_radians(),
            radius: 3.0,
        },
        Cutter::TaperedBall {
            tip_radius: 1.0,
            half_angle: 0.0,
            radius: 1.0,
        },
    ];
    let (lo, hi) = ([0.0, 0.0, -20.0], [40.0, 30.0, 0.0]);
    for (ci, c) in cutters.iter().enumerate() {
        let mut rnd = Rnd(100 + ci as u64);
        let segs: Vec<Segment> = (0..12)
            .map(|k| {
                let mut a = rnd.within([-3.0, -3.0, -12.0], [43.0, 33.0, 1.0]);
                let mut b = rnd.within([-3.0, -3.0, -12.0], [43.0, 33.0, 1.0]);
                match k % 3 {
                    0 => b[2] = a[2],
                    1 => {
                        b[0] = a[0];
                        b[1] = a[1];
                        a[2] = 2.0;
                    }
                    _ => {}
                }
                Segment {
                    from: Some(a),
                    to: b,
                    rapid: false,
                    tool: Some(1),
                    op: 1,
                    program: 0,
                    move_index: k,
                    index_a: Some(0.0),
                    a_from: None,
                }
            })
            .collect();
        let near = marcam::exact::Near::Box { lo, hi };
        let (tools, pieces) =
            marcam::exact::pieces(&near, &segs, &|_| Some(Solid::of_cutter(c)), 0.0005);
        let sc = Scene::new(Shape::block(lo, hi), tools, pieces);
        let solid = |x: [f64; 3]| -> Option<bool> {
            if !sc.shape.holds(x) {
                return Some(false);
            }
            let d = cleared(&segs, &|_| Some(*c), x);
            (d.abs() > 1e-4).then_some(d > 0.0)
        };
        let mut counts = [0; 2];
        for _ in 0..4000 {
            let x = rnd.within(lo, hi);
            if let Some(s) = solid(x) {
                assert_eq!(held(&sc, x, 99), !s, "{c:?} at {x:?}");
                counts[s as usize] += 1;
            }
        }
        assert!(counts[0] > 150 && counts[1] > 1000, "{c:?} {counts:?}");
        assert!(rays_stop_at_the_stock(&sc, 99, &solid) > 400);
        // where a move cut: the normal the moves' own envelope has there (out of the stock)
        let grad = |x: [f64; 3]| {
            let at = |k: usize, e: f64| {
                let mut y = x;
                y[k] += e;
                cleared(&segs, &|_| Some(*c), y)
            };
            let g = [0, 1, 2].map(|k| at(k, -2e-5) - at(k, 2e-5));
            let l = g.iter().map(|v| v * v).sum::<f64>().sqrt();
            g.map(|v| v / l)
        };
        let (mut same, mut looked) = (0, 0);
        for _ in 0..800 {
            let at = rnd.within(lo, [40.0, 30.0, -1.0]);
            let o = [100.0 * rnd.f() - 30.0, 100.0 * rnd.f() - 30.0, 60.0];
            let d = [0, 1, 2].map(|k| at[k] - o[k]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
            let d = d.map(|v| v / l);
            let Some(h) = sc.cast(o, d, 99).filter(|h| h.piece.is_some()) else {
                continue;
            };
            let g = grad([0, 1, 2].map(|k| o[k] + d[k] * h.t));
            looked += 1;
            same += ((0..3).map(|k| g[k] * h.normal[k]).sum::<f64>() > 0.9994) as usize;
        }
        assert!(
            looked > 60 && same * 100 >= looked * 97,
            "{c:?}: {same} of {looked}"
        );
        // through the cells known empty, the same
        let g = sc.grid(0.5);
        for _ in 0..300 {
            let at = rnd.within(lo, hi);
            let o = [60.0, -30.0, 50.0];
            let d = [0, 1, 2].map(|k| at[k] - o[k]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
            let d = d.map(|v| v / l);
            let (a, b) = (
                sc.cast(o, d, 99).map(|h| h.t),
                sc.cast_through(Some(&g), o, d, 99).map(|h| h.t),
            );
            match (a, b) {
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-5, "{a} {b}"),
                (None, None) => {}
                _ => panic!("{a:?} {b:?}"),
            }
        }
    }
}

#[test]
fn a_bar_in_the_vise_is_its_own_shape() {
    let (v, dir) = plate();
    let base = jobs(&v, &dir)[0].1.clone();
    for (section, flats) in [
        (Value::Null, 0),
        (
            json!({"kind": "polygon", "sides": 6, "across_flats": 18.0, "angle": 10.0}),
            6,
        ),
        (
            json!({"kind": "rect", "width": 22.0, "height": 12.0, "angle": 25.0}),
            4,
        ),
    ] {
        let mut stock = base.stock.clone();
        stock.length = 50.0;
        stock.section = serde_json::from_value(section).unwrap();
        stock.radius = stock.section.map_or(10.0, |s| s.corner_radius());
        for along in ["x", "y", "z"] {
            let (sb, axis) = stock.lying_along(Some(along)).unwrap();
            let mut job = base.clone();
            job.stock = stock.clone();
            job.stock_box = Some(sb);
            job.stock_axis = Some(axis);
            job.stock_along = (along != "x").then(|| along.to_string());
            let s = Shape::of_job(&job).unwrap();
            assert_eq!(s.planes.len(), 2 + flats);
            assert_eq!(s.round.is_some(), flats == 0);
            // against the section's own radius at each angle
            let mut rnd = Rnd(3);
            let mut counts = [0; 2];
            for _ in 0..3000 {
                let x = rnd.within(sb.min, sb.max);
                let (y, z) = match along {
                    "x" => (x[1] - axis[0], x[2] - axis[1]),
                    "y" => (x[0] - axis[0], x[2] - axis[1]),
                    _ => (x[0] - axis[0], x[1] - axis[1]),
                };
                let edge = stock.radius_at(z.atan2(y));
                let r = (y * y + z * z).sqrt();
                if (r - edge).abs() > 1e-6 {
                    assert_eq!(s.holds(x), r < edge, "{along} {x:?}");
                    counts[(r < edge) as usize] += 1;
                }
            }
            assert!(counts[1] > 800 && counts[0] > 100, "{counts:?}");
            // and what a ray meets is its inside
            for _ in 0..500 {
                let at = rnd.within(sb.min, sb.max);
                let o = [90.0 * (rnd.f() - 0.3), -70.0, 60.0];
                let d = [0, 1, 2].map(|k| at[k] - o[k]);
                let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
                let d = d.map(|v| v / l);
                let on = |t: f64| [0, 1, 2].map(|k| o[k] + d[k] * t);
                match s.span(o, d) {
                    Some((a, b, n)) => {
                        assert!(s.holds(on(0.5 * (a + b))));
                        assert!(!s.holds(on(a - 1e-5)) && !s.holds(on(b + 1e-5)));
                        assert!(n[0] * d[0] + n[1] * d[1] + n[2] * d[2] < 0.0);
                    }
                    None => assert!(!s.holds(at)),
                }
            }
        }
    }
}

/// The plate, then `second` as its second setup.
fn plate_then(second: &dyn Fn(&mut Value)) -> (Vec<(String, Job)>, PathBuf) {
    let (mut v, dir) = plate();
    let s1 = v["setups"][0].clone();
    let keep: Vec<Value> = s1["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["type"] == "face" || o["type"] == "pocket")
        .cloned()
        .collect();
    let ids: Vec<Value> = keep.iter().map(|o| o["id"].clone()).collect();
    v["setups"][0]["operations"] = json!(keep);
    v["setups"][0]["outputs"] = json!([{"name": "top", "title": "top", "operations": ids}]);
    let mut s2 = s1.clone();
    s2["id"] = json!("second");
    s2["operations"] = json!([{"id": "b1", "type": "face", "tool": 1, "depth": 0.5, "step_down": 0.5, "stepover": 0.6, "feed": 300.0, "plunge_feed": 60.0}]);
    s2["outputs"] = json!([{"name": "b", "title": "b", "operations": ["b1"]}]);
    second(&mut s2);
    v["setups"] = json!([v["setups"][0], s2]);
    let mut js = jobs(&v, &dir);
    let meshes = |j: &Job| marcam::load_mesh(j, &dir).ok().flatten();
    carry_stock(&mut js, &meshes, None).unwrap();
    (js, dir)
}

/// What was carried in is what the setup before left, at its place: every point stock or not as
/// it was there, with nothing cut here; and with everything cut here, less of it, never more.
fn carried_as_it_was_left(js: &[(String, Job)], dir: &Path) -> (Scene, Vec<marcam::Toolpath>) {
    let (a, b) = (&js[0].1, &js[1].1);
    let before = b.before.as_ref().expect("what cut it");
    let one = Scene::of_job(a, &before.toolpaths).unwrap();
    let tps = planned(b, dir);
    let two = Scene::of_job(b, &tps).unwrap();
    assert_eq!(two.base, 1);
    let f = Frame::of_carry(&before.carry);
    let mut rnd = Rnd(21);
    let mut counts = [0; 2];
    let grow = |v: [f64; 3], d: f64| v.map(|x| x + d);
    for _ in 0..4000 {
        let x = rnd.within(grow(one.shape.lo, -0.5), grow(one.shape.hi, 0.5));
        let y = f.at(x);
        let was = one.shape.holds(x) && !held(&one, x, u32::MAX);
        let is = two.shape.holds(y) && !held(&two, y, 1);
        // (a hair either way at a surface)
        let sure = (0..3).all(|k| {
            [-1e-5, 1e-5].iter().all(|e| {
                let mut z = x;
                z[k] += e;
                (one.shape.holds(z) && !held(&one, z, u32::MAX)) == was
            })
        });
        if sure {
            assert_eq!(was, is, "{x:?} -> {y:?}");
            counts[was as usize] += 1;
            let after = two.shape.holds(y) && !held(&two, y, u32::MAX);
            assert!(!after || is);
        }
    }
    assert!(counts[0] > 100 && counts[1] > 500, "{counts:?}");
    // and the rays: the same ones, the same distances, normals turned
    for _ in 0..500 {
        let at = rnd.within(one.shape.lo, one.shape.hi);
        let o = [
            -80.0 + 200.0 * rnd.f(),
            -90.0,
            if rnd.f() < 0.5 { 70.0 } else { -70.0 },
        ];
        let d = [0, 1, 2].map(|k| at[k] - o[k]);
        let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        let d = d.map(|v| v / l);
        let (p, q) = (one.cast(o, d, u32::MAX), two.cast(f.at(o), f.dir(d), 1));
        match (p, q) {
            (Some(p), Some(q)) => {
                assert!((p.t - q.t).abs() < 1e-5, "{} {}", p.t, q.t);
                let n = f.dir(p.normal);
                assert!((0..3).all(|k| (n[k] - q.normal[k]).abs() < 1e-3));
                // (what was cut before shows as the stock it came as)
                assert!(q.piece.is_none_or(|i| two.pieces[i].op == 0));
            }
            (None, None) => {}
            (p, q) => {
                // (an edge grazed)
                assert!(p.is_some() || q.is_some());
                counts[0] += 1;
                assert!(counts[0] < 1_000_000);
            }
        }
    }
    (two, tps)
}

/// The carried columns (sampled, as planned from) against the exact stock: each one's top.
/// (Within `wide` of its middle across Y: the samples of a bar's sides are coarse.)
fn tops_agree(js: &[(String, Job)], two: &Scene, off: f64, wide: f64) {
    let b = &js[1].1;
    let sb = b.stock_box.unwrap();
    let c = b.carried.as_deref().unwrap();
    assert!(matches!(c, Carried::Block { .. }));
    let h = c.heightmap(&sb, 0.5).unwrap();
    let (mut near, mut all) = (0, 0);
    for j in (1..h.ny - 1).step_by(5) {
        for i in (1..h.nx - 1).step_by(5) {
            let (x, y) = h.centre(i, j);
            let top = h.z[j * h.nx + i];
            if top <= h.bottom + 1e-6 || (y - 0.5 * (sb.min[1] + sb.max[1])).abs() > wide {
                continue;
            }
            let hit = two.cast([x, y, 100.0], [0.0, 0.0, -1.0], 1);
            all += 1;
            near += hit.is_some_and(|k| (100.0 - k.t - top).abs() < off) as usize;
        }
    }
    assert!(all > 50 && near * 100 >= all * 95, "{near} of {all}");
}

#[test]
fn the_plate_turned_over_is_carried_exact() {
    let (js, dir) = plate_then(&|s| {
        s["stock"] = json!({"shape": "from_previous", "turn": "y180"});
    });
    let (two, _) = carried_as_it_was_left(&js, &dir);
    tops_agree(&js, &two, 0.05, 99.0);
}

#[test]
fn the_plate_stood_on_its_end_is_carried_exact() {
    let (js, dir) = plate_then(&|s| {
        s["stock"] = json!({"shape": "from_previous", "rotate": [0.0, 90.0, 0.0]});
    });
    let (two, _) = carried_as_it_was_left(&js, &dir);
    tops_agree(&js, &two, 0.1, 99.0);
}

#[test]
fn the_plate_turned_by_a_slant_is_carried_exact() {
    let (js, dir) = plate_then(&|s| {
        s["stock"] = json!({"shape": "from_previous", "rotate": [17.0, 8.0, 33.0]});
    });
    carried_as_it_was_left(&js, &dir);
}

#[test]
fn the_plate_goes_on_the_rotary_exact() {
    let (js, dir) = plate_then(&|s| {
        s["stock"] = json!({"shape": "from_previous"});
        s["kind"] = json!("rotary");
        s["holding"] = json!({"kind": "rotary_chuck", "tailstock": false});
        s["operations"] = json!([]);
        s["outputs"] = json!([]);
    });
    assert!(js[1].1.stock_box.is_none());
    carried_as_it_was_left(&js, &dir);
}

fn knob(second: &dyn Fn(&mut Value)) -> (Vec<(String, Job)>, PathBuf) {
    let text =
        std::fs::read_to_string(root().join("examples/knob/knob_two_setups.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    second(&mut v["setups"][1]);
    let dir = root().join("examples/knob");
    let mut js = jobs(&v, &dir);
    let meshes = |j: &Job| marcam::load_mesh(j, &dir).ok().flatten();
    carry_stock(&mut js, &meshes, None).unwrap();
    (js, dir)
}

#[test]
fn the_turned_knob_lies_in_the_vise_exact() {
    let (js, dir) = knob(&|s| {
        s["kind"] = json!("vise");
        s["holding"] = json!({"kind": "vise", "tailstock": false});
        s["part"] = json!([]);
        s["operations"] = json!([{"id": "f1", "type": "face", "tool": 1, "depth": 0.5, "step_down": 0.5, "stepover": 1.5, "feed": 300.0, "plunge_feed": 60.0}]);
        s["outputs"] = json!([{"name": "face", "title": "face", "operations": ["f1"]}]);
    });
    let (two, _) = carried_as_it_was_left(&js, &dir);
    // (pieces that turn, about the axis they turned about there)
    assert!(two.pieces.iter().any(|p| p.turn.is_some() && p.frame == 1));
    tops_agree(&js, &two, 0.15, 5.0);
}

#[test]
fn the_knob_re_chucked_is_carried_exact() {
    let (js, dir) = knob(&|_| {});
    carried_as_it_was_left(&js, &dir);
}
