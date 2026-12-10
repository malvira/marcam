//! The flip wizard (survey item 36) on the flip fixture: a plate cut from a block with a
//! through cut-out held by 4 tabs (before); after the wizard the cut-out stops at the part's
//! bottom with no tabs, and a setup after it faces the turned-over block down to the part's old
//! bottom. Both plan; the turned setup's facing frees the part.

use marcam::project::Project;
use marcam::wizards::FlipWizard;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/flip")
}

fn before() -> Project {
    let text = std::fs::read_to_string(dir().join("flip_before.marcam.toml")).unwrap();
    Project::from_json_any(&text).unwrap().0
}

fn plan_all(p: &Project) -> Vec<(String, usize)> {
    let mesh = marcam::mesh::Mesh::load(&dir().join("flip.stl")).unwrap();
    let text = serde_json::to_string(p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    jobs.iter()
        .map(|(id, job)| {
            let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
            (id.clone(), tps.iter().map(|t| t.moves.len()).sum())
        })
        .collect()
}

#[test]
fn the_flip_stops_the_cut_out_and_faces_the_turned_block() {
    let mut p = before();
    let w = FlipWizard {
        setup: "vise".into(),
        ..Default::default()
    };
    let res = w.run(&mut p, [-8.0, 0.0]).unwrap();
    eprintln!("{:#?}", res.notes);
    assert_eq!(p.setups.len(), 2);
    let v = serde_json::to_value(&p).unwrap();
    let cut = v["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "cutout")
        .unwrap()
        .clone();
    assert!((cut["depth"].as_f64().unwrap() - 8.0).abs() < 1e-9, "{cut}");
    assert_eq!(cut["tabs"].as_u64().unwrap_or(0), 0);
    let s2 = &v["setups"][1];
    assert_eq!(s2["id"], "vise_flip");
    assert_eq!(s2["stock"]["turn"], "x180");
    let face = &s2["operations"][0];
    assert_eq!(face["type"], "face");
    assert!(
        (face["depth"].as_f64().unwrap() - 4.0).abs() < 1e-9,
        "{face}"
    );
    // (the pocket untouched)
    assert_eq!(
        v["setups"][0]["operations"][0],
        serde_json::to_value(before()).unwrap()["setups"][0]["operations"][0]
    );
    let planned = plan_all(&p);
    eprintln!("{planned:?}");
    assert_eq!(planned.len(), 2);
    assert!(planned.iter().all(|(_, n)| *n > 0));
}

#[test]
fn a_second_run_or_an_unknown_setup_is_refused() {
    let mut p = before();
    let w = FlipWizard {
        setup: "vise".into(),
        ..Default::default()
    };
    w.run(&mut p, [-8.0, 0.0]).unwrap();
    assert!(w.run(&mut p, [-8.0, 0.0]).is_err());
    let mut q = before();
    assert!(FlipWizard {
        setup: "nope".into(),
        ..Default::default()
    }
    .run(&mut q, [-8.0, 0.0])
    .is_err());
    assert_eq!(q, before());
}
