//! Material left's slowest rays on the CPU (eval/matleft-cpu-stragglers): every pixel of a view
//! cast with the current march (`How::NEW`, grid), each ray's work (nodes + poses) and time kept, then
//! the K rays with the most work (the ones the GPU's resume rounds are left with) re-timed one at a time
//! on one thread: their sum, the worst, and the wall time on 1, 4, 8 workers (longest first).
//!
//! `cargo run --release -p marcam-core --example exact_stragglers -- <project> [--setup <id>]
//!   [--cam ex,ey,ez,tx,ty,tz] [--fov 40] [--w 966 --h 496] [--k 300]`

use marcam::exact::{How, Scene, Work, GRID_H};
use marcam::{load_mesh, plan_with_mesh};
use rayon::prelude::*;
use std::path::Path;
use std::time::Instant;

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
    let k: usize = opt("--k").map_or(300, |s| s.parse().unwrap());
    for (setup, job) in &jobs {
        if opt("--setup").is_some_and(|s| s != *setup) {
            continue;
        }
        let mesh = load_mesh(job, &dir).expect("mesh");
        let tps = plan_with_mesh(job, mesh.as_ref()).expect("plan");
        let sc = Scene::of_job(job, &tps).expect("the exact stock");
        println!("{setup:?}: {} pieces", sc.pieces.len());
        let grid = sc.grid(GRID_H);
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
        let ncut: u32 = sc.pieces.iter().map(|p| p.seg + 1).max().unwrap_or(0) + sc.base;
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
        let t0 = Instant::now();
        let rays: Vec<(Option<f64>, u64, f64)> = dirs
            .par_iter()
            .map(|&d| {
                let mut wk = Work::default();
                let t = Instant::now();
                let hit = sc.cast_counted(Some(&grid), eye, d, ncut, How::NEW, &mut wk);
                (
                    hit.map(|h| h.t),
                    wk.nodes + wk.poses,
                    t.elapsed().as_secs_f64() * 1e3,
                )
            })
            .collect();
        println!(
            "whole picture ({} rays) on {} threads: {:.2} s",
            rays.len(),
            rayon::current_num_threads(),
            t0.elapsed().as_secs_f64()
        );
        println!("bar lo {:?} hi {:?}", lo, hi);
        let live: Vec<usize> = [20000u64, 22000, 24000, 26000, 28000, 32000, 40000, 60000]
            .iter()
            .map(|&x| rays.iter().filter(|r| r.1 > x).count())
            .collect();
        println!("rays with work over 20000, +2000 per round (22k, 24k, 26k, 28k, 32k, 40k, 60k): {live:?}");
        let mut order: Vec<usize> = (0..rays.len()).collect();
        order.sort_by(|&a, &b| rays[b].1.cmp(&rays[a].1));
        let mut ms: Vec<f64> = rays.iter().map(|r| r.2).collect();
        ms.sort_by(|a, b| a.total_cmp(b));
        let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
        println!(
            "per ray ms (parallel run): median {:.3} p99 {:.2} p99.9 {:.2} max {:.1}",
            at(0.5),
            at(0.99),
            at(0.999),
            ms[ms.len() - 1]
        );
        // the K with the most work, one at a time on this thread
        let kk = k.max(1000).min(order.len());
        let top: Vec<usize> = order[..kk].to_vec();
        let solo: Vec<f64> = top
            .iter()
            .map(|&i| {
                let mut wk = Work::default();
                let t = Instant::now();
                let _ = sc.cast_counted(Some(&grid), eye, dirs[i], ncut, How::NEW, &mut wk);
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        println!(
            "work (nodes+poses) of the rank 1, 10, 100, 300, 1000 ray: {:?}",
            [1usize, 10, 100, 300, 1000].map(|r| rays[order[(r - 1).min(order.len() - 1)]].1)
        );
        if let Some(dir) = opt("--dump") {
            // the scene as the page packs it, the top `k` rays and their native hits, for the WASM run
            std::fs::create_dir_all(&dir).unwrap();
            let (pieces, _, _) = sc.packed();
            let bytes: Vec<u8> = pieces.iter().flat_map(|f| f.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/pieces.bin"), bytes).unwrap();
            let tools: Vec<[f64; 4]> = sc
                .tools
                .iter()
                .map(|t| [t.radius, if t.ball { 1.0 } else { 0.0 }, t.cone, t.tip])
                .collect();
            let mut rv = Vec::new();
            let mut hv = Vec::new();
            for &i in &order[..k.min(order.len())] {
                rv.extend([eye[0], eye[1], eye[2], dirs[i][0], dirs[i][1], dirs[i][2]]);
                let h = sc.cast_through(Some(&grid), eye, dirs[i], ncut);
                hv.push(h.map(|h| {
                    vec![
                        1.0,
                        h.t,
                        h.piece.map_or(-1.0, |p| p as f64),
                        h.colour.map_or(-1.0, |p| p as f64),
                        h.normal[0],
                        h.normal[1],
                        h.normal[2],
                    ]
                }));
            }
            let j = serde_json::json!({"stock": sc.stock_json(), "tools": tools, "cut": ncut, "rays": rv, "native": hv});
            std::fs::write(format!("{dir}/scene.json"), j.to_string()).unwrap();
        }
        for kq in [50usize, 100, 300, 1000].into_iter().filter(|&q| q <= kk) {
            let mut v: Vec<f64> = solo[..kq].to_vec();
            v.sort_by(|a, b| b.total_cmp(a));
            let sum: f64 = v.iter().sum();
            let wall = |n: usize| {
                let mut b = vec![0.0f64; n];
                for x in &v {
                    let j = (0..n).min_by(|&a, &c| b[a].total_cmp(&b[c])).unwrap();
                    b[j] += x;
                }
                b.iter().cloned().fold(0.0, f64::max)
            };
            println!(
                "  top {kq:4} by work: sum {:.0} ms, worst {:.1} ms, median {:.1} ms; wall on 1/4/8 workers {:.0}/{:.0}/{:.0} ms",
                sum, v[0], v[v.len() / 2], wall(1), wall(4), wall(8)
            );
        }
    }
}
