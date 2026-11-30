//! The exact stock's mesh of a project's first setup: how long it takes, how big it is and how far
//! it is from the exact stock, on each grid.
//!
//! `cargo run --release -p marcam-core --example exact_mesh -- <project> <h,h,..> [--one]`
use marcam::exact::Scene;
use marcam::exact_mesh::Mesher;
use rayon::prelude::*;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .map(|i| args[i + 1].clone())
    };
    let bytes = std::fs::read(&args[0]).unwrap();
    let (text, dir) = if marcam::project_file::is_bundle(&bytes) {
        let (toml, files) = marcam::project_file::read_bundle(&bytes).unwrap();
        let dir = std::env::temp_dir().join(format!("exact_mesh_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, data) in files {
            std::fs::write(dir.join(&name), data).unwrap();
        }
        (toml, dir)
    } else {
        (
            String::from_utf8(bytes).unwrap(),
            std::path::Path::new(&args[0])
                .parent()
                .unwrap()
                .to_path_buf(),
        )
    };
    let libs = marcam::profiles::builtin_libraries();
    let load = |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &load).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &dir).unwrap();
    let t = Instant::now();
    let tps = marcam::plan_with_mesh(job, mesh.as_ref()).unwrap();
    println!("plan {} ms", t.elapsed().as_millis());
    let t = Instant::now();
    let sc = Scene::of_job(job, &tps).unwrap();
    println!(
        "scene {} ms: {} pieces, box {:?} to {:?}",
        t.elapsed().as_millis(),
        sc.pieces.len(),
        sc.shape.lo,
        sc.shape.hi
    );
    if let Some(f) = opt("--save") {
        // (for the wasm's timing: the scene's pieces, packed, and the stock)
        let (p, _, _) = sc.packed();
        let tools: Vec<[f64; 4]> = sc
            .tools
            .iter()
            .map(|t| [t.radius, f64::from(t.ball), t.cone, t.tip])
            .collect();
        std::fs::write(
            format!("{f}.json"),
            serde_json::json!({"stock": sc.stock_json(), "tools": tools}).to_string(),
        )
        .unwrap();
        let b: Vec<u8> = p.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(format!("{f}.bin"), b).unwrap();
    }
    let one_thread = args.iter().any(|a| a == "--one");
    for h in args[1].split(',').map(|v| v.parse::<f64>().unwrap()) {
        let m = Mesher::new(&sc, u32::MAX, h);
        let t = Instant::now();
        let chunks: Vec<_> = if one_thread {
            (0..m.chunks()).map(|b| m.chunk(b)).collect()
        } else {
            (0..m.chunks())
                .into_par_iter()
                .with_max_len(1)
                .map(|b| m.chunk(b))
                .collect()
        };
        let s = t.elapsed().as_secs_f64();
        let (mut pos, mut tri): (Vec<[f32; 3]>, Vec<u32>) = (Vec::new(), Vec::new());
        let mut big = 0;
        for c in chunks.iter().flatten() {
            let first = pos.len() as u32;
            pos.extend(c.pos.as_chunks::<3>().0);
            tri.extend(c.idx.iter().map(|i| i + first));
            big = big.max(c.op.len());
        }
        println!(
            "h {h}: {s:.2} s on {} threads; {} of {} chunks, {} vertices (the most in one {big}), {} triangles, {:.1} MB (position 12, normal 4, op 2, index 2)",
            if one_thread { 1 } else { rayon::current_num_threads() },
            chunks.iter().flatten().count(),
            m.chunks(),
            pos.len(),
            tri.len() / 3,
            (pos.len() * 18 + tri.len() * 2) as f64 / 1e6
        );
        deviation(&sc, &pos, &tri, h);
        if let Some(f) = opt("--out") {
            let mut b: Vec<u8> = Vec::new();
            b.extend((pos.len() as u32).to_le_bytes());
            b.extend((tri.len() as u32).to_le_bytes());
            for p in &pos {
                for v in p {
                    b.extend(v.to_le_bytes());
                }
            }
            for i in &tri {
                b.extend(i.to_le_bytes());
            }
            std::fs::write(format!("{f}_{h}.bin"), b).unwrap();
        }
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

/// The mesh off the exact surface: points of its triangles (along their normals, and along the six
/// axes, the nearest), and points of the exact surface (as rays from all round see it) off the mesh.
fn deviation(sc: &Scene, pos: &[[f32; 3]], tri: &[u32], h: f64) {
    let mut s = 12345u64;
    let mut rnd = || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    };
    let p = |i: u32| pos[i as usize].map(|v| v as f64);
    // by area
    let mut acc = Vec::with_capacity(tri.len() / 3);
    let mut a = 0.0;
    for t in tri.chunks(3) {
        let n = cross(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])));
        a += 0.5 * dot(n, n).sqrt();
        acc.push(a);
    }
    let samples: Vec<([f64; 3], [f64; 3])> = (0..6000)
        .map(|_| {
            let k = acc.partition_point(|&v| v < rnd() * a).min(acc.len() - 1);
            let t = &tri[3 * k..3 * k + 3];
            let (mut u, mut v) = (rnd(), rnd());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let (q0, e1, e2) = (p(t[0]), sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])));
            let n = cross(e1, e2);
            let l = dot(n, n).sqrt().max(1e-12);
            (
                [0, 1, 2].map(|c| q0[c] + u * e1[c] + v * e2[c]),
                n.map(|c| c / l),
            )
        })
        .collect();
    let t0 = Instant::now();
    let held = |x: [f64; 3]| {
        let mut hh = !sc.shape.holds(x);
        if !hh {
            sc.query(x, u32::MAX, &mut |i| {
                hh = hh || sc.held(&sc.pieces[i], x, 1e-9).is_some();
            });
        }
        hh
    };
    let d1: Vec<(f64, f64)> = samples
        .par_iter()
        .map(|(q, n)| {
            let mut best = f64::INFINITY;
            let mut ang = 0.0;
            let mut dirs = vec![*n];
            for k in 0..3 {
                for sg in [1.0, -1.0] {
                    let mut e = [0.0; 3];
                    e[k] = sg;
                    dirs.push(e);
                }
            }
            for (k, e) in dirs.iter().enumerate() {
                // from the air a way out along it, back in
                for out in [0.02, 0.1, 0.4] {
                    let o = [0, 1, 2].map(|c| q[c] + out * e[c]);
                    if !held(o) {
                        continue;
                    }
                    if let Some(hit) = sc.cast(o, e.map(|v| -v), u32::MAX) {
                        let d = (hit.t - out).abs();
                        if d < best {
                            best = d;
                            ang = dot(hit.normal, *n).clamp(-1.0, 1.0).acos().to_degrees();
                        }
                    }
                    break;
                }
                if k == 0 && best < 0.002 {
                    break;
                }
            }
            (best, ang)
        })
        .collect();
    let show = |what: &str, mut d: Vec<f64>| {
        d.sort_by(f64::total_cmp);
        let q = |f: f64| d[((d.len() - 1) as f64 * f) as usize];
        println!(
            "   {what}: {} points: median {:.4}, 95% {:.4}, 99% {:.4}, 99.9% {:.4}, max {:.4}; over 0.02: {}, over 0.05: {}, none found: {}",
            d.len(),
            q(0.5),
            q(0.95),
            q(0.99),
            q(0.999),
            q(1.0),
            d.iter().filter(|v| **v > 0.02).count(),
            d.iter().filter(|v| **v > 0.05).count(),
            d.iter().filter(|v| !v.is_finite()).count()
        );
    };
    show("mesh to exact, mm", d1.iter().map(|d| d.0).collect());
    show(
        "its facets' normals off, degrees",
        d1.iter().map(|d| d.1).collect(),
    );
    // the exact surface to the mesh
    let cell = (2.0 * h).max(0.2);
    let mut grid: std::collections::HashMap<[i32; 3], Vec<u32>> = std::collections::HashMap::new();
    for (k, t) in tri.chunks(3).enumerate() {
        let v = [p(t[0]), p(t[1]), p(t[2])];
        let lo = [0, 1, 2].map(|c| (v[0][c].min(v[1][c]).min(v[2][c]) / cell).floor() as i32);
        let hi = [0, 1, 2].map(|c| (v[0][c].max(v[1][c]).max(v[2][c]) / cell).floor() as i32);
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    grid.entry([x, y, z]).or_default().push(k as u32);
                }
            }
        }
    }
    let (lo, hi) = (sc.shape.lo, sc.shape.hi);
    let rays: Vec<([f64; 3], [f64; 3])> = (0..6000)
        .map(|_| {
            let at = [0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * rnd());
            let d = [rnd() - 0.5, rnd() - 0.5, rnd() - 0.5];
            let l = dot(d, d).sqrt();
            let d = d.map(|v| v / l);
            ([0, 1, 2].map(|k| at[k] - 200.0 * d[k]), d)
        })
        .collect();
    let d2: Vec<f64> = rays
        .par_iter()
        .filter_map(|(o, d)| {
            let hit = sc.cast(*o, *d, u32::MAX)?;
            let x = [0, 1, 2].map(|k| o[k] + d[k] * hit.t);
            let g = x.map(|v| (v / cell).floor() as i32);
            let mut best = f64::INFINITY;
            for a in -1..=1 {
                for b in -1..=1 {
                    for c in -1..=1 {
                        if let Some(l) = grid.get(&[g[0] + a, g[1] + b, g[2] + c]) {
                            for &k in l {
                                let t = &tri[3 * k as usize..3 * k as usize + 3];
                                best = best.min(dist(x, [p(t[0]), p(t[1]), p(t[2])]));
                            }
                        }
                    }
                }
            }
            Some(best)
        })
        .collect();
    show("exact to mesh, mm", d2);
    println!("   (measured in {:.1} s)", t0.elapsed().as_secs_f64());
}

fn dist(p: [f64; 3], t: [[f64; 3]; 3]) -> f64 {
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
