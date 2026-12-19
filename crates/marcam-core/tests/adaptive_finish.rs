//! Adaptive finishing on the dome grid (tests/fixtures/dome_grid: a vise block with 4 x 3 half
//! domes of radius 5 in a pocket) with a 3.175 mm ball: the scallop it leaves on the surface is
//! the one asked for on every flank of every dome, where a plain parallel finish at the same
//! scallop leaves far more on the flanks its passes step down (+Y and -Y). No gouge, no more
//! material left than asked, clean G-code.
//!
//! The scallop is worked out from the toolpath itself: between neighbouring passes the balls'
//! envelope stands highest where it is farthest from any of their centres. (The mesh's facets,
//! 0.003 mm inside the true dome, are left out of it: the centres are taken on the dome's own
//! offset.)

use marcam::strategy::adaptive_finish::{target_scallop, SCALLOP_FACTOR};
use marcam::strategy::three_axis::DropCutter3;
use marcam::{limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job, Move, Toolpath};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

const DOME: f64 = 5.0;
const BALL: f64 = 3.175 / 2.0;
const FLOOR: f64 = -6.0;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dome_grid")
}

fn domes() -> Vec<[f64; 2]> {
    (0..4)
        .flat_map(|i| (0..3).map(move |j| [-21.0 + 14.0 * i as f64, -14.0 + 14.0 * j as f64]))
        .collect()
}

/// The dome grid roughed with a 3.175 flat, then `finish`.
fn job(finish: Value) -> Job {
    let project = json!({
        "schema_version": "0.2", "name": "dome_grid",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "ballnose_dome_grid.stl"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15},
            {"number": 2, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 15},
            {"number": 3, "description": "6 flat", "kind": "flat", "diameter": 6.0, "flute_length": 15},
            {"number": 4, "description": "3 tapered ball", "kind": "tapered_ball", "tip_diameter": 2.0, "taper_angle": 4.0, "diameter": 3.175, "flute_length": 15},
        ],
        "setups": [{
            "id": "vise", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-39.0, -32.0, -11.0], "max": [39.0, 32.0, 0.0]},
            "clearance": 5.0, "holding": {"kind": "vise", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000,
            "operations": [
                {"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
                 "stepover": 1.2, "sample": 0.3, "step_down": 1.0, "floor": FLOOR, "leave_z": 0.2, "leave_xy": 0.2,
                 "pattern": "zigzag", "direction": "climb", "feed": 600.0, "plunge_feed": 60.0},
                finish,
            ],
            "outputs": [{"name": "dome", "title": "dome", "operations": ["op1", "op2"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&d).ok())
            .unwrap();
    jobs.remove(0).1
}

fn adaptive(finish: f64) -> Value {
    json!({"id": "op2", "type": "adaptive_finish", "tool": 2, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
           "finish": finish, "floor": FLOOR, "feed": 600.0, "plunge_feed": 60.0})
}

/// A parallel finish whose scallop is, on a flat, the same.
fn raster(finish: f64) -> Value {
    json!({"id": "op2", "type": "raster3d", "tool": 2, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
           "scallop": target_scallop(finish) / SCALLOP_FACTOR, "stepover": 0.2, "sample": 0.3, "step_down": 11.0,
           "floor": FLOOR, "pattern": "zigzag", "direction": "climb", "angle": 0.0, "lead_in": 0.3,
           "feed": 600.0, "plunge_feed": 60.0})
}

fn plan(job: &Job) -> Vec<Toolpath> {
    let mesh = load_mesh(job, &dir()).unwrap();
    plan_with_mesh(job, mesh.as_ref()).unwrap()
}

/// The straight cuts of the finishing operation (tool tips), given more finely than 0.02 mm.
fn finish_points(tps: &[Toolpath]) -> Vec<[f64; 3]> {
    let mut on = false;
    let mut at: Option<[f64; 3]> = None;
    let mut out = Vec::new();
    for m in tps.iter().flat_map(|t| &t.moves) {
        match *m {
            Move::Operation { id, .. } => on = id == 1,
            Move::Rapid3 { x, y, z } => {
                let p = at.unwrap_or([0.0; 3]);
                at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
            }
            Move::Line3 { x, y, z, .. } => {
                let q = [x, y, z];
                if let (true, Some(p)) = (on, at) {
                    let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2))
                        .sqrt();
                    let n = (l / 0.02).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        out.push([0, 1, 2].map(|c| p[c] + (q[c] - p[c]) * t));
                    }
                }
                at = Some(q);
            }
            _ => {}
        }
    }
    out
}

