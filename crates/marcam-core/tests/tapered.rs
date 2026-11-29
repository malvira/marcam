//! Tapered ball end mills: the tool's shape, the drop-cutter against it, the scallop
//! stepover checked by cutting two passes into a simulated block, and whole jobs (the plate's
//! dome raster and the knob's rotary finish) simulated without gouges.

use marcam::dropcutter::{drop_triangle, Cutter};
use marcam::job::{StockBox, Tool, ToolShape};
use marcam::sim3::Heightmap3;
use marcam::{cutter_for, plan_with_mesh, simulate_job, Job};
use std::path::PathBuf;

/// Tip 1 mm, sides 5° from the axis, 3.175 mm across.
fn tb() -> Cutter {
    cutter_for(
        1,
        ToolShape::TaperedBall {
            tip_diameter: 1.0,
            taper_angle: 5.0,
            diameter: 3.175,
        },
    )
    .unwrap()
}

#[test]
fn shape_is_a_ball_blending_into_a_cone() {
    let c = tb();
    let (rb, a) = (0.5f64, 5f64.to_radians());
    let dt = rb * a.cos();
    // the ball near the tip, the cone beyond the tangent point, continuous and smooth there
    assert!((c.height(0.2) - (rb - (rb * rb - 0.04f64).sqrt())).abs() < 1e-12);
    let eps = 1e-7;
    let (h0, h1) = (c.height(dt - eps), c.height(dt + eps));
    assert!((h1 - h0).abs() < 1e-5);
    let slope = |d: f64| (c.height(d + 1e-6) - c.height(d - 1e-6)) / 2e-6;
    assert!((slope(dt - 1e-4) - slope(dt + 1e-4)).abs() < 0.05 * slope(dt + 1e-4));
    assert!((slope(1.2) - 1.0 / a.tan()).abs() < 1e-3);
    assert_eq!(c.radius(), 3.175 / 2.0);
    // no taper: a ball the tip's size
    let ball = cutter_for(
        1,
        ToolShape::TaperedBall {
            tip_diameter: 2.0,
            taper_angle: 0.0,
            diameter: 3.0,
        },
    )
    .unwrap();
    assert_eq!(ball, Cutter::Ball { radius: 1.0 });
    for bad in [
        (0.0, 5.0, 3.0),
        (1.0, -1.0, 3.0),
        (1.0, 90.0, 3.0),
        (2.0, 5.0, 1.0),
    ] {
        let s = ToolShape::TaperedBall {
            tip_diameter: bad.0,
            taper_angle: bad.1,
            diameter: bad.2,
        };
        assert!(cutter_for(1, s).is_err(), "{bad:?}");
    }
}

/// The drop-cutter's answer against a plane equals a brute-force search over the tool's
/// surface: shallow planes touch the ball, steep ones the cone's rim.
#[test]
fn drop_cutter_matches_brute_force_on_planes() {
    let c = tb();
    for deg in [0.0f64, 10.0, 30.0, 60.0, 80.0, 86.0, 88.0] {
        let k = deg.to_radians().tan();
        // a large triangle in the plane z = k x
        let tri = [
            [-50.0, -50.0, -50.0 * k],
            [50.0, -50.0, 50.0 * k],
            [0.0, 60.0, 0.0],
        ];
        let got = drop_triangle(&c, &tri);
        // brute force: the highest the tool can sit is the lowest clearance over its footprint
        let mut want = f64::NEG_INFINITY;
        let n = 4000;
        for i in 0..=n {
            let d = c.radius() * i as f64 / n as f64;
            for x in [d, -d] {
                want = want.max(k * x - c.height(d));
            }
        }
        assert!(
            (got - want).abs() < 1e-4,
            "{deg} deg: drop {got} vs brute force {want}"
        );
    }
}

