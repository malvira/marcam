//! The gouge check of a rotary flowline's poses where the ball only touches a blade's end face
//! (op_impeller, both sides, the X range past the blades' ends): a pass's end comes round the
//! end's edge and runs on down the face, its ball exactly one radius off it. Dropped straight
//! down, a ball that touches a face square to it stands on the face's top, so the check read
//! 0.19 mm into the part by fraction and 0.25 on the surface (at X -1.00, A 42.5), where the
//! ball's exact distance to the part's triangles is its radius and the simulated stock shows
//! nothing. The check of the poses now also looks sideways, as the check of the cuts over the
//! axis does (`gouge_touch.rs`): a pose that clears the part a hair along the bar or across it is
//! that far in, no further. A pose moved into the face is still read as in it.

use marcam::{Mesh, Move};
use std::path::PathBuf;

/// op_impeller's flowline (op3) alone, both sides, with `pass_spacing`: the job and the part.
fn both_sides(spacing: &str) -> (marcam::Job, Mesh) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let at = text.find("type = \"rotary_flowline\"").unwrap();
    let (head, tail) = text.split_at(at);
    let tail = tail.replacen(
        "type = \"rotary_flowline\"",
        &format!("type = \"rotary_flowline\"\nsides = \"both\"\npass_spacing = \"{spacing}\""),
        1,
    );
    let text = format!("{head}{tail}");
    let out = text.find("[[setups.outputs]]").unwrap();
    let text = format!(
        "{}[[setups.outputs]]\nname = \"flowline\"\ntitle = \"Flowline\"\noperations = [\"op3\"]\n",
        &text[..out]
    );
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap().unwrap();
    (job, mesh)
}

/// How far a ball of radius `rb` round `c` is in the part's triangles: its radius less its
/// exact distance to the nearest.
fn ball_in(mesh: &Mesh, c: [f64; 3], rb: f64) -> f64 {
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let mut best = f64::INFINITY;
    for t in &mesh.triangles {
        let lo = t.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let hi = t.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        if lo > c[0] + rb || hi < c[0] - rb {
            continue;
        }
        // (the nearest point of the triangle: by its Voronoi regions)
        let (p0, p1, p2) = (t[0], t[1], t[2]);
        let (e1, e2) = (sub(p1, p0), sub(p2, p0));
        let (d1, d2) = (dot(e1, sub(c, p0)), dot(e2, sub(c, p0)));
        let (d3, d4) = (dot(e1, sub(c, p1)), dot(e2, sub(c, p1)));
        let (d5, d6) = (dot(e1, sub(c, p2)), dot(e2, sub(c, p2)));
        let (vc, vb, va) = (d1 * d4 - d3 * d2, d5 * d2 - d1 * d6, d3 * d6 - d5 * d4);
        let at = |s: f64, u: f64| [0, 1, 2].map(|i| p0[i] + e1[i] * s + e2[i] * u);
        let q = if d1 <= 0.0 && d2 <= 0.0 {
            p0
        } else if d3 >= 0.0 && d4 <= d3 {
            p1
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            at(d1 / (d1 - d3), 0.0)
        } else if d6 >= 0.0 && d5 <= d6 {
            p2
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            at(0.0, d2 / (d2 - d6))
        } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            [0, 1, 2].map(|i| p1[i] + (p2[i] - p1[i]) * w)
        } else {
            let den = 1.0 / (va + vb + vc);
            at(vb * den, vc * den)
        };
        let d = sub(c, q);
        best = best.min(dot(d, d).sqrt());
    }
    rb - best
}

