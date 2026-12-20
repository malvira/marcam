//! The 4-axis finishes up and down steep walls (fins round a hub, a collar, a square block): the
//! straight moves between the points the tool is dropped at must not go through a wall between.

use marcam::dropcutter::{Cutter, DropCutter};
use marcam::mesh::Mesh;
use marcam::{plan_with_mesh, Move};
use serde_json::{json, Value};

fn quad(t: &mut Vec<[[f64; 3]; 3]>, p: [[f64; 3]; 4]) {
    t.push([p[0], p[1], p[2]]);
    t.push([p[0], p[2], p[3]]);
}

/// A wall `thick` round the axis at `at` degrees (twisting by `twist` a mm) from X `x0` to `x1`,
/// out to radius `top`, its ends square.
fn wall(t: &mut Vec<[[f64; 3]; 3]>, at: f64, twist: f64, thick: f64, x0: f64, x1: f64, top: f64) {
    let n = 40;
    let h = thick / 2.0;
    let c = |x: f64, r: f64, v: f64| {
        let a = (at + twist * (x - x0)).to_radians();
        [x, r * a.cos() - v * a.sin(), r * a.sin() + v * a.cos()]
    };
    for j in 0..n {
        let (a, b) = (
            x0 + (x1 - x0) * j as f64 / n as f64,
            x0 + (x1 - x0) * (j + 1) as f64 / n as f64,
        );
        quad(
            t,
            [c(a, 5.0, -h), c(a, top, -h), c(b, top, -h), c(b, 5.0, -h)],
        );
        quad(
            t,
            [c(a, top, -h), c(a, top, h), c(b, top, h), c(b, top, -h)],
        );
        quad(t, [c(b, 5.0, h), c(b, top, h), c(a, top, h), c(a, 5.0, h)]);
    }
    quad(
        t,
        [c(x0, 5.0, h), c(x0, top, h), c(x0, top, -h), c(x0, 5.0, -h)],
    );
    quad(
        t,
        [c(x1, 5.0, -h), c(x1, top, -h), c(x1, top, h), c(x1, 5.0, h)],
    );
}

/// A hub of radius 6, X -40 to 0, with four twisting fins, a collar and a square block on it.
fn hub() -> Mesh {
    let mut t = Vec::new();
    let n = 90;
    let at = |x: f64, r: f64, i: usize| {
        let a = i as f64 * std::f64::consts::TAU / n as f64;
        [x, r * a.cos(), r * a.sin()]
    };
    for i in 0..n {
        let rows = [
            (-40.0, 6.0),
            (-15.97, 6.0),
            (-15.97, 9.0),
            (-12.03, 9.0),
            (-12.03, 6.0),
            (0.0, 6.0),
        ];
        for w in rows.windows(2) {
            let ((xa, ra), (xb, rb)) = (w[0], w[1]);
            quad(
                &mut t,
                [
                    at(xa, ra, i),
                    at(xa, ra, i + 1),
                    at(xb, rb, i + 1),
                    at(xb, rb, i),
                ],
            );
        }
    }
    for k in 0..4 {
        wall(&mut t, 90.0 * k as f64, 2.0, 2.0, -37.97, -22.03, 12.0);
    }
    wall(&mut t, 30.0, 0.0, 5.0, -8.97, -4.03, 9.0);
    Mesh {
        triangles: t,
        faces: vec![],
    }
}

