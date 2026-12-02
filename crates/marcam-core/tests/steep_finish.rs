//! Finishing up and down steep walls: the straight move between two points the tool
//! is dropped at must not go through the wall between them (it looked at the middle only).

use marcam::dropcutter::Cutter;
use marcam::mesh::Mesh;
use marcam::strategy::three_axis::DropCutter3;
use marcam::{plan_with_mesh, Move};
use serde_json::json;

/// A 40 x 40 x 10 block with a 20 x 20 pocket 6 deep, its walls `draft` wider at the top, and a
/// 4 x 4 step `step` high in the pocket's floor.
fn block(draft: f64, step: f64) -> Mesh {
    let mut t: Vec<[[f64; 3]; 3]> = Vec::new();
    let mut ring = |lo: (f64, f64), hi: (f64, f64)| {
        // between a square of half size lo.0 at lo.1 and one of hi.0 at hi.1
        let sq = |s: (f64, f64)| {
            [
                [-s.0, -s.0, s.1],
                [s.0, -s.0, s.1],
                [s.0, s.0, s.1],
                [-s.0, s.0, s.1],
            ]
        };
        let (a, b) = (sq(lo), sq(hi));
        for k in 0..4 {
            let n = (k + 1) % 4;
            t.push([a[k], a[n], b[n]]);
            t.push([a[k], b[n], b[k]]);
        }
    };
    ring((20.0, -10.0), (20.0, 0.0));
    ring((20.0, 0.0), (10.0 + draft, 0.0));
    ring((10.0 + draft, 0.0), (10.0, -6.0));
    ring((10.0, -6.0), (2.03, -6.0));
    ring((2.03, -6.0), (2.03, -6.0 + step));
    let z = -6.0 + step;
    t.push([[-2.03, -2.03, z], [2.03, -2.03, z], [2.03, 2.03, z]]);
    t.push([[-2.03, -2.03, z], [2.03, 2.03, z], [-2.03, 2.03, z]]);
    Mesh {
        triangles: t,
        faces: vec![],
    }
}

/// How deep the moves go into the part with the tool 0.03 mm slimmer (mm), and how many there are.
fn worst(name: &str, m: &Mesh, ty: &str, kind: &str, extra: serde_json::Value) -> (f64, usize) {
    let d = 3.175;
    let mut op = json!({"id": "op1", "type": ty, "tool": 1, "x_range": [-20.0, 20.0], "y_range": [-20.0, 20.0],
        "floor": -6.0, "feed": 300.0, "plunge_feed": 60.0});
    if ty == "raster3d" {
        for (k, v) in [("stepover", 0.63), ("sample", 0.4), ("step_down", 10.0)] {
            op[k] = json!(v);
        }
    }
    for (k, v) in extra.as_object().unwrap() {
        op[k] = v.clone();
    }
    let project = json!({
        "schema_version": "0.2", "name": "steep", "models": [],
        "tools": [{"number": 1, "description": "t", "kind": kind, "diameter": d, "flute_length": 12}],
        "setups": [{
            "id": "vise1", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-20.0, -20.0, -10.0], "max": [20.0, 20.0, 0.0]},
            "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000, "operations": [op],
            "outputs": [{"name": "f", "title": "f", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, Some(m)).unwrap();
    // (what still cuts into the part goes sideways into it by more)
    let r = d / 2.0 - 0.03;
    let dc = DropCutter3::new(
        m,
        if kind == "ball" {
            Cutter::Ball { radius: r }
        } else {
            Cutter::Flat { radius: r }
        },
    );
    let mut p = [f64::NAN; 3];
    let (mut w, mut n, mut at) = (0.0f64, 0, [0.0; 3]);
    for mv in &tps[0].moves {
        match mv {
            Move::Rapid3 { x, y, z } => {
                for (k, v) in [x, y, z].into_iter().enumerate() {
                    if let Some(v) = v {
                        p[k] = *v;
                    }
                }
            }
            Move::Line3 { x, y, z, .. } => {
                let q = [*x, *y, *z];
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                if len.is_finite() {
                    let k = (len / 0.01).ceil().max(1.0) as usize;
                    for i in 0..=k {
                        let t = i as f64 / k as f64;
                        let a = [0, 1, 2].map(|c| p[c] + (q[c] - p[c]) * t);
                        let g = dc.z_at(a[0], a[1], -20.0) - a[2];
                        if g > w {
                            (w, at) = (g, a);
                        }
                    }
                    n += 1;
                }
                p = q;
            }
            _ => {}
        }
    }
    eprintln!("{name}: {w:.3} mm into the part at {at:.2?}, {n} moves");
    (w, n)
}

/// Each block, its drafts, with a ball and a flat tool, in each way of `extras`.
fn none_gouges(ty: &str, extras: &[serde_json::Value]) {
    let mut bad = Vec::new();
    for draft in [0.0, 0.1, 0.5, 2.0] {
        for step in [0.15, 1.0] {
            let m = block(draft, step);
            for kind in ["ball", "flat"] {
                for extra in extras {
                    let name = format!("{ty}: draft {draft}, step {step}, {kind}, {extra}");
                    let (w, n) = worst(&name, &m, ty, kind, extra.clone());
                    assert!(n > 50, "{name}: {n} moves");
                    // (0.03 slimmer: a ball's tip is 0.03 lower than the tool's)
                    if w > 0.05 {
                        bad.push(format!("{name}: {w:.3}"));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} bad:
{}",
        bad.len(),
        bad.join(
            "
"
        )
    );
}

#[test]
fn a_parallel_finish_keeps_out_of_steep_walls() {
    let mut extras = Vec::new();
    for angle in [0.0, 37.0, 90.0] {
        extras.push(json!({"angle": angle}));
        extras.push(json!({"angle": angle, "pattern": "one_way", "sample": 0.3}));
        extras.push(json!({"angle": angle, "smoothing": 0.01}));
    }
    none_gouges("raster3d", &extras);
}

#[test]
fn a_waterline_keeps_out_of_steep_walls() {
    none_gouges(
        "waterline",
        &[
            json!({"step_down": 0.5, "sample": 0.3, "min_slope": 0.0}),
            json!({"step_down": 0.5, "sample": 0.3, "min_slope": 30.0, "direction": "conventional"}),
            json!({"step_down": 0.7, "sample": 0.1, "min_slope": 30.0, "smoothing": 0.01}),
        ],
    );
}

#[test]
fn an_adaptive_finish_keeps_out_of_steep_walls() {
    none_gouges(
        "adaptive_finish",
        &[
            json!({"finish": 0.5}),
            json!({"finish": 1.0}),
            // (rows on the walls too, and levels on the floors)
            json!({"finish": 1.0, "slope_shallow": 90.0, "slope_steep": 90.0}),
            json!({"finish": 1.0, "slope_shallow": 0.0, "slope_steep": 0.0}),
            json!({"finish": 1.0, "smoothing": 0.0, "finish_depth": 0.3}),
        ],
    );
}