/// The scallop (mm, times the scallop factor: what is predicted of the machine) on each of a
/// dome's four flanks (+X, +Y, -X, -Y): the largest between neighbouring passes.
fn flanks(points: &[[f64; 3]], dome: [f64; 2]) -> [f64; 4] {
    flanks_of(points, dome, BALL, 74.0)
}

/// [`flanks`] of a ball of radius `rb`, up to `steepest` degrees.
fn flanks_of(points: &[[f64; 3]], dome: [f64; 2], rb: f64, steepest: f64) -> [f64; 4] {
    sides(points, [dome[0], dome[1], FLOOR], rb, steepest, false)
}

/// The same of a dome's outside, or (`dish`) of a dish's inside, its middle at `dome`.
fn sides(points: &[[f64; 3]], dome: [f64; 3], rb: f64, steepest: f64, dish: bool) -> [f64; 4] {
    let ro = if dish { DOME - rb } else { DOME + rb };
    let up = if dish { -1.0 } else { 1.0 };
    let cell = 0.25;
    let key = |p: [f64; 3]| p.map(|v| (v / cell).floor() as i32);
    let mut near: HashMap<[i32; 3], Vec<[f64; 3]>> = HashMap::new();
    for p in points {
        let c = [p[0] - dome[0], p[1] - dome[1], p[2] + rb - dome[2]];
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        if (l - ro).abs() < 0.02 {
            let q = c.map(|v| v * ro / l);
            near.entry(key(q)).or_default().push(q);
        }
    }
    let mut out = [0.0f64; 4];
    for (side, o) in out.iter_mut().enumerate() {
        for a in -10..=10 {
            let az = (90.0 * side as f64 + 2.0 * a as f64).to_radians();
            // (slopes from 5 degrees to where the ball touches the floor, less a pass)
            for s in 50..=(steepest * 10.0) as usize {
                let sl = (0.1 * s as f64).to_radians();
                let u = [sl.sin() * az.cos(), sl.sin() * az.sin(), up * sl.cos()].map(|v| v * ro);
                let k = key(u);
                let mut d2 = f64::INFINITY;
                for dx in -3..=3 {
                    for dy in -3..=3 {
                        for dz in -3..=3 {
                            for q in near
                                .get(&[k[0] + dx, k[1] + dy, k[2] + dz])
                                .into_iter()
                                .flatten()
                            {
                                d2 = d2.min(
                                    (q[0] - u[0]).powi(2)
                                        + (q[1] - u[1]).powi(2)
                                        + (q[2] - u[2]).powi(2),
                                );
                            }
                        }
                    }
                }
                // the chord to the nearest centre: the angle, and the ball's reach along u
                let left = if d2.is_finite() {
                    let cos = 1.0 - d2 / (2.0 * ro * ro);
                    let sin2 = (1.0 - cos * cos).max(0.0);
                    // (outside a dome the ball's near side, inside a dish its far side)
                    let reach = (rb * rb - ro * ro * sin2).max(0.0).sqrt();
                    if dish {
                        DOME - (ro * cos + reach)
                    } else {
                        ro * cos - reach - DOME
                    }
                } else {
                    1.0
                };
                *o = o.max(SCALLOP_FACTOR * left);
            }
        }
    }
    out
}

/// The finishing operation's planned time (s).
fn seconds(job: &Job, tps: &[Toolpath]) -> f64 {
    let profile = marcam::profiles::builtin_machine(job.machine.as_deref().unwrap()).unwrap();
    tps.iter()
        .flat_map(|t| marcam::estimate::estimate_toolpath(t, &profile).ops)
        .filter(|o| o.0 == 1)
        .map(|o| o.2)
        .sum()
}

