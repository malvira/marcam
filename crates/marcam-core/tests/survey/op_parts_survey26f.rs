//! (survey item 26, part 3: flank cutting of ruled walls, `flank`) on the op test part
//! `op_impeller`: its wall finishing (op4, waterlines with the 2 mm ball) against the same
//! operation with `flank` and the 3.175 mm flat (tool 3), one pass a blade face with the tool's
//! side. The impeller's blades are ruled (straight from hub to tip at each X) but twist 45 degrees
//! over 8 mm, far more than the flat can follow: it is held clear and warns. Its passes stop short
//! of the back disc (the first build ran the flat's side 3.03 mm into it, and fed its descents at
//! the cutting feed: 8 NC checker issues). Both plan clean; the flank program is a small fraction
//! of the waterlines' and leaves far more on the faces.
//!
//! Measured 12-12: waterlines 18,699 lines, 756 s, left on the faces mean 0.0133 most 0.0909;
//! flank 500 lines, 157 s, mean 0.1420 most 0.4903 (8 walls cut short by up to 0.9 mm along X).

use crate::op_parts;

use marcam::toolpath::Move;
use serde_json::json;

/// The tool at a cutting position: its tip and axis (part frame).
type Pose = ([f64; 3], [f64; 3]);

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cutting positions of a toolpath, every move split to 0.1 mm or less.
fn poses(moves: &[Move]) -> Vec<Pose> {
    let mut out: Vec<Pose> = Vec::new();
    let mut at: Option<Pose> = None;
    for m in moves {
        let (p, cutting) = match *m {
            Move::Pose { tip, axis, feed } => ((tip, axis), feed.is_some()),
            Move::Cut { x, r, a, .. } => (
                (
                    marcam::kinematics::to_part([x, 0.0, r], a),
                    marcam::kinematics::to_part([0.0, 0.0, 1.0], a),
                ),
                true,
            ),
            Move::Rapid { .. } | Move::Plunge { .. } => {
                at = None;
                continue;
            }
            _ => continue,
        };
        if let (Some(q), true) = (at, cutting) {
            let d = sub(p.0, q.0);
            let n = (dot(d, d).sqrt() / 0.1).ceil().max(1.0) as usize;
            for k in 1..n {
                let u = k as f64 / n as f64;
                let mix = |a: [f64; 3], b: [f64; 3]| {
                    [
                        a[0] + u * (b[0] - a[0]),
                        a[1] + u * (b[1] - a[1]),
                        a[2] + u * (b[2] - a[2]),
                    ]
                };
                let ax = mix(q.1, p.1);
                let l = dot(ax, ax).sqrt();
                out.push((mix(q.0, p.0), [ax[0] / l, ax[1] / l, ax[2] / l]));
            }
        }
        if cutting {
            out.push(p);
        }
        at = Some(p);
    }
    out
}

/// How far `p` is outside the tool at `pose` (negative: inside): a ball of `r` on its tip, or a
/// flat end mill of `r` (its side and end).
fn outside(p: [f64; 3], pose: &Pose, r: f64, ball: bool) -> f64 {
    let (tip, ax) = *pose;
    if ball {
        let c = [tip[0] + r * ax[0], tip[1] + r * ax[1], tip[2] + r * ax[2]];
        let d = sub(p, c);
        let along = dot(d, ax);
        if along <= 0.0 {
            return dot(d, d).sqrt() - r;
        }
        let rad = (dot(d, d) - along * along).max(0.0).sqrt();
        return rad - r;
    }
    let d = sub(p, tip);
    let along = dot(d, ax);
    let rad = (dot(d, d) - along * along).max(0.0).sqrt();
    if along >= 0.0 {
        rad - r
    } else {
        (rad - r).max(0.0).hypot(-along)
    }
}

/// What is left on the blade faces (each point's distance outside the nearest tool position):
/// mean and most.
fn left(tps: &[marcam::Toolpath], face: &[[f64; 3]], r: f64, ball: bool) -> (f64, f64) {
    let mut ps: Vec<Pose> = tps.iter().flat_map(|t| poses(&t.moves)).collect();
    ps.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let l: Vec<f64> = face
        .iter()
        .map(|&p| {
            let lo = ps.partition_point(|q| q.0[0] < p[0] - 4.0);
            let hi = ps.partition_point(|q| q.0[0] <= p[0] + 4.0);
            ps[lo..hi]
                .iter()
                .map(|q| outside(p, q, r, ball))
                .fold(f64::INFINITY, f64::min)
                .min(1.0)
        })
        .collect();
    (
        l.iter().sum::<f64>() / l.len() as f64,
        l.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    )
}

#[test]
fn op_impeller_flank_cut_blades() {
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    // the blade faces' points: each triangle's middle, off the ends, the root and the tip
    let face: Vec<[f64; 3]> = mesh
        .triangles
        .iter()
        .filter_map(|t| {
            let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
            let n = marcam::mesh::normal(t);
            let rho = c[1].hypot(c[2]);
            let radial = (n[1] * c[1] + n[2] * c[2]).abs() / rho;
            (radial < 0.3
                && n[0].abs() < 0.5
                && (4.5..6.5).contains(&rho)
                && (-9.5..-2.5).contains(&c[0]))
            .then_some(c)
        })
        .collect();
    assert!(face.len() > 500, "{} face points", face.len());
    let p = op_parts::project("op_impeller");
    let wall = |flank: bool| {
        let mut w = op_parts::op(&p, "setup1", "op4");
        w["id"] = json!(format!("survey26f_{flank}"));
        if flank {
            w["flank"] = json!(true);
            w["tool"] = json!(3);
        }
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[w]));
        let (mean, most) = if flank {
            left(&r.tps, &face, 1.5875, false)
        } else {
            left(&r.tps, &face, 1.0, true)
        };
        let notes: Vec<&String> = r.tps.iter().flat_map(|t| &t.notes).collect();
        eprintln!(
            "flank {flank}: {} lines, {:.0} s, left on the faces mean {mean:.4} most {most:.4}, gouge {:.4}, notes {notes:?} issues {:?}",
            r.lines, r.secs, r.gouge, r.issues
        );
        (r, mean, most)
    };
    let (ways, wm, wx) = wall(false);
    let (flank, fm, fx) = wall(true);
    op_parts::assert_clean(&ways, "waterlines", 0.01);
    op_parts::assert_clean(&flank, "flank", 0.01);
    let notes: Vec<&String> = flank.tps.iter().flat_map(|t| &t.notes).collect();
    // the passes cut short at the back disc, and the twist they cannot follow, said
    assert!(
        notes.iter().any(|n| n.contains("cut short")),
        "no cut-short warning: {notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("twist")),
        "no twist warning: {notes:?}"
    );
    // a fraction of the time and the program, more left on the faces
    assert!(
        flank.secs < 0.3 * ways.secs,
        "time {} vs {}",
        flank.secs,
        ways.secs
    );
    assert!(
        flank.lines * 10 < ways.lines,
        "lines {} vs {}",
        flank.lines,
        ways.lines
    );
    assert!(wm < 0.02 && wx < 0.1, "waterlines left mean {wm} most {wx}");
    assert!(
        fm > wm && fm < 0.2 && fx < 0.6,
        "flank left mean {fm} most {fx}"
    );
}
