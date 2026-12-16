//! The corners a contour goes round written as arcs (survey item 26): on
//! `tests/fixtures/corner_arcs` (a five-pointed star with an L-shaped hole, `star.scad`), roughed
//! the same in both, then one contour round the star and inside the hole. With sharp corners
//! (as before) the tool runs out to where the offsets meet at each star point and the hole's
//! inside corner, turns sharply and comes back; with `corners = "round"` it goes round them on
//! an arc: 12 fewer sharp turns (over 45 degrees: 5 star points and the hole's inside corner, two
//! levels), a shorter path, G2/G3 in the program, the walls simulated the same, no gouge, no NC
//! check issue.

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

/// The contour's (operation `op`) feed moves in XY: (length, turns sharper than 45 degrees).
fn contour_moves(tp: &marcam::Toolpath, op: u32) -> (f64, usize) {
    let mut on = false;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    for m in &tp.moves {
        match m {
            Move::Operation { id, .. } => on = *id == op,
            Move::Line3 { x, y, z, .. } if on => pts.push([*x, *y, *z]),
            Move::Rapid3 { .. } if on && !pts.is_empty() => runs.push(std::mem::take(&mut pts)),
            _ => {}
        }
    }
    runs.push(pts);
    let (mut len, mut sharp) = (0.0, 0);
    for r in runs.iter().filter(|r| r.len() > 1) {
        for w in r.windows(2) {
            if (w[0][2] - w[1][2]).abs() < 1e-9 {
                len += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            }
        }
        let dirs: Vec<[f64; 2]> = r
            .windows(2)
            .filter(|w| (w[0][2] - w[1][2]).abs() < 1e-9)
            .filter_map(|w| {
                let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dy);
                (l > 1e-6).then(|| [dx / l, dy / l])
            })
            .collect();
        for d in dirs.windows(2) {
            if d[0][0] * d[1][0] + d[0][1] * d[1][1] < 45f64.to_radians().cos() {
                sharp += 1;
            }
        }
    }
    (len, sharp)
}

#[test]
fn corners_as_arcs() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/corner_arcs");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("corner_arcs_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("star.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let tp = &tps[0];
        let nc = marcam::post(tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let (len, sharp) = contour_moves(tp, 1);
        // (the contour's lines in the program: from its comment on)
        let from = nc.find("--- contour").unwrap();
        let arcs = nc[from..]
            .lines()
            .filter(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
            .count();
        let res = marcam::simulate_block_job(job, &tps, Some(&mesh), 0.1, 0.02).unwrap();
        let dev = res.programs.last().unwrap().deviation.clone();
        eprintln!(
            "{setup}: contour {len:.0} mm, {sharp} sharp turns, {arcs} arcs; left mean {:.4} max {:.3}, gouge {:.4}",
            dev.mean_left, dev.max_left, dev.max_gouge
        );
        assert!(dev.max_gouge < 0.02, "{setup}: gouge {}", dev.max_gouge);
        out.push((len, sharp, arcs, dev.mean_left));
    }
    let (b, a) = (out[0], out[1]);
    assert!(a.0 < b.0 - 10.0, "{out:?}");
    // (two levels, each round 5 star points and the hole's inside corner)
    assert!(a.1 + 12 <= b.1, "{out:?}");
    assert!(a.2 > b.2, "{out:?}");
    // (the walls the same; the sharp corners' runs out also skim the base's floor past the
    // star's points, 0.3 mm left there by the roughing: the mean left a few microns higher)
    assert!((a.3 - b.3).abs() < 0.005, "{out:?}");
}