#[test]
fn every_flank_of_every_dome_has_the_scallop_asked_for() {
    for finish in [0.3, 0.7] {
        let target = target_scallop(finish);
        let j = job(adaptive(finish));
        let t0 = std::time::Instant::now();
        let tps = plan(&j);
        eprintln!("planned in {:.2} s", t0.elapsed().as_secs_f64());
        let pts = finish_points(&tps);
        let rj = job(raster(finish));
        let rt = plan(&rj);
        let rpts = finish_points(&rt);
        eprintln!(
            "finish {finish}: target {target:.4}; time {:.0} s, raster {:.0} s",
            seconds(&j, &tps),
            seconds(&rj, &rt)
        );
        for d in domes() {
            let f = flanks(&pts, d);
            let r = flanks(&rpts, d);
            eprintln!(
                "dome {d:?}: {:?}  raster {:?}",
                f.map(|v| (v / target * 100.0).round()),
                r.map(|v| (v / target * 100.0).round())
            );
            for v in f {
                assert!((v / target - 1.0).abs() <= 0.2, "dome {d:?}: {f:?}");
            }
            // (its passes step down the +Y and -Y flanks)
            assert!(r[1] > 2.0 * target && r[3] > 2.0 * target, "{r:?}");
        }
    }
}

#[test]
fn nothing_is_gouged_nothing_more_is_left_and_the_gcode_is_clean() {
    let finish = 0.5;
    let target = target_scallop(finish);
    let j = job(adaptive(finish));
    let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
    let tps = plan(&j);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
    let profile = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    for tp in &tps {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
        );
        assert!(
            !tp.notes.iter().any(|n| n.contains("Warning")),
            "{:?}",
            tp.notes
        );
    }
    // no rapid through the stock
    let cutters = |t: u32| j.tool(t).and_then(|d| marcam::cutter_for(t, d.shape).ok());
    let mut hm = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.15);
    for tp in &tps {
        let hits = hm.cut(tp, &cutters, 0.1);
        assert!(hits.is_empty(), "{:?}", &hits[..hits.len().min(5)]);
    }
    // the material left over what the ball can reach at all: the balls' envelope (their lowest
    // over each point) against the envelope of the ball resting everywhere
    let c = marcam::cutter_for(2, j.tool(2).unwrap().shape).unwrap();
    let dc = DropCutter3::new(&mesh, c);
    let pts = finish_points(&tps);
    let cell = 0.2;
    let key = |x: f64, y: f64| ((x / cell).floor() as i32, (y / cell).floor() as i32);
    let mut near: HashMap<(i32, i32), Vec<[f64; 3]>> = HashMap::new();
    for p in &pts {
        near.entry(key(p[0], p[1])).or_default().push(*p);
    }
    let mut worst = (0.0f64, [0.0; 3]);
    let mut checked = 0;
    let mut k = 0u32;
    // (points all over the surface the ball rests on: the pocket's floor, its walls' feet, the
    // domes, the top face; a set of them the same every time)
    for i in 0..390 {
        for q in (i % 2..320).step_by(2) {
            k = k.wrapping_mul(1664525).wrapping_add(1013904223);
            let jx = (k >> 16) as f64 / 65536.0;
            let x = -38.9 + 0.1995 * (i as f64 + jx) * 1.0;
            let y = -31.9 + 0.1995 * (q as f64 + 1.0 - jx);
            if x > 38.9 || y > 31.9 {
                continue;
            }
            // the ball resting at (x, y): where it touches, and how far off that point along
            // its normal the nearest of the balls cut
            let z = dc.z_at(x, y, FLOOR);
            let h = 0.01;
            let gx = (dc.z_at(x + h, y, FLOOR) - dc.z_at(x - h, y, FLOOR)) / (2.0 * h);
            let gy = (dc.z_at(x, y + h, FLOOR) - dc.z_at(x, y - h, FLOOR)) / (2.0 * h);
            // (walls: between their top and their foot nothing rests)
            if gx.hypot(gy) > 8.0 {
                continue;
            }
            // (a corner's bottom or an edge's line: no one point touched)
            let g2 = |x: f64, y: f64| {
                (
                    (dc.z_at(x + h, y, FLOOR) - dc.z_at(x - h, y, FLOOR)) / (2.0 * h),
                    (dc.z_at(x, y + h, FLOOR) - dc.z_at(x, y - h, FLOOR)) / (2.0 * h),
                )
            };
            let smooth = [(0.06, 0.0), (-0.06, 0.0), (0.0, 0.06), (0.0, -0.06)]
                .iter()
                .all(|&(a, b)| {
                    let (ax, ay) = g2(x + a, y + b);
                    (ax.atan() - gx.atan()).abs() < 0.15 && (ay.atan() - gy.atan()).abs() < 0.15
                });
            if !smooth {
                continue;
            }
            let l = (1.0 + gx * gx + gy * gy).sqrt();
            let mut n = [-gx / l, -gy / l, 1.0 / l];
            let mut touch = [x - BALL * n[0], y - BALL * n[1], z + BALL - BALL * n[2]];
            // (on a dome: the dome itself, the mesh's facets lie up to 0.003 mm inside it)
            for d in domes() {
                let v = [touch[0] - d[0], touch[1] - d[1], touch[2] - FLOOR];
                let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if (r - DOME).abs() < 0.01 {
                    n = v.map(|c| c / r);
                    touch = [d[0] + DOME * n[0], d[1] + DOME * n[1], FLOOR + DOME * n[2]];
                }
            }
            let (kx, ky) = key(x, y);
            let mut left = f64::INFINITY;
            for dx in -4..=4 {
                for dy in -4..=4 {
                    for p in near.get(&(kx + dx, ky + dy)).into_iter().flatten() {
                        // along the normal from the touch point, where this ball is met
                        let v = [p[0] - touch[0], p[1] - touch[1], p[2] + BALL - touch[2]];
                        let t = v[0] * n[0] + v[1] * n[1] + v[2] * n[2];
                        let d2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2] - t * t;
                        if d2 < BALL * BALL {
                            left = left.min(t - (BALL * BALL - d2).sqrt());
                        }
                    }
                }
            }
            checked += 1;
            if left > worst.0 {
                worst = (left, [x, y, z]);
            }
        }
    }
    eprintln!(
        "{checked} points, the most left {:.4} at {:?} (asked {target:.4})",
        worst.0, worst.1
    );
    assert!(checked > 25_000, "{checked}");
    assert!(
        worst.0 <= target,
        "{:.4} left at {:?}, asked {target:.4}",
        worst.0,
        worst.1
    );
}