#[test]
fn a_ball_touching_a_blades_end_face_is_not_in_it() {
    for spacing in ["by_fraction", "on_surface"] {
        let (job, mesh) = both_sides(spacing);
        let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
        // (the ball, radius 1: its centre in the part's frame, pose by pose)
        let centre = |tip: &[f64; 3], axis: &[f64; 3]| [0, 1, 2].map(|i| tip[i] + axis[i]);
        // the poses past the blades' ends (X -2), the ball round their end faces: exactly
        // touching, no more
        let mut near = 0;
        let mut deepest = (f64::NEG_INFINITY, 0);
        for (k, m) in tps[0].moves.iter().enumerate() {
            let Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } = m
            else {
                continue;
            };
            if tip[0] < -1.05 || tip[0] > -0.95 {
                continue;
            }
            near += 1;
            let d = ball_in(&mesh, centre(tip, axis), 1.0);
            if d > deepest.0 {
                deepest = (d, k);
            }
        }
        assert!(near > 100, "{spacing}: {near} poses by the end faces");
        assert!(
            deepest.0 < 0.001,
            "{spacing}: a ball {:.4} mm in the part at move {}",
            deepest.0,
            deepest.1
        );
        // and the check says so
        let g = marcam::gouge_check(&job, &tps, Some(&mesh)).unwrap();
        eprintln!(
            "{spacing}: {near} poses by the end faces, the deepest {:.5} mm in; the check {:.4} at {:?}",
            deepest.0, g[0].max_depth, g[0].at
        );
        assert!(g[0].moves_checked > 1000, "{:?}", g[0]);
        assert!(
            g[0].max_depth < 0.01 && g[0].ops.is_empty(),
            "{spacing}: {:?}",
            g[0]
        );
        // a pose moved 0.05 mm into an end face (along X, towards the blade) is in it by that
        let mut moved = tps.clone();
        let mut hit = None;
        for m in moved[0].moves.iter_mut() {
            if let Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } = m
            {
                // (a pose beside the face, below its top edge: exactly one radius past it)
                if tip[0] == -1.0 && ball_in(&mesh, centre(tip, axis), 1.0) > -1e-6 {
                    tip[0] -= 0.05;
                    hit = Some(ball_in(&mesh, centre(tip, axis), 1.0));
                    break;
                }
            }
        }
        let hit = hit.expect("a pose by an end face");
        let g = marcam::gouge_check(&job, &moved, Some(&mesh)).unwrap();
        eprintln!(
            "{spacing}: moved into the face {hit:.4} mm, the check {:.4}",
            g[0].max_depth
        );
        assert!(hit > 0.045, "{spacing}: {hit}");
        assert!(
            g[0].max_depth > 0.04 && g[0].max_depth < 0.2,
            "{spacing}: {:?}",
            g[0]
        );
    }
}

/// Poses that rub a wall by a few hundredths are checked about as fast as poses that do not:
/// once one pose is found that deep, a pose that clears no further sideways is not searched
/// step by step (every pose moved 0.08 mm into the blades walked the steps, 4 drops each:
/// 63 s, against 1.6 s for the same poses checked straight down only).
#[test]
fn poses_rubbing_the_blades_are_checked_about_as_fast() {
    let (job, mesh) = both_sides("by_fraction");
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let timed = |tps: &[marcam::Toolpath]| {
        let t0 = std::time::Instant::now();
        let g = marcam::gouge_check(&job, tps, Some(&mesh)).unwrap();
        (t0.elapsed().as_secs_f64(), g[0].max_depth)
    };
    // (once first: the part's index made)
    let _ = timed(&tps);
    let (plain, _) = timed(&tps);
    // every pose 0.08 mm along machine Y: into the blade on one side of each channel
    let mut moved = tps.clone();
    for m in moved[0].moves.iter_mut() {
        if let Move::Pose {
            tip,
            axis,
            feed: Some(_),
        } = m
        {
            let y = [0.0, axis[2], -axis[1]];
            for i in 0..3 {
                tip[i] += y[i] * 0.08;
            }
        }
    }
    let (rubbing, depth) = timed(&moved);
    eprintln!("checked {plain:.2} s; every pose 0.08 mm along Y {rubbing:.2} s, reads {depth:.4}");
    assert!(depth > 0.07 && depth < 0.1, "{depth}");
    assert!(
        rubbing < 4.0 * plain + 2.0,
        "{rubbing:.2} s against {plain:.2} s"
    );
}
