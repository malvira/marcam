//! The exact view's ray march A/B (`marcam::exact::How`): every pixel of a view cast as v2.0.0
//! marched it (`How::STEPS`, the reference) and as each change to the march does, the results
//! compared (the piece seen, its colour, `t` within 1e-6 mm) and the work and time of each ray.
//!
//! `cargo run --release -p marcam-core --example exact_ab -- <project> [--setup <id>]
//!   [--cam ex,ey,ez,tx,ty,tz] [--fov 40] [--w 320 --h 180] [--cut n] [--nogrid] [--only E,EW,EWS]`
//!
//! Without `--cam`: the view from the front and above, the whole stock. The rays are cast in
//! parallel; each one's time is its own thread's. "slow": the 1% of rays slowest as the
//! reference casts them, their time in each.

use marcam::exact::{How, Scene, Work, GRID_H};
use marcam::{load_mesh, plan_with_mesh};
use rayon::prelude::*;
use std::path::Path;
use std::time::Instant;

/// a ray's hit: t, the piece, the colour's operation, the normal
type RayHit = (f64, Option<usize>, Option<usize>, [f64; 3]);

struct Ray {
    hit: Option<RayHit>,
    us: f64,
    w: Work,
}

fn stats(v: &mut [f64]) -> (f64, f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    (
        v.iter().sum::<f64>() / v.len() as f64,
        at(0.5),
        at(0.99),
        v[v.len() - 1],
    )
}