/// The planned times to compare (run with --ignored --nocapture): the adaptive finish, the
/// parallel finish at the same scallop on a flat, and the parallel finish whose scallop on the
/// +Y and -Y flanks is the one asked for.
#[test]
#[ignore]
fn planned_times() {
    for finish in [0.3, 0.5, 0.7, 1.0] {
        let aj = job(adaptive(finish));
        let at = plan(&aj);
        let rj = job(raster(finish));
        let rt = plan(&rj);
        let target = target_scallop(finish);
        let mut fine = raster(finish);
        // (the flanks are up to 74 degrees: the rows that much closer)
        let s = target / SCALLOP_FACTOR * 74f64.to_radians().cos().powi(2);
        fine["scallop"] = json!(s);
        let fj = job(fine);
        let mesh = load_mesh(&fj, &dir()).unwrap();
        let ft = plan_with_mesh(&fj, mesh.as_ref()).map_err(|e| e.to_string());
        let (ff, fs) = match &ft {
            Ok(t) => (
                flanks(&finish_points(t), [-7.0, 0.0]).map(|v| v / target),
                seconds(&fj, t),
            ),
            Err(e) => {
                eprintln!("{e}");
                ([0.0; 4], 0.0)
            }
        };
        eprintln!(
            "finish {finish} target {target:.4}: adaptive {:.0} s {:?}; raster {:.0} s {:?}; raster fine {fs:.0} s {ff:?}",
            seconds(&aj, &at),
            flanks(&finish_points(&at), [-7.0, 0.0]).map(|v| v / target),
            seconds(&rj, &rt),
            flanks(&finish_points(&rt), [-7.0, 0.0]).map(|v| v / target),
        );
    }
}

