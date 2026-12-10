//! Blade symmetry (survey item 25): the finned hubs (4 and 10 fins twisting round X) are found
//! 4- and 10-fold; the knob (a round grip) is not bladed; one sector's moves replayed round
//! give every sector the same moves turned.

use marcam::mesh::Mesh;
use marcam::symmetry::{replay, symmetry_order};
use marcam::Move;
use std::path::PathBuf;

fn fixture(name: &str) -> Mesh {
    Mesh::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name),
    )
    .unwrap()
}

#[test]
fn finned_hubs_are_found_n_fold() {
    let t = std::time::Instant::now();
    assert_eq!(symmetry_order(&fixture("finned_hub.stl"), None, 0.02), 4);
    assert_eq!(symmetry_order(&fixture("finned_hub10.stl"), None, 0.02), 10);
    eprintln!("two hubs in {:.2} s", t.elapsed().as_secs_f64());
}

#[test]
fn a_sector_replays_round() {
    let sector = vec![
        Move::Rapid {
            x: Some(1.0),
            r: Some(20.0),
            a: Some(10.0),
        },
        Move::Plunge {
            r: 12.0,
            feed: 100.0,
        },
        Move::Cut {
            x: 5.0,
            r: 12.0,
            a: 40.0,
            feed: 500.0,
            plunge_cap: 100.0,
        },
    ];
    let all = replay(&sector, 4, 25.0);
    let cuts: Vec<f64> = all
        .iter()
        .filter_map(|m| match m {
            Move::Cut { a, .. } => Some(*a),
            _ => None,
        })
        .collect();
    assert_eq!(cuts, vec![40.0, 130.0, 220.0, 310.0]);
    assert_eq!(replay(&sector, 1, 25.0).len(), sector.len());
}

/// The before/after project (tests/fixtures/symmetry): the whole turn planned against one
/// sector replayed: the same passes turned, and the planning time.
#[test]
fn the_blades_project_plans_one_sector() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/symmetry");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("symmetry_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("blades6.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let t = std::time::Instant::now();
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let secs = t.elapsed().as_secs_f64();
        let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
        let issues = marcam::verify_gcode(
            &marcam::post(&tps[0], &m.post),
            &marcam::limits_for(&tps[0], &m.post),
        );
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let cuts: Vec<(f64, f64, f64)> = tps[0]
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Cut { x, r, a, .. } => Some((*x, *r, a.rem_euclid(360.0))),
                _ => None,
            })
            .collect();
        eprintln!("{setup}: planned in {secs:.2} s, {} cuts", cuts.len());
        out.push((secs, cuts));
    }
    // every cut of the after on a pass of the before's (the same angles: 360/N a whole number of
    // passes) at the same radius
    let (_, before) = &out[0];
    let (_, after) = &out[1];
    let key = |c: &(f64, f64, f64)| {
        (
            (c.0 * 100.0).round() as i64,
            (c.2 * 100.0).round() as i64 % 36000,
        )
    };
    let mut map = std::collections::HashMap::new();
    for c in before {
        map.insert(key(c), c.1);
    }
    let mut same = 0;
    let mut worst: f64 = 0.0;
    for c in after {
        if let Some(r) = map.get(&key(c)) {
            same += 1;
            worst = worst.max((r - c.1).abs());
        }
    }
    eprintln!(
        "{same} of {} after cuts at a before cut's place, radius within {worst:.4}",
        after.len()
    );
    assert!(same as f64 > 0.9 * after.len() as f64);
    assert!(worst < 0.01, "{worst}");
}
