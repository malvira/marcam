//! The gouge check where the tool only touches the part (2026-12-12): a 1 mm ball at the end of
//! a rotary finish's range, touching the face of a shoulder or disc beside it and the slope
//! under it, read as cutting the face's height into the part (op_sculpt 1.57 mm, op_impeller
//! 0.50 mm), where the ball's exact distance to the part's triangles is its radius.

use std::path::{Path, PathBuf};

fn op_tests() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests")
}

/// The project's `setup`th setup planned: the gouge check's deepest, where, and the deepest a
/// 1 mm ball over the moves within 0.3 mm of `x` really is in the part (its exact distance to
/// the triangles).
fn checked(text: &str, dir: &Path, setup: usize, x: f64) -> (f64, Option<(f64, f64)>, f64) {
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(dir).ok())
        .unwrap()
        .remove(setup)
        .1;
    let mesh = marcam::load_mesh(&job, dir).unwrap().unwrap();
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&job, &tps, Some(&mesh)).unwrap();
    // (the finish's moves: after its own marker, the last operation)
    let last = tps[0]
        .moves
        .iter()
        .rposition(|m| matches!(m, marcam::Move::Operation { .. }))
        .unwrap();
    let (mut r, mut a, mut deepest) = (None::<f64>, 0.0, f64::NEG_INFINITY);
    let mut xs = None::<f64>;
    for m in &tps[0].moves[last..] {
        let (px, pr, pa) = match *m {
            marcam::Move::Cut { x, r, a, .. } => (Some(x), Some(r), a),
            marcam::Move::Plunge { r, .. } => (xs, Some(r), a),
            marcam::Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                (xs, r, a) = (nx.or(xs), nr.or(r), na.unwrap_or(a));
                continue;
            }
            _ => continue,
        };
        (xs, r, a) = (px, pr, pa);
        if let (Some(px), Some(pr)) = (px, pr) {
            if (px - x).abs() <= 0.3 {
                deepest = deepest.max(ball_in(&mesh, px, pr, pa, 1.0));
            }
        }
    }
    (g[0].max_depth, g[0].at, deepest)
}

/// How far a ball of radius `rb`, its tip at radius `r` over X `x` with the part at A `a`, is
/// in the part's triangles (its radius less its distance to the nearest).
fn ball_in(mesh: &marcam::Mesh, x: f64, r: f64, a: f64, rb: f64) -> f64 {
    let c = marcam::kinematics::to_part([x, 0.0, r + rb], a);
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let mut best = f64::INFINITY;
    for t in &mesh.triangles {
        // (the nearest point of the triangle: by its Voronoi regions)
        let (p0, p1, p2) = (t[0], t[1], t[2]);
        let (e1, e2, v) = (sub(p1, p0), sub(p2, p0), sub(c, p0));
        let (d1, d2) = (dot(e1, v), dot(e2, v));
        let (d3, d4) = (dot(e1, sub(c, p1)), dot(e2, sub(c, p1)));
        let (d5, d6) = (dot(e1, sub(c, p2)), dot(e2, sub(c, p2)));
        let (vc, vb, va) = (d1 * d4 - d3 * d2, d5 * d2 - d1 * d6, d3 * d6 - d5 * d4);
        let at = |s: f64, u: f64| {
            [
                p0[0] + e1[0] * s + e2[0] * u,
                p0[1] + e1[1] * s + e2[1] * u,
                p0[2] + e1[2] * s + e2[2] * u,
            ]
        };
        let q = if d1 <= 0.0 && d2 <= 0.0 {
            p0
        } else if d3 >= 0.0 && d4 <= d3 {
            p1
        } else if d6 >= 0.0 && d5 <= d6 {
            p2
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            at(d1 / (d1 - d3), 0.0)
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            at(0.0, d2 / (d2 - d6))
        } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            at(1.0 - w, w)
        } else {
            let n = 1.0 / (va + vb + vc);
            at(vb * n, vc * n)
        };
        let d = sub(c, q);
        best = best.min(dot(d, d).sqrt());
    }
    rb - best
}

#[test]
fn op_sculpts_finish_against_the_bulb_is_not_in_the_part() {
    let dir = op_tests();
    let bytes = std::fs::read(dir.join("op_sculpt.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    // its rotary finish (section 1, the elliptical prism) out to the bulb's foot at X -10
    let at = text.find("type = \"rotary_finish\"").unwrap();
    let (head, tail) = text.split_at(at);
    let text = format!(
        "{head}{}",
        tail.replacen("x_range = [-9.0, 0.0]", "x_range = [-10.0, 0.0]", 1)
    );
    let (check, at, exact) = checked(&text, &dir, 1, -10.0);
    assert!(exact < 0.002, "the ball is {exact} mm in the part");
    assert!(check < 0.01, "the check reads {check} mm at {at:?}");
}

#[test]
fn op_impellers_finish_against_its_disc_is_not_in_the_part() {
    let text =
        std::fs::read_to_string(op_tests().join("../gouge_touch/impeller_shoulder.marcam.toml"))
            .unwrap();
    let (check, at, exact) = checked(&text, &op_tests(), 0, -10.0);
    assert!(exact < 0.002, "the ball is {exact} mm in the part");
    assert!(check < 0.01, "the check reads {check} mm at {at:?}");
}