/// One dome's corner of the part, with `set` over the defaults: planned, not gouged.
fn corner(set: Value) -> Vec<Toolpath> {
    let mut a = adaptive(0.6);
    a["x_range"] = json!([-39.0, -12.0]);
    a["y_range"] = json!([-32.0, -6.0]);
    for (k, v) in set.as_object().unwrap() {
        a[k.as_str()] = v.clone();
    }
    let j = job(a);
    let mesh = load_mesh(&j, &dir()).unwrap();
    let tps = plan_with_mesh(&j, mesh.as_ref()).unwrap_or_else(|e| panic!("{set}: {e}"));
    let g = marcam::gouge_check(&j, &tps, mesh.as_ref()).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{set}: {g:?}");
    tps
}

fn finish_z(tps: &[Toolpath]) -> f64 {
    finish_points(tps)
        .iter()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn the_other_settings_plan_without_a_gouge() {
    let n = |t: &[Toolpath]| finish_points(t).len();
    let plain = n(&corner(json!({})));
    // the slider's ends
    let (best, fastest) = (
        n(&corner(json!({"finish": 0.0}))),
        n(&corner(json!({"finish": 1.0}))),
    );
    assert!(best > plain && plain > fastest, "{best} {plain} {fastest}");
    // a semi-finish first, stock left
    assert!(n(&corner(json!({"finish_depth": 0.1}))) > plain);
    let left = finish_z(&corner(json!({"leave_z": 0.1, "leave_xy": 0.1})));
    assert!((left - (FLOOR + 0.1)).abs() < 2e-3, "{left}");
    // all in rows, all in levels, no overlap
    corner(json!({"slope_shallow": 89.0, "slope_steep": 90.0, "overlap": 0.0}));
    corner(json!({"slope_shallow": 0.0, "slope_steep": 5.0, "overlap": 1.0}));
    // a flat tool: the flats only, said
    let flat = corner(json!({"tool": 3}));
    assert!(
        flat[0].notes.iter().any(|n| n.contains("flat areas only")),
        "{:?}",
        flat[0].notes
    );
}

#[test]
fn no_roughing_before_it_is_said() {
    // roughed: nothing said (the other tests); the roughing switched off: how much stands there
    let mut j = job(adaptive(0.8));
    for p in &mut j.programs {
        p.operations
            .retain(|o| !matches!(o, marcam::job::Operation::Rough3d(_)));
    }
    let mesh = load_mesh(&j, &dir()).unwrap();
    let tps = plan_with_mesh(&j, mesh.as_ref()).unwrap();
    let said: Vec<_> = tps[0]
        .notes
        .iter()
        .filter(|n| n.contains("add a 3D roughing"))
        .collect();
    assert!(
        said.len() == 1 && said[0].contains("up to 6.0 mm"),
        "{:?}",
        tps[0].notes
    );
    // (with it: not said)
    let tps = plan(&job(adaptive(0.8)));
    assert!(!tps[0]
        .notes
        .iter()
        .any(|n| n.contains("3D roughing before")));
}

#[test]
fn picked_faces_one_dome_only() {
    // the dome at (-7, 0), its own face on the mesh
    let base = job(adaptive(0.6));
    let mesh = load_mesh(&base, &dir()).unwrap().unwrap();
    let (regions, of) = marcam::geometry::face_regions(&mesh, 30.0);
    let dome = [-7.0, 0.0];
    let top = mesh
        .triangles
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.iter()
                .all(|p| (p[0] - dome[0]).hypot(p[1] - dome[1]) < 1.0 && p[2] > FLOOR + 4.0)
        })
        .map(|(k, _)| of[k])
        .next()
        .unwrap();
    let mut a = adaptive(0.6);
    a["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [regions[top].id]}]);
    let j = job(a);
    let tps = plan(&j);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
    let pts = finish_points(&tps);
    assert!(pts.len() > 1000, "{}", pts.len());
    // on that dome and nowhere else (below the block's top; a lead goes a little past)
    for p in pts.iter().filter(|p| p[2] < -0.5) {
        let off = (p[0] - dome[0]).hypot(p[1] - dome[1]);
        assert!(off < DOME + BALL + 1.8, "{p:?}");
    }
    // and its scallop the same as on the whole part
    let f = flanks(&pts, dome);
    let target = target_scallop(0.6);
    for v in f {
        assert!(
            (v / target - 1.0).abs() <= 0.2,
            "{:?}",
            f.map(|v| v / target)
        );
    }
}

