//! 3D chamfer on a vise (survey item 42) on the deburr3d fixture (a block whose top slopes 6 mm
//! along X): a 0.5 mm chamfer with a 90 degree V-bit on the outline at one height (as before)
//! and on the part's own edges (`edges = "part"`). How deep the tip runs under the long top edge
//! along it: the same everywhere in 3D; at one height, from 0.5 mm deep at the high end to 5 mm
//! in the air at the low end.

use marcam::toolpath::Move;
use marcam::{limits_for, load_mesh, plan_with_mesh, post, verify_gcode};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/deburr3d")
}

/// (x, the edge's height less the tip's) under the Y 0 top edge, for the chamfer (op #2).
fn depths(setup: &str) -> Vec<(f64, f64)> {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("deburr3d_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join("deburr3d.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
    let mesh = load_mesh(job, &dir()).unwrap().or(Some(mesh));
    let tps = plan_with_mesh(job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    // (each cutting line of the chamfer sampled every 0.25 mm)
    let mut op = 0;
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for mv in &tps[0].moves {
        match mv {
            Move::Operation { id, .. } => op = *id,
            Move::Line3 { x, y, z, .. } => {
                let to = [*x, *y, *z];
                if let (1, Some(from)) = (op, at) {
                    let l = (to[0] - from[0]).hypot(to[1] - from[1]);
                    let n = (l / 0.25).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let f = k as f64 / n as f64;
                        let p = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * f);
                        if p[1].abs() < 0.5 && p[0] > 1.0 && p[0] < 39.0 {
                            out.push((p[0], -6.0 * p[0] / 40.0 - p[2]));
                        }
                    }
                }
                at = Some(to);
            }
            Move::Rapid3 { x, y, z } => {
                at = Some([
                    x.unwrap_or(at.map_or(0.0, |a| a[0])),
                    y.unwrap_or(at.map_or(0.0, |a| a[1])),
                    z.unwrap_or(at.map_or(0.0, |a| a[2])),
                ]);
            }
            _ => {}
        }
    }
    out
}

#[test]
fn the_part_edges_are_chamfered_at_their_own_height() {
    let before = depths("before");
    let after = depths("after");
    let range = |v: &[(f64, f64)]| {
        let lo = v.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let hi = v.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    let (b0, b1) = range(&before);
    let (a0, a1) = range(&after);
    eprintln!(
        "tip under the sloped edge: at one height {b0:.3}..{b1:.3} mm; in 3D {a0:.3}..{a1:.3} mm"
    );
    assert!(!after.is_empty() && !before.is_empty());
    assert!(
        (a0 - 0.5).abs() < 0.01 && (a1 - 0.5).abs() < 0.01,
        "{a0} {a1}"
    );
    assert!(b0 < 0.0 && b1 > 0.5, "{b0} {b1}");
}
