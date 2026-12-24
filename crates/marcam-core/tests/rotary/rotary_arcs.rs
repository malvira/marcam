//! Arcs at one A (survey item 26): `tests/fixtures/rotary_arcs` (a turned bar with two beads and
//! a cove), a ball's rotary finish along X. With `arc_fit` the post writes the runs on a circle in
//! X-Z as G2/G3 in G18: a much shorter program, clean, and read back (as any controller reads it)
//! it is the same path: every point within the tolerance of the straight moves', the same length.

use marcam::gcode_in::{self, Frame};
use marcam::mesh::Mesh;
use std::path::PathBuf;

fn path(nc: &str) -> Vec<[f64; 3]> {
    let p = gcode_in::read(nc, Frame::Rotary);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    p.steps
        .iter()
        .filter(|s| !s.rapid)
        .filter_map(|s| Some([s.x?, s.z?, s.a?]))
        .collect()
}

#[test]
fn arcs_at_one_a_are_the_same_path_in_fewer_lines() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rotary_arcs");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("arcs_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("beads.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = &marcam::plan_with_mesh(job, Some(&mesh)).unwrap()[0];
        let nc = marcam::post(tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let lines = nc.lines().count();
        let arcs = nc
            .lines()
            .filter(|l| l.contains("G2 ") || l.contains("G3 "))
            .count();
        let pts = path(&nc);
        let len: f64 = pts
            .windows(2)
            .filter(|w| (w[0][2] - w[1][2]).abs() < 1e-9)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        eprintln!("{setup}: {lines} lines, {arcs} arcs, path {len:.1} mm");
        out.push((lines, arcs, pts, len));
    }
    assert_eq!(out[0].1, 0);
    assert!(out[1].1 > 100, "{}", out[1].1);
    assert!(out[1].0 * 2 < out[0].0, "{} {}", out[1].0, out[0].0);
    assert!(
        (out[1].3 - out[0].3).abs() < 0.002 * out[0].3,
        "{} {}",
        out[1].3,
        out[0].3
    );
    // every point read back off the arcs near the straight path at its A (within 0.01 mm)
    let before = &out[0].2;
    for p in out[1].2.iter().step_by(7) {
        let near = before
            .windows(2)
            .filter(|w| (w[0][2] - p[2]).abs() < 1e-6 && (w[1][2] - p[2]).abs() < 1e-6)
            .map(|w| {
                let (ax, az, bx, bz) = (w[0][0], w[0][1], w[1][0], w[1][1]);
                let (dx, dz) = (bx - ax, bz - az);
                let l2 = dx * dx + dz * dz;
                let t = if l2 > 0.0 {
                    (((p[0] - ax) * dx + (p[1] - az) * dz) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (p[0] - ax - t * dx).hypot(p[1] - az - t * dz)
            })
            .fold(f64::INFINITY, f64::min)
            .min(
                before
                    .iter()
                    .filter(|q| (q[2] - p[2]).abs() < 1e-6)
                    .map(|q| (p[0] - q[0]).hypot(p[1] - q[1]))
                    .fold(f64::INFINITY, f64::min),
            );
        assert!(near < 0.01, "{p:?} is {near} mm off the straight path");
    }
}