#[test]
fn a_tapered_ball_finishes_the_domes_to_the_scallop_too() {
    let mut a = adaptive(0.6);
    a["tool"] = json!(4);
    a["x_range"] = json!([-39.0, -13.0]);
    let j = job(a);
    let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
    let tps = plan(&j);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
    let pts = finish_points(&tps);
    let target = target_scallop(0.6);
    for d in domes().into_iter().filter(|d| d[0] < -20.0) {
        let f = flanks_of(&pts, d, 1.0, 66.0);
        for v in f {
            assert!(
                (v / target - 1.0).abs() <= 0.2,
                "dome {d:?}: {:?}",
                f.map(|v| v / target)
            );
        }
    }
}

#[test]
fn every_side_of_every_dish_and_every_fillet_has_the_scallop_asked_for_and_none_is_gouged() {
    // the finish test's block: domes on its left, dishes on its right; at the domes' feet
    // fillets of the ball's own radius, the dishes' rims rounded by it
    let plate = marcam::finish_test::Plate::default();
    let mesh = plate.mesh();
    let bytes = mesh.to_stl();
    let [bx, by] = plate.block();
    for finish in [0.3, 0.7] {
        let target = target_scallop(finish);
        let project = json!({
            "schema_version": "0.2", "name": "plate",
            "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "plate.stl"}],
            "tools": [
                {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15},
                {"number": 2, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 15},
            ],
            "setups": [{
                "id": "vise", "machine": "makera-carvera-4axis",
                "stock": {"shape": "box", "min": [-bx, -by, plate.bottom()], "max": [bx, by, 0.0]},
                "clearance": 5.0, "holding": {"kind": "vise", "tailstock": false},
                "part": ["part"], "spindle_rpm": 12000,
                "operations": [
                    {"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-bx, bx], "y_range": [-by, by],
                     "stepover": 1.2, "sample": 0.3, "step_down": 1.0, "floor": FLOOR, "leave_z": 0.2, "leave_xy": 0.2,
                     "pattern": "zigzag", "direction": "climb", "feed": 600.0, "plunge_feed": 60.0},
                    {"id": "op2", "type": "adaptive_finish", "tool": 2, "x_range": [-bx, bx], "y_range": [-by, by],
                     "finish": finish, "floor": FLOOR, "feed": 600.0, "plunge_feed": 60.0}],
                "outputs": [{"name": "dome", "title": "dome", "operations": ["op1", "op2"]}]
            }]
        });
        let libs = marcam::profiles::builtin_libraries();
        let mut jobs = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| {
            s.mesh(&bytes).ok()
        })
        .unwrap();
        let j = jobs.remove(0).1;
        let tps = plan_with_mesh(&j, Some(&mesh)).unwrap();
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
        let cutters = |n: u32| j.tool(n).and_then(|t| marcam::cutter_for(n, t.shape).ok());
        let mut hm = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.15);
        for tp in &tps {
            let hits = hm.cut(tp, &cutters, 0.1);
            assert!(hits.is_empty(), "{} rapids through stock", hits.len());
        }
        let pts = finish_points(&tps);
        for col in 0..2 {
            for row in 0..2 {
                let m = plate.dome(true, col, row);
                let v = sides(&pts, [m[0], m[1], plate.floor(true)], BALL, 74.0, true);
                eprintln!(
                    "finish {finish}, dish {m:?}: {:?}",
                    v.map(|v| (v / target * 100.0).round())
                );
                for x in v {
                    assert!(
                        (x / target - 1.0).abs() <= 0.2,
                        "dish {m:?}: {v:?}, {target}"
                    );
                }
                // and the domes' flanks, down to their fillets
                let m = plate.dome(false, col, row);
                let v = sides(&pts, [m[0], m[1], plate.floor(false)], BALL, 74.0, false);
                for x in v {
                    assert!(
                        (x / target - 1.0).abs() <= 0.2,
                        "dome {m:?}: {v:?}, {target}"
                    );
                }
                // the fillets: what stands over a foot's (the ball resting in it, touching all
                // along) and over a rim's
                for dish in [false, true] {
                    let m = plate.dome(dish, col, row);
                    let left = fillet_left(&pts, &plate, dish, m);
                    eprintln!(
                        "finish {finish}, fillet of {} {m:?}: {left:.4} left, asked {target:.4}",
                        if dish { "dish" } else { "dome" }
                    );
                    assert!(left <= target + 0.001, "{left} of {target} at {m:?}");
                }
            }
        }
    }
}

