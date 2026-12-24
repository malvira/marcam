//! Flank cutting of ruled walls (survey item 26): on `tests/fixtures/ruled_blades` (a hub of
//! radius 10, four blades 3 thick out to radius 20, twisted 10 degrees over 40 mm, every face
//! straight from hub to tip at each X), rotary wall finishing as it was (waterlines 0.3 apart,
//! a 3.175 ball) against the same operation with `flank` (one pass a face with the side of a
//! 6 mm flat). Measured: the program's time and length, and what is left on the blade faces
//! (each point of the faces, how far it is from the nearest place the tool's surface reached).

use marcam::toolpath::Move;
use std::path::PathBuf;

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

#[test]
fn flank_cuts_the_ruled_faces_in_a_fraction_of_the_time() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ruled_blades");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("ruled_blades_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let dir = d.clone();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let mesh = marcam::Mesh::load(&d.join("blades.stl")).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    // the faces' points: the middle of each blade face's triangles, off the ends and the foot
    let face: Vec<[f64; 3]> = mesh
        .triangles
        .iter()
        .filter_map(|t| {
            let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
            let n = marcam::mesh::normal(t);
            let rho = c[1].hypot(c[2]);
            let radial = (n[1] * c[1] + n[2] * c[2]).abs() / rho;
            (radial < 0.3
                && n[0].abs() < 0.3
                && (11.0..19.0).contains(&rho)
                && (-37.0..-3.0).contains(&c[0]))
            .then_some(c)
        })
        .collect();
    assert!(face.len() > 500, "{} face points", face.len());
    let mut res = Vec::new();
    for (setup, r, ball) in [("before", 1.5875, true), ("after", 3.0, false)] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = marcam::plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
        let nc = marcam::post(&tp, &m.post);
        assert!(marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post)).is_empty());
        let secs = marcam::estimate::estimate_toolpath(&tp, &m)
            .estimate
            .total_s;
        let mut ps = poses(&tp.moves);
        ps.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let left: Vec<f64> = face
            .iter()
            .map(|&p| {
                let lo = ps.partition_point(|q| q.0[0] < p[0] - 4.0);
                let hi = ps.partition_point(|q| q.0[0] <= p[0] + 4.0);
                ps[lo..hi]
                    .iter()
                    .map(|q| outside(p, q, r, ball))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        let n = left.len() as f64;
        let most = left.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let mean = left.iter().sum::<f64>() / n;
        let over = left.iter().filter(|l| **l > 0.03).count() as f64 / n;
        let into = left.iter().cloned().fold(f64::INFINITY, f64::min);
        eprintln!(
            "{setup}: {} lines, {:.0} s; left on the faces: mean {mean:.4}, most {most:.4}, {:.1} % over 0.03, least {:.4}",
            nc.lines().count(),
            secs,
            100.0 * over,
            into
        );
        res.push((secs, most, mean, into));
    }
    let (b, a) = (res[0], res[1]);
    // far quicker, no point of the faces more than 0.03 left, none cut into
    assert!(a.0 < 0.1 * b.0, "time {} vs {}", a.0, b.0);
    assert!(a.1 < 0.03 && a.3 > -0.005, "after: {a:?}");
}

#[test]
fn no_rapid_through_the_stock() {
    // (the coordinator's review in the app: every pass came down G0 beside the blade, its side
    // 0.28 mm into the 0.3 left on it) the app's own simulation: no rapid through the stock
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ruled_blades");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("ruled_blades_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let dir = d.clone();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let mesh = marcam::Mesh::load(&d.join("blades.stl")).unwrap();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let sim =
            marcam::simulate_job(job, &tps, Some(&mesh), 0.1, 720, marcam::sim::DEVIATION_TOL)
                .unwrap();
        for (name, st, dev) in &sim.programs {
            eprintln!(
            "{name}: {} rapid(s) through the stock, {} grazing; radial map: left max {:.3} mean {:.3}, gouge {:.3}",
            st.rapid_hits.len(),
            st.rapid_grazes.len(),
            dev.max_left,
            dev.mean_left,
            dev.max_gouge
        );
            assert!(
                st.rapid_hits.is_empty(),
                "{name}: rapids through the stock {:?}",
                st.rapid_hits
            );
        }
    }
}
