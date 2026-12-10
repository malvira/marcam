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

/// (survey item 36, Kiri:Moto's register) `register = "dowels"`: two holes through the block on
/// the flip axis beside the part, and the flipped setup checks them first, as its own program.
/// The fixture `flip_register_before_after.marcam` has both: "before" flipped by the vise stop
/// alone, "after" with the dowels.
#[test]
fn register_dowels_go_on_the_flip_axis_beside_the_part() {
    let mut p = before();
    let w = FlipWizard {
        setup: "vise".into(),
        register: "dowels".into(),
        ..Default::default()
    };
    assert!(
        w.run(&mut before(), [-8.0, 0.0]).is_err(),
        "needs the part's X"
    );
    let res = w.run_xy(&mut p, [-8.0, 0.0], Some([0.0, 40.0])).unwrap();
    eprintln!("{:#?}", res.notes);
    let v = serde_json::to_value(&p).unwrap();
    let ops = v["setups"][0]["operations"].as_array().unwrap();
    let d = ops.iter().find(|o| o["id"] == "vise_dowels").unwrap();
    // the block -5..45 x -5..35: its middle in Y (kept by the turn about X), the margins' middles
    assert_eq!(d["points"], serde_json::json!([[-2.5, 15.0], [42.5, 15.0]]));
    assert!(
        d["depth"].as_f64().unwrap() > 12.0,
        "through the block: {d}"
    );
    assert!(v["setups"][0]["outputs"][0]["operations"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("vise_dowels")));
    let s2 = &v["setups"][1];
    assert_eq!(s2["operations"][0]["id"], "vise_flip_register");
    assert_eq!(s2["operations"][0]["points"], d["points"]);
    assert_eq!(s2["outputs"].as_array().unwrap().len(), 2);
    let planned = plan_all(&p);
    assert!(planned.iter().all(|(_, n)| *n > 0), "{planned:?}");
    // too little block beside the part: refused
    assert!(w
        .run_xy(&mut before(), [-8.0, 0.0], Some([-4.0, 40.0]))
        .is_err());
    // the fixture plans clean, every program
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("flip_register_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let mesh = marcam::mesh::Mesh::load(&dir().join("flip.stl")).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    assert_eq!(jobs.len(), 4);
    for (id, job) in &jobs {
        for tp in marcam::plan_with_mesh(job, Some(&mesh)).unwrap() {
            let nc = marcam::post(&tp, &m.post);
            let issues = marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post));
            assert!(
                issues.is_empty(),
                "{id}: {:?}",
                &issues[..issues.len().min(3)]
            );
        }
    }
}