/// The most left over a dome's foot fillet, or a dish's rounded rim: from points all over it,
/// along its normal, to the nearest ball cut.
fn fillet_left(
    points: &[[f64; 3]],
    plate: &marcam::finish_test::Plate,
    dish: bool,
    m: [f64; 2],
) -> f64 {
    let (f, x, zf) = (plate.fillet, plate.foot(), plate.floor(dish));
    let t = f.atan2(x);
    let near: Vec<[f64; 3]> = points
        .iter()
        .filter(|p| {
            let d = (p[0] - m[0]).hypot(p[1] - m[1]);
            d > x - 2.0 * f - 0.5 && d < x + f + 0.5 && p[2] < zf + 1.5 && p[2] > zf - 2.0 * f - 1.0
        })
        .copied()
        .collect();
    let mut worst = 0.0f64;
    for k in 0..72 {
        let az = (5.0 * k as f64 + 1.7).to_radians();
        // (within a tool's reach of this way out)
        let beside: Vec<[f64; 3]> = near
            .iter()
            .map(|p| {
                let (a, b) = (p[0] - m[0], p[1] - m[1]);
                [
                    a * az.cos() + b * az.sin(),
                    -a * az.sin() + b * az.cos(),
                    p[2] + BALL - zf,
                ]
            })
            .filter(|p| p[0] > 0.0 && p[1].abs() < 0.6)
            .collect();
        for q in 1..24 {
            // the fillet's circle: a foot's round (x, f), its surface under it; a rim's round
            // (x, -f), its surface over it
            let a =
                std::f64::consts::FRAC_PI_2 + (std::f64::consts::FRAC_PI_2 - t) * q as f64 / 24.0;
            let (c, s) = (a.cos(), a.sin());
            let (p, n) = if dish {
                ([x + f * c, -f + f * s], [c, s])
            } else {
                ([x + f * c, f - f * s], [-c, s])
            };
            let mut left = f64::INFINITY;
            for b in &beside {
                let v = [b[0] - p[0], b[1], b[2] - p[1]];
                let along = v[0] * n[0] + v[2] * n[1];
                let d2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2] - along * along;
                if along > 0.0 && d2 < BALL * BALL {
                    left = left.min(along - (BALL * BALL - d2).sqrt());
                }
            }
            worst = worst.max(left);
        }
    }
    worst
}

/// A vise shares the planner's choice between a low link and a retract with the bar's
/// (`Ctx::go`); its cost is as it always was, the way in the plane at the feed against at the
/// rapid rate, the A turn of the bar's links not in it. Its plan is the plan of 2026-12-19 before
/// that choice changed: the moves hashed (FNV-1a over their debug text) as origin/main planned them.
#[test]
fn a_vises_links_are_as_they_were() {
    let tps = plan(&job(adaptive(0.6)));
    let mut h: u64 = 0xcbf29ce484222325;
    let mut n = 0;
    for tp in &tps {
        for m in &tp.moves {
            n += 1;
            for b in format!("{m:?}").bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    eprintln!("vise plan: {n} moves, hash {h:016x}");
    assert_eq!(
        (n, h),
        (92497, 0xedff3bf8c3eb7410),
        "{n} moves, hash {h:016x}"
    );
}