/// Two passes `scallop_width(h)` apart, cut into a simulated block, leave a cusp `h` high,
/// on the ball and up the cone.
#[test]
fn scallop_stepover_leaves_the_asked_cusp() {
    let c = tb();
    for h in [0.005, 0.02, 0.2] {
        let w = c.scallop_width(h).unwrap();
        let sb = StockBox {
            min: [-5.0, -5.0, -5.0],
            max: [5.0, 5.0, 0.0],
        };
        let mut hm = Heightmap3::new(&sb, 0.002);
        for y in [-w / 2.0, w / 2.0] {
            let mut x = -3.0;
            while x <= 3.0 {
                hm.stamp(&c, x, y, -1.0, 1);
                x += 0.01;
            }
        }
        // the cusp: highest point between the passes, at x = 0
        let mut cusp = f64::NEG_INFINITY;
        let mut y = -w / 2.0;
        while y <= w / 2.0 {
            cusp = cusp.max(hm.at(0.0, y));
            y += 0.001;
        }
        let height = cusp + 1.0;
        assert!(
            (height - h).abs() < 0.003 + 0.02 * h,
            "h {h}: width {w}, cusp {height}"
        );
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(path: &str) -> (Job, PathBuf) {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    let dir = root().join(path).parent().unwrap().to_path_buf();
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    (jobs.remove(0).1, dir)
}

fn tapered(number: u32) -> Tool {
    Tool {
        flute_length: Some(12.0),
        ..Tool::new(
            number,
            "tapered ball 1 mm tip, 5 deg",
            ToolShape::TaperedBall {
                tip_diameter: 1.0,
                taper_angle: 5.0,
                diameter: 3.175,
            },
        )
    }
}

#[test]
fn dome_raster_with_a_tapered_ball_does_not_gouge() {
    let (mut job, dir) = load("examples/plate/plate.marcam.toml");
    // the dome's raster (T3, a ball) cut with the tapered ball instead
    let t3 = job.tools.iter_mut().find(|t| t.number == 3).unwrap();
    *t3 = tapered(3);
    let mesh = marcam::load_mesh(&job, &dir).unwrap().unwrap();
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    let sb = job.stock_box.unwrap();
    let mut hm = Heightmap3::new(&sb, 0.1);
    let cut = |n: u32| job.tool(n).and_then(|t| cutter_for(n, t.shape).ok());
    for tp in &tps {
        let st = marcam::sim3::simulate3(&mut hm, tp, &cut, 0.05);
        assert!(
            st.rapid_hits.is_empty(),
            "{}: rapids through stock",
            tp.name
        );
    }
    let part = marcam::sim3::part_top(&hm, &mesh);
    let dev = marcam::sim3::deviation3(&hm, &part, 0.02);
    assert!(dev.max_gouge < 0.02, "deepest gouge {}", dev.max_gouge);
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    for tp in &tps {
        let text = marcam::post(tp, &m.post);
        assert!(marcam::verify_gcode(&text, &marcam::limits_for(tp, &m.post)).is_empty());
    }
    // the GPU has no tapered shape: those programs stay on the CPU
    assert!(marcam::gpu_input::block(&hm, &tps, &cut, 0.05).is_err());
}

#[test]
fn knob_rotary_finish_with_a_tapered_ball_does_not_gouge() {
    let (mut job, dir) = load("examples/knob/knob_finish.marcam.toml");
    let t3 = job.tools.iter_mut().find(|t| t.number == 3).unwrap();
    *t3 = tapered(3);
    let mesh = marcam::load_mesh(&job, &dir).unwrap().unwrap();
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    let res = simulate_job(&job, &tps, Some(&mesh), 0.1, 360, 0.02).unwrap();
    for (name, st, dev) in &res.programs {
        assert!(st.rapid_hits.is_empty(), "{name}: rapids through stock");
        assert!(
            dev.max_gouge < 0.02,
            "{name}: deepest gouge {}",
            dev.max_gouge
        );
    }
}

/// The 3D stock's tool against the cutter's own profile: what is inside it, the normals on it, and
/// thinner or wider all round.
#[test]
fn the_3d_stocks_tool_is_the_cutters_shape() {
    use marcam::dexel::ToolSolid;
    let mut seed = 5u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let unit = |v: [f64; 3]| {
        let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        v.map(|x| x / l)
    };
    for (tip, angle, diameter) in [(1.0, 5.0, 3.175), (0.5, 20.0, 6.0), (2.0, 3.0, 3.175)] {
        let c = cutter_for(
            1,
            ToolShape::TaperedBall {
                tip_diameter: tip,
                taper_angle: angle,
                diameter,
            },
        )
        .unwrap();
        for height in [40.0, 8.0, 2.0] {
            let t = ToolSolid::of_cutter(&c, height);
            assert!(t.tip > 0.0 && !t.ball);
            let dir = unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.2]);
            let at = [rnd(), rnd(), rnd()];
            // how deep in it a point is, along its axis
            let inside = |p: [f64; 3]| {
                let v = [0, 1, 2].map(|k| p[k] - at[k]);
                let z: f64 = (0..3).map(|k| v[k] * dir[k]).sum();
                let r = (v.iter().map(|x| x * x).sum::<f64>() - z * z)
                    .max(0.0)
                    .sqrt();
                (r < c.radius() && z < height.max(tip) && z >= c.height(r)).then(|| z - c.height(r))
            };
            let (mut met, mut missed) = (0, 0);
            for _ in 0..3000 {
                let z = rnd() * (height + 1.0).min(14.0) - 0.5;
                let o = [0, 1, 2].map(|k| at[k] + dir[k] * z + 4.0 * (rnd() - 0.5));
                let e = unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5]);
                let on = |s: f64| [0, 1, 2].map(|k| o[k] + e[k] * s);
                let got = t.along(at, dir, o, e);
                // (sampled along the line)
                let hit: Vec<f64> = (0..8000)
                    .map(|k| -40.0 + k as f64 * 0.01)
                    .filter(|&s| inside(on(s)).is_some())
                    .collect();
                match (got, hit.first(), hit.last()) {
                    (Some((a, b)), Some(&x), Some(&y)) => {
                        let (a, b) = (a.max(-40.0), b.min(40.0));
                        assert!(
                            (a - x).abs() < 0.025 && (b - y).abs() < 0.025,
                            "{tip} {angle} {height}: {a} {b} for {x} {y}"
                        );
                        met += 1;
                        // its normal where it leaves: outward
                        let q = on(b);
                        let n = t.normal_at(at, dir, q);
                        let d: f64 = (0..3).map(|k| n[k] * e[k]).sum();
                        assert!(d > -1e-6, "{d} at {q:?}");
                        // (its top's rim aside: an edge)
                        let up: f64 = (0..3).map(|k| (q[k] - at[k]) * dir[k]).sum();
                        let back = [0, 1, 2].map(|k| q[k] - n[k] * 0.02);
                        let out = [0, 1, 2].map(|k| q[k] + n[k] * 0.02);
                        assert!(inside(out).is_none(), "{n:?}");
                        assert!(
                            inside(back).is_some() || b - a < 0.1 || up > height - 0.05,
                            "{tip} {angle} {height}: {n:?} at {q:?}"
                        );
                    }
                    (None, None, _) => missed += 1,
                    // (a graze)
                    (Some((a, b)), None, _) => assert!(b - a < 0.2, "{a} {b}"),
                    (None, Some(x), Some(y)) => assert!(y - x < 0.05, "{x} {y}"),
                    _ => unreachable!(),
                }
            }
            assert!(met > 300 && missed > 300, "{met} {missed}");
        }
        // thinner by a tenth, its tip on by it: every point of it 0.1 inside the tool, about
        let t = ToolSolid::of_cutter(&c, 20.0);
        let thin = t.grown(-0.1);
        let up = [0.0, 0.0, 1.0];
        for z in [0.15, 0.3, 0.6, 1.5, 4.0] {
            let half = |t: &ToolSolid, tip_z: f64| {
                t.along([0.0, 0.0, tip_z], up, [0.0, 0.0, z], [1.0, 0.0, 0.0])
                    .map(|(_, b)| b)
            };
            let (w, n) = (half(&t, 0.0).unwrap(), half(&thin, 0.1).unwrap());
            assert!(n < w, "{z}: {n} {w}");
            if z > tip {
                // (its sides: a tenth across, square to them)
                let k = angle.to_radians();
                let want = if w < c.radius() - 1e-9 {
                    0.1 / k.cos()
                } else {
                    0.1
                };
                assert!(
                    (w - n - want).abs() < 2e-3 || n > thin.radius - 1e-6,
                    "{z}: {w} {n}"
                );
            }
        }
    }
}