fn main() {
    let libs = marcam::profiles::builtin_libraries();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .map(|i| args[i + 1].clone())
    };
    let path = &args[0];
    let w: usize = opt("--w").map_or(320, |s| s.parse().unwrap());
    let h: usize = opt("--h").map_or(w * 9 / 16, |s| s.parse().unwrap());
    let bytes = std::fs::read(path).expect("read");
    let (text, dir) = if marcam::project_file::is_bundle(&bytes) {
        let (toml, files) = marcam::project_file::read_bundle(&bytes).expect("bundle");
        let dir = std::env::temp_dir().join(format!("exact_ab_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, data) in files {
            let f = dir.join(&name);
            if let Some(p) = f.parent() {
                std::fs::create_dir_all(p).unwrap();
            }
            std::fs::write(f, data).unwrap();
        }
        (toml, dir)
    } else {
        (
            String::from_utf8(bytes).expect("utf-8"),
            Path::new(path).parent().unwrap().to_path_buf(),
        )
    };
    let meshes = |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let mut jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).expect("project");
    let of = |j: &marcam::Job| load_mesh(j, &dir).ok().flatten();
    marcam::carry::carry_stock(&mut jobs, &of, None).expect("carried");
    let variants: Vec<(&str, How)> = [
        (
            "E",
            How {
                early: true,
                whole: false,
                single: false,
                memo: false,
            },
        ),
        (
            "EW",
            How {
                early: true,
                whole: true,
                single: false,
                memo: false,
            },
        ),
        (
            "EWS-nomemo",
            How {
                memo: false,
                ..How::NEW
            },
        ),
        ("EWS", How::NEW),
        // (the reference without the grid: how much it moves by itself)
        ("STEPS-nogrid", How::STEPS),
    ]
    .into_iter()
    .filter(|(n, _)| opt("--only").map_or(*n != "STEPS-nogrid", |o| o.split(',').any(|x| x == *n)))
    .collect();
    for (setup, job) in &jobs {
        if opt("--setup").is_some_and(|k| k != *setup) {
            continue;
        }
        let mesh = load_mesh(job, &dir).expect("mesh");
        let tps = plan_with_mesh(job, mesh.as_ref()).expect("plan");
        let segs = if job.stock_box.is_some() {
            marcam::sim3::segments3(&tps)
        } else {
            marcam::sim::segments(&tps)
        };
        let sc = Scene::of_job(job, &tps).expect("the exact stock");
        let turning = sc.pieces.iter().filter(|p| p.turn.is_some()).count();
        let tools: Vec<String> = sc
            .tools
            .iter()
            .map(|t| {
                format!(
                    "r{}{}{}{}",
                    t.radius,
                    if t.ball { " ball" } else { "" },
                    if t.cone > 0.0 {
                        format!(" cone {:.3}", t.cone)
                    } else {
                        String::new()
                    },
                    if t.tip > 0.0 {
                        format!(" tip {}", t.tip)
                    } else {
                        String::new()
                    }
                )
            })
            .collect();
        println!(
            "{setup:?}: {} pieces ({turning} turning), {} frames, tools [{}]",
            sc.pieces.len(),
            sc.frames.len(),
            tools.join(", ")
        );
        let grid = (!args.iter().any(|a| a == "--nogrid")).then(|| sc.grid(GRID_H));
        let (lo, hi) = (sc.shape.lo, sc.shape.hi);
        let m = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
        let l = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
        let (eye, target) = match opt("--cam") {
            Some(c) => {
                let v: Vec<f64> = c.split(',').map(|x| x.parse().unwrap()).collect();
                ([v[0], v[1], v[2]], [v[3], v[4], v[5]])
            }
            None => ([m[0] + 0.5 * l, m[1] - 1.6 * l, m[2] + 1.1 * l], m),
        };
        let fov: f64 = opt("--fov").map_or(40.0, |s| s.parse().unwrap());
        let unit = |a: [f64; 3]| {
            let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
            [a[0] / n, a[1] / n, a[2] / n]
        };
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let zc = unit([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
        let right = unit(cross([0.0, 0.0, 1.0], zc));
        let up = cross(zc, right);
        let fwd = [-zc[0], -zc[1], -zc[2]];
        let half = (fov.to_radians() / 2.0).tan();
        let ncut: u32 = opt("--cut").map_or(segs.len() as u32, |s| s.parse().unwrap()) + sc.base;
        let dirs: Vec<[f64; 3]> = (0..w * h)
            .map(|q| {
                let (x, y) = (q % w, q / w);
                let u = (2.0 * (x as f64 + 0.5) / w as f64 - 1.0) * half * w as f64 / h as f64;
                let v = (1.0 - 2.0 * (y as f64 + 0.5) / h as f64) * half;
                unit([
                    fwd[0] + u * right[0] + v * up[0],
                    fwd[1] + u * right[1] + v * up[1],
                    fwd[2] + u * right[2] + v * up[2],
                ])
            })
            .collect();
        let cast = |how: How, grid: Option<&marcam::exact::Grid>| -> (Vec<Ray>, f64) {
            let t = Instant::now();
            let rays = dirs
                .par_iter()
                .map(|&d| {
                    let mut wk = Work::default();
                    let t = Instant::now();
                    let hit = sc.cast_counted(grid, eye, d, ncut, how, &mut wk);
                    let us = t.elapsed().as_secs_f64() * 1e6;
                    Ray {
                        hit: hit.map(|h| (h.t, h.piece, h.colour, h.normal)),
                        us,
                        w: wk,
                    }
                })
                .collect();
            (rays, t.elapsed().as_secs_f64())
        };
        let report = |name: &str, rays: &[Ray], wall: f64| {
            let on: Vec<&Ray> = rays.iter().filter(|r| r.hit.is_some()).collect();
            let col = |f: &dyn Fn(&Ray) -> f64| {
                let mut v: Vec<f64> = on.iter().map(|r| f(r)).collect();
                let (mean, med, p99, worst) = stats(&mut v);
                format!("mean {mean:.1} median {med:.1} p99 {p99:.1} worst {worst:.1}")
            };
            println!("  {name}: {} rays on the stock, wall {wall:.2} s", on.len());
            println!("    us       {}", col(&|r| r.us));
            println!("    nodes    {}", col(&|r| r.w.nodes as f64));
            println!("    tests    {}", col(&|r| r.w.tests as f64));
            println!("    poses    {}", col(&|r| r.w.poses as f64));
            println!("    spans    {}", col(&|r| r.w.spans as f64));
            println!("    looks    {}", col(&|r| r.w.looks as f64));
            println!("    moves    {}", col(&|r| r.w.moves as f64));
            println!("    look max {}", col(&|r| r.w.look_max as f64));
        };
        let (base, wall) = cast(How::STEPS, grid.as_ref());
        report("STEPS (reference)", &base, wall);
        // the slowest 1% as the reference casts them
        let mut order: Vec<usize> = (0..base.len()).filter(|&i| base[i].hit.is_some()).collect();
        order.sort_by(|&a, &b| base[b].us.total_cmp(&base[a].us));
        let slow: Vec<usize> = order[..order.len().div_ceil(100)].to_vec();
        let slow_us = |rays: &[Ray]| slow.iter().map(|&i| rays[i].us).sum::<f64>();
        for (name, how) in &variants {
            let (rays, wall) = cast(*how, grid.as_ref().filter(|_| *name != "STEPS-nogrid"));
            report(name, &rays, wall);
            let (mut piece, mut colour, mut far, mut miss, mut nrm) = (0, 0, 0, 0, 0);
            // a piece differing: of the same segment (the next stretch of one move), of the same
            // operation, of another
            let (mut same_seg, mut same_op) = (0, 0);
            let mut angles: Vec<f64> = Vec::new();
            let mut worst = 0.0f64;
            let mut worst_at = 0usize;
            let mut dts: Vec<f64> = Vec::new();
            for (i, (a, b)) in base.iter().zip(&rays).enumerate() {
                match (a.hit, b.hit) {
                    (None, None) => {}
                    (Some((ta, pa, ca, na)), Some((tb, pb, cb, nb))) => {
                        let op = |c: Option<usize>| c.map_or(0, |i| sc.pieces[i].op);
                        if pa != pb {
                            piece += 1;
                            let seg = |p: Option<usize>| p.map(|i| sc.pieces[i].seg);
                            if seg(pa) == seg(pb) {
                                same_seg += 1;
                            } else if op(pa) == op(pb) {
                                same_op += 1;
                            }
                        }
                        if op(ca) != op(cb) {
                            colour += 1;
                        }
                        let dt = (ta - tb).abs();
                        if dt > 1e-6 {
                            far += 1;
                            dts.push(dt);
                            // the piece's exit by 20,001 poses (a turning one): which is nearer
                            let dense = |pi: Option<usize>, tq: f64| -> Option<f64> {
                                let pc = sc.pieces[pi?];
                                let tr = pc.turn?;
                                let tool = &sc.tools[pc.tool as usize];
                                let (o2, d2) = if pc.frame == 0 {
                                    (eye, dirs[i])
                                } else {
                                    let g = &sc.frames[pc.frame as usize];
                                    (g.back(eye), g.back_dir(dirs[i]))
                                };
                                (0..=20000)
                                    .filter_map(|k| {
                                        let (tip, a) = tr.at(k as f64 / 20000.0);
                                        let p = marcam::exact::Piece {
                                            p: tip,
                                            v: [0.0; 3],
                                            a,
                                            turn: None,
                                            ..pc
                                        };
                                        marcam::exact::span(&p, tool, o2, d2)
                                    })
                                    .filter(|s| s.t0 <= tq + 0.05 && s.t1 >= tq - 0.05)
                                    .map(|s| s.t1)
                                    .reduce(f64::max)
                            };
                            if far <= 12 {
                                println!(
                                    "      px {},{}: reference {ta:.9} (piece {pa:?}, by 20k poses {:?}), now {tb:.9} (piece {pb:?}, by 20k poses {:?})",
                                    i % w,
                                    i / w,
                                    dense(pa, ta).map(|x| format!("{x:.9}")),
                                    dense(pb, tb).map(|x| format!("{x:.9}"))
                                );
                            }
                        }
                        if dt > worst {
                            worst = dt;
                            worst_at = i;
                        }
                        if (0..3).map(|k| (na[k] - nb[k]).abs()).fold(0.0, f64::max) > 1e-6 {
                            nrm += 1;
                            let c = (0..3).map(|k| na[k] * nb[k]).sum::<f64>().clamp(-1.0, 1.0);
                            angles.push(c.acos().to_degrees());
                        }
                    }
                    _ => miss += 1,
                }
            }
            let (_, dmed, dp99, _) = stats(&mut dts);
            let (_, amed, ap99, aworst) = stats(&mut angles);
            println!(
                "    vs reference: piece differs {piece}, colour (operation) differs {colour}, t off > 1e-6 mm {far} (median {dmed:.2e} p99 {dp99:.2e} worst {worst:.2e} mm at px {},{}), normal off > 1e-6 {nrm} (by median {amed:.1e} p99 {ap99:.1e} worst {aworst:.1e} deg), stock seen in one only {miss}
    pieces differing: {same_seg} of the same move, {same_op} of the same operation, {} of another",
                worst_at % w,
                worst_at / w,
                piece - same_seg - same_op,
            );
            let speed = |f: &dyn Fn(usize) -> f64| {
                let mut v: Vec<f64> = slow.iter().map(|&i| f(i)).collect();
                stats(&mut v).1
            };
            println!(
                "    slow 1% ({} rays): {:.0} -> {:.0} us in all, {:.1}x; per ray median {:.1}x (work: tests {:.1}x, poses {:.1}x, spans {:.1}x)",
                slow.len(),
                slow_us(&base),
                slow_us(&rays),
                slow_us(&base) / slow_us(&rays).max(1e-9),
                speed(&|i| base[i].us / rays[i].us.max(1e-9)),
                speed(&|i| base[i].w.tests as f64 / (rays[i].w.tests as f64).max(1.0)),
                speed(&|i| base[i].w.poses as f64 / (rays[i].w.poses as f64).max(1.0)),
                speed(&|i| base[i].w.spans as f64 / (rays[i].w.spans as f64).max(1.0)),
            );
        }
    }
}