/// How deep the moves go into the part with the tool 0.03 mm slimmer (mm), and how many there are.
fn worst(name: &str, m: &Mesh, ty: &str, kind: &str, extra: Value) -> (f64, usize) {
    let d = 3.175;
    let mut op = json!({"id": "op1", "type": ty, "tool": 1, "x_range": [-39.0, -1.0],
        "feed": 600.0, "plunge_feed": 60.0});
    for (k, v) in extra.as_object().unwrap() {
        op[k] = v.clone();
    }
    let project = json!({
        "schema_version": "0.2", "name": "steep", "models": [],
        "tools": [{"number": 1, "description": "t", "kind": kind, "diameter": d, "flute_length": 12}],
        "setups": [{
            "id": "s1", "kind": "rotary", "machine": "makera-z1-4axis",
            "stock": {"shape": "cylinder", "radius": 12.7, "length": 60.0},
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": [], "spindle_rpm": 12000, "operations": [op],
            "outputs": [{"name": "f", "title": "f", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, Some(m)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let r = d / 2.0 - 0.03;
    let slim = if kind == "ball" {
        Cutter::Ball { radius: r }
    } else {
        Cutter::Flat { radius: r }
    };
    let dc = DropCutter::reaching(m, slim, 2.0 * d);
    // (where the tool is: X, the tip's height, A, and how far off the axis in Y)
    let mut p = [f64::NAN; 4];
    let (mut w, mut n, mut at) = (0.0f64, 0, [0.0; 4]);
    for mv in &tps[0].moves {
        let (q, cuts) = match *mv {
            Move::Rapid { x, r, a, .. } => (
                [x.unwrap_or(p[0]), r.unwrap_or(p[1]), a.unwrap_or(p[2]), 0.0],
                false,
            ),
            Move::Plunge { r, .. } => ([p[0], r, p[2], 0.0], true),
            Move::Cut { x, r, a, .. } => ([x, r, a, 0.0], true),
            Move::Pose { tip, axis, feed } => {
                let before = if p[2].is_finite() { p[2] } else { 0.0 };
                let a = marcam::kinematics::solve_a(axis, before).unwrap();
                let t = marcam::kinematics::to_machine(tip, a);
                ([t[0], t[2], a, t[1]], feed.is_some())
            }
            _ => continue,
        };
        if cuts && p.iter().all(|v| v.is_finite()) {
            let len = (q[0] - p[0]).hypot((q[2] - p[2]).to_radians() * q[1].max(p[1]));
            let k = (len / 0.015).ceil().max(1.0) as usize;
            for i in 0..=k {
                let t = i as f64 / k as f64;
                let s = [0, 1, 2, 3].map(|c| p[c] + (q[c] - p[c]) * t);
                let g = dc.radius_at_offset(s[0], s[2], s[3], 0.0) - s[1];
                if g > w {
                    (w, at) = (g, s);
                }
            }
            n += 1;
        }
        p = q;
    }
    eprintln!("{name}: {w:.3} mm into the part at {at:.2?}, {n} moves");
    (w, n)
}

fn none_gouges(ty: &str, kinds: &[&str], extras: &[Value]) {
    let m = hub();
    let mut bad = Vec::new();
    for kind in kinds {
        for extra in extras {
            let name = format!("{ty}: {kind}, {extra}");
            let (w, n) = worst(&name, &m, ty, kind, extra.clone());
            assert!(n > 50, "{name}: {n} moves");
            if w > 0.05 {
                bad.push(format!("{name}: {w:.3}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} bad:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_retired_rotary_finish_keeps_out_of_steep_walls() {
    none_gouges(
        "rotary_finish",
        &["ball", "flat"],
        &[
            json!({"pattern": "along", "stepover_mm": 0.6}),
            json!({"pattern": "along", "stepover_mm": 0.6, "sample_mm": 0.4, "smoothing": 0.01}),
            json!({"pattern": "around", "stepover_mm": 0.6}),
            json!({"pattern": "around", "stepover_mm": 0.6, "sample_deg": 4.0, "clean_walls": false, "smoothing": 0.01}),
        ],
    );
}

#[test]
fn a_rotary_parallel_keeps_out_of_steep_walls() {
    let mut extras = Vec::new();
    for style in ["line", "circular", "spiral"] {
        extras.push(json!({"pattern": style, "stepover_mm": 0.6}));
        extras.push(json!({"pattern": style, "stepover_mm": 0.6, "sample_mm": 0.4, "sample_deg": 4.0, "lead_in": 1.0, "smoothing": 0.01}));
    }
    none_gouges("rotary_parallel", &["ball", "flat"], &extras);
}

#[test]
fn a_rotary_flowline_keeps_out_of_steep_walls() {
    none_gouges(
        "rotary_flowline",
        &["ball"],
        &[
            json!({"x_range": [-36.0, -24.0], "stepover_mm": 0.5}),
            json!({"x_range": [-36.0, -24.0], "stepover_mm": 0.5, "span": "sector", "sample_mm": 0.5}),
            json!({"x_range": [-36.0, -24.0], "stepover_mm": 0.5, "sides": "both"}),
            json!({"x_range": [-39.0, -1.0], "stepover_mm": 0.5}),
        ],
    );
}

#[test]
fn a_rotary_wall_finish_keeps_out_of_steep_walls() {
    none_gouges(
        "rotary_wall",
        &["ball"],
        &[
            json!({"x_range": [-36.0, -24.0], "step_down": 0.6}),
            json!({"x_range": [-36.0, -24.0], "step_down": 0.6, "y_offset": 1.0}),
            json!({"x_range": [-39.0, -1.0], "step_down": 0.6}),
        ],
    );
}

#[test]
fn a_rotary_adaptive_finish_keeps_out_of_steep_walls() {
    none_gouges(
        "rotary_adaptive_finish",
        &["ball"],
        &[
            json!({"finish": 1.0}),
            json!({"finish": 1.0, "y_offset": 0.0, "smoothing": 0.0}),
        ],
    );
}