/// A groove cut round the bar by a tapered ball in the 3D stock: as deep and as wide, at each
/// height, as the tool is there (it was a ball of its shank's size, or a flat of it).
#[test]
fn a_groove_in_the_3d_stock_is_as_wide_as_the_tool() {
    use marcam::dexel::{pose, Dexel, ToolSolid};
    let t = ToolSolid::of_cutter(&tb(), 12.0);
    let mut dx = Dexel::bar_within(10.0, 40.0, 0.05, [-24.0, -1.0, 4.0], [-16.0, 1.0, 11.0]);
    // 5 mm deep, round A
    for k in -60..=60 {
        let (tip, dir) = pose(-20.0, 0.0, 5.0, k as f64 * 0.5);
        dx.subtract(&t, tip, dir);
    }
    let c = tb();
    for depth in [0.3, 0.8, 2.0, 4.0] {
        // the tool's half width there
        let (mut lo, mut hi) = (0.0, 4.0);
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if m < c.radius() && c.height(m) < depth {
                lo = m;
            } else {
                hi = m;
            }
        }
        let half = lo;
        let wide = (0..800)
            .map(|k| -24.0 + k as f64 * 0.01)
            .filter(|&x| !dx.solid_at([x, 0.0, 5.0 + depth]))
            .count() as f64
            * 0.01;
        assert!(
            (wide - 2.0 * half).abs() < 0.13,
            "{depth} up: {wide} for {}",
            2.0 * half
        );
    }
}

