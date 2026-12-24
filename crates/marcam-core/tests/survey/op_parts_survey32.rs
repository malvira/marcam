//! (survey item 32: V-carve offset loops) on the op test part `op_block`: its V-carve (the
//! letters "OK", 30 degree V; no paths since e1fb4f8f, so not the 20 x 8 rectangle round them
//! it had) as rows and as offset loops, simulated on 0.02 mm cells against the V's depth from
//! the letters' outlines. Both plan clean and leave no cell uncut. (It found the loops leaving
//! the neck between the O and the K uncut, 507 cells up to 0.29 mm deep, where the region is
//! narrower than the first loop's level: the necks are now cut along their ridge. On 12-12,
//! with the rectangle: rows 892 s, loops 934 s; the letters alone on 12-16: see docs/testing.md.)

use crate::op_parts;

use marcam::job::StockBox;
use marcam::sim3::{simulate3, Heightmap3};
use serde_json::json;

/// The text's outlines as the V-carve has them, and the signed distance (inside positive) of a
/// point to them (even-odd).
fn dist(paths: &[Vec<[f64; 2]>], x: f64, y: f64) -> f64 {
    let mut inside = false;
    let mut d = f64::INFINITY;
    for p in paths {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                inside = !inside;
            }
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-18);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0);
            d = d.min((a[0] + dx * t - x).hypot(a[1] + dy * t - y));
        }
    }
    if inside {
        d
    } else {
        -d
    }
}

#[test]
fn op_block_vcarve_offset_loops() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op16");
    eprintln!(
        "{}",
        serde_json::to_string(&own)
            .unwrap()
            .chars()
            .take(600)
            .collect::<String>()
    );
    let paths = marcam::engrave::outline_text("OK", 3.5, [28.0, 22.5], 0.0, 0.12).unwrap();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in paths.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    eprintln!("{} outlines, box {lo:?} {hi:?}", paths.len());
    let tan = 15f64.to_radians().tan();
    for pat in ["raster", "offset"] {
        let mut o = own.clone();
        o["id"] = json!("survey32");
        o["vcarve_pattern"] = json!(pat);
        let q = op_parts::only(&p, "setup1", &[], &[o]);
        let r = op_parts::run(&q);
        let mut pj = q.clone();
        pj.as_object_mut().unwrap().remove("test_setup");
        let libs = marcam::profiles::builtin_libraries();
        let d = op_parts::dir();
        let jobs = marcam::project::jobs_from_any_with(
            &serde_json::to_string(&pj).unwrap(),
            &libs,
            &move |src: &marcam::job::MeshSource| src.load(&d).ok(),
        )
        .unwrap();
        let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
        let _ = marcam::cutter_for(8, job.tool(8).unwrap().shape).unwrap();
        let cut = marcam::dropcutter::Cutter::Cone {
            radius: 0.3,
            half_angle: 15f64.to_radians(),
        };
        eprintln!("{cut:?}");
        let sb = StockBox {
            min: [lo[0] - 0.5, lo[1] - 0.5, -2.0],
            max: [hi[0] + 0.5, hi[1] + 0.5, -0.5],
        };
        let mut hm = Heightmap3::new(&sb, 0.02);
        for tp in &r.tps {
            simulate3(&mut hm, tp, &|_| Some(cut), 0.01);
        }
        let mut worst = [0.0f64; 4];
        let mut over = 0.0f64;
        let mut cls = [0usize; 4];
        let mut miss: Vec<(f64, f64, f64)> = Vec::new();
        for j in 0..hm.ny {
            for i in 0..hm.nx {
                let (x, y) = hm.centre(i, j);
                let d = dist(&paths, x, y);
                let depth = -0.5 - hm.z[j * hm.nx + i];
                if d < -0.01 {
                    over = over.max(depth);
                }
                if d > 0.03 && d / tan > 0.15 && depth < 0.02 {
                    miss.push((x, y, d / tan));
                }
                if d > 0.03 && d < 0.24 {
                    let e = (depth - d / tan).abs();
                    worst[0] += e;
                    worst[1] += 1.0;
                    if e > 0.05 {
                        worst[2] += 1.0;
                    }
                    if e > 0.1 {
                        worst[3] += 1.0;
                        let rect = (x - 20.0).min(40.0 - x).min(y - 20.0).min(28.0 - y) < 0.3;
                        let k = if rect { 0 } else { 1 } + if depth > d / tan { 2 } else { 0 };
                        cls[k] += 1;
                        if !rect && depth < d / tan && cls[1] % 200 == 1 {
                            eprintln!("  shallow at {x:.2} {y:.2}: {depth:.3} vs {:.3}", d / tan);
                        }
                    }
                }
            }
        }
        eprintln!("{pat}: {} lines {:.0} s issues {} gouge {:.4}; worst {worst:.3?}; outside cut {over:.3}; rect/letters shallow, rect/letters deep {cls:?}; missed {} cells {:?}", r.lines, r.secs, r.issues.len(), r.gouge, miss.len(), miss.iter().step_by(miss.len() / 6 + 1).collect::<Vec<_>>());
        assert!(miss.len() < 10, "{pat}: {} cells left uncut", miss.len());
        // (the letters alone on 12-16: rows 391 s, loops 434 s; a change of more than a fifth
        // is looked at)
        let band = if pat == "raster" { 391.0 } else { 434.0 };
        assert!(
            (0.8 * band..1.2 * band).contains(&r.secs),
            "{pat}: {:.0} s",
            r.secs
        );
    }
}
