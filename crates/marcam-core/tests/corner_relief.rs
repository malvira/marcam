//! Corner reliefs (survey item 49, Kiri:Moto's dogbones and T-bones) on
//! `tests/fixtures/corners`: a square-cornered pocket and an outline with a square notch, a 6 mm
//! flat. Before, the tool centre stays 3 mm off every wall, so it never comes nearer the corners
//! than 3 √2 mm; with dogbones (or T-bones) it reaches each of the six corners (the tool's edge
//! within 0.1 mm of it), and the plan says no gouge for the reliefs it was asked for.

use marcam::mesh::Mesh;
use marcam::toolpath::Move;
use std::path::PathBuf;

const CORNERS: [[f64; 2]; 6] = [
    [25.0, 15.0],
    [55.0, 15.0],
    [55.0, 35.0],
    [25.0, 35.0],
    [62.0, 48.0],
    [78.0, 48.0],
];

#[test]
fn reliefs_reach_the_corners() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/corners");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("corner_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("cornerplate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for setup in ["before", "after", "tbone"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let nc = marcam::post(&tps[0], &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(&tps[0], &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let gouges: Vec<&String> = tps[0]
            .notes
            .iter()
            .filter(|w| w.contains("GOUGE"))
            .collect();
        assert!(gouges.is_empty(), "{setup}: {gouges:?}");
        // how near the tool's edge comes to each corner (cutting below the top)
        let near: Vec<f64> = CORNERS
            .iter()
            .map(|v| {
                tps[0]
                    .moves
                    .iter()
                    .filter_map(|mv| match mv {
                        Move::Line3 { x, y, z, .. } if *z < -1.0 => {
                            Some(((x - v[0]).powi(2) + (y - v[1]).powi(2)).sqrt() - 3.0)
                        }
                        _ => None,
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        eprintln!("{setup}: {near:.3?}");
        if setup == "before" {
            assert!(near.iter().all(|&n| n > 1.2), "{setup}: {near:?}");
        } else {
            assert!(near.iter().all(|&n| n < 0.1), "{setup}: {near:?}");
        }
    }
}

/// The block simulation counts what the reliefs cut below the part apart from gouges; a cut
/// past the walls anywhere else (the cut-out moved 1 mm into the part) is still a gouge.
#[test]
fn block_sim_reports_reliefs_apart() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/corners");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("corner_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("cornerplate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = jobs.iter().find(|(s, _)| s == "after").unwrap().1.clone();
    let sim = |job: &marcam::job::Job| {
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let b = marcam::simulate_block_job(job, &tps, Some(&mesh), 0.25, 0.02).unwrap();
        b.programs[0].deviation.clone()
    };
    let dv = sim(&job);
    eprintln!(
        "after: {} relief cells, max {:.2}; {} gouge cells",
        dv.relief_cells, dv.max_relief, dv.gouge_cells
    );
    assert!(dv.relief_cells > 50, "{dv:?}");
    assert_eq!(dv.gouge_cells, 0, "{dv:?}");
    // the cut-out 1 mm into the part, reliefs and all: gouges besides the reliefs
    let text2 = serde_json::to_string(&job).unwrap().replace(
        "\"side\":\"outside\"",
        "\"side\":\"outside\",\"boundary_offset\":-1.0",
    );
    let moved: marcam::job::Job = serde_json::from_str(&text2).unwrap();
    let dv = sim(&moved);
    eprintln!(
        "moved in: {} relief cells; {} gouge cells",
        dv.relief_cells, dv.gouge_cells
    );
    assert!(dv.gouge_cells > 100, "{dv:?}");
}