/// A plain ball in the 3D stock, lines slanting past it every way: where the capsule it is meets
/// them, and no further (a line through its shank's endless cylinder only below the ball was taken
/// away from where it entered that: up to 0.8 mm too much for a ball of 1 mm).
#[test]
fn a_line_past_a_ball_is_cut_only_where_the_ball_is() {
    use marcam::dexel::ToolSolid;
    let mut seed = 5u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let t = ToolSolid {
        radius: 1.0,
        ball: true,
        height: 10.0,
        cone: 0.0,
        tip: 0.0,
    };
    let (mut met, mut missed) = (0, 0);
    for k in 0..12_000 {
        let a = rnd() * std::f64::consts::TAU;
        let dir = [0.0, -a.sin(), a.cos()];
        let o = [0, 1, 2].map(|_| 4.0 * rnd() - 2.0);
        let e = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]][k % 3];
        let inside = |s: f64| {
            let p = [0, 1, 2].map(|k| o[k] + e[k] * s);
            let z: f64 = (0..3).map(|k| p[k] * dir[k]).sum();
            let zc = z.clamp(1.0, 10.0);
            (0..3)
                .map(|k| (p[k] - dir[k] * zc).powi(2))
                .sum::<f64>()
                .sqrt()
                < 1.0
        };
        let hit: Vec<f64> = (0..6000)
            .map(|k| -30.0 + k as f64 * 0.01)
            .filter(|&s| inside(s))
            .collect();
        match (t.along([0.0; 3], dir, o, e), hit.first(), hit.last()) {
            (Some((x, y)), Some(&p), Some(&q)) => {
                met += 1;
                assert!(
                    (x - p).abs() < 0.015 && (y - q).abs() < 0.015,
                    "{x} {y} for {p} {q}"
                );
            }
            (None, None, _) => missed += 1,
            (Some((x, y)), None, _) => assert!(y - x < 0.02, "{x} {y} for none"),
            (None, Some(p), _) => assert!(hit.len() < 3, "none for {p}"),
            _ => unreachable!(),
        }
    }
    assert!(met > 3000 && missed > 1000, "{met} {missed}");
}
