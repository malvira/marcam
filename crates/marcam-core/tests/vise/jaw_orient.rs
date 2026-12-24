//! A vise's jaws stand beside the block's faces on the axis they clamp along: the Y faces for
//! every setup saved before orientations (nothing about them changes), the X faces for the
//! Z1's vise (jaws clamping left to right, the fixed one on the left: `x_left`).

use marcam::collision::{contact_jaws_at, jaw_span, ToolBody};
use marcam::job::{Fixture, JawOrient, StockBox};
use marcam::project::Project;
use marcam::{jaw_check, load_mesh, plan_with_mesh};
use serde_json::json;
use std::path::Path;

const PLATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/plate");

fn plate() -> Project {
    let text = std::fs::read_to_string(Path::new(PLATE).join("plate.marcam.toml")).unwrap();
    Project::from_json_any(&text).unwrap().0
}

fn fixture(o: JawOrient) -> Fixture {
    Fixture {
        jaw_orient: o,
        ..Fixture::default()
    }
}

const BLOCK: StockBox = StockBox {
    min: [0.0, 0.0, -10.0],
    max: [60.0, 40.0, 0.0],
};

#[test]
fn a_setup_without_an_orientation_has_its_jaws_at_the_y_faces() {
    let libs = marcam::profiles::builtin_libraries();
    let p = plate();
    assert_eq!(p.setups[0].holding.orientation, None);
    let job = p.setup_job(&p.setups[0], &libs).unwrap();
    assert_eq!(job.jaw_orient(), JawOrient::YFront);
    // (nothing written for it: the job is as it was)
    let v = serde_json::to_value(&job).unwrap();
    assert!(v.get("fixture").is_none(), "{v}");
    // and the Y faces' jaws are the plate's block as before
    assert_eq!(jaw_span(&BLOCK, None), ([-10.0, 70.0], [0.0, 40.0]));
}

#[test]
fn the_orientation_in_the_holding_reaches_the_job() {
    let libs = marcam::profiles::builtin_libraries();
    for (name, want) in [
        ("x_left", JawOrient::XLeft),
        ("x_right", JawOrient::XRight),
        ("y_front", JawOrient::YFront),
        ("y_back", JawOrient::YBack),
    ] {
        let mut v = serde_json::to_value(plate()).unwrap();
        v["setups"][0]["holding"]["orientation"] = json!(name);
        let p: Project = serde_json::from_value(v).unwrap();
        let job = p.setup_job(&p.setups[0], &libs).unwrap();
        assert_eq!(job.jaw_orient(), want, "{name}");
    }
    assert_eq!(JawOrient::XLeft.clamp_axis(), 0);
    assert_eq!(JawOrient::XLeft.along_axis(), 1);
    assert!(!JawOrient::XLeft.fixed_high() && JawOrient::XRight.fixed_high());
    assert_eq!(JawOrient::YBack.clamp_axis(), 1);
}

#[test]
fn the_jaws_stand_at_the_x_faces_for_the_z1_s_vise() {
    // across them the block's X faces, along them its Y ends and 10 mm past
    let x = fixture(JawOrient::XLeft);
    assert_eq!(jaw_span(&BLOCK, Some(&x)), ([0.0, 60.0], [-10.0, 50.0]));
    // the same for the fixed jaw on the right
    assert_eq!(
        jaw_span(&BLOCK, Some(&fixture(JawOrient::XRight))),
        ([0.0, 60.0], [-10.0, 50.0])
    );
    // typed sizes: their length along Y, the opening along X
    let sized = Fixture {
        jaw_width: Some(20.0),
        opening: Some(50.0),
        ..fixture(JawOrient::XLeft)
    };
    assert_eq!(jaw_span(&BLOCK, Some(&sized)), ([5.0, 55.0], [10.0, 30.0]));
    // the Y faces' jaws as they were: length along X, opening along Y
    let legacy = Fixture {
        jaw_width: Some(20.0),
        opening: Some(30.0),
        ..Fixture::default()
    };
    assert_eq!(jaw_span(&BLOCK, Some(&legacy)), ([20.0, 40.0], [5.0, 35.0]));
}

#[test]
fn a_shank_past_the_x_faces_hits_x_jaws_and_not_y_ones() {
    let libs = marcam::profiles::builtin_libraries();
    let p = plate();
    let job = p.setup_job(&p.setups[0], &libs).unwrap();
    let tool = job.tools.iter().find(|t| t.number == 1).unwrap();
    let body = ToolBody::of(tool);
    // low, on the left of the block's X face (X-1), midway along its Y: in the jaw there
    let tip = [-1.0, 20.0, -9.0];
    let top = 5.0;
    let hit =
        |o: JawOrient| contact_jaws_at(jaw_span(&BLOCK, Some(&fixture(o))), o, top, tip, &body);
    assert!(hit(JawOrient::XLeft).is_some());
    assert!(hit(JawOrient::XRight).is_some());
    assert!(hit(JawOrient::YFront).is_none());
    // the same low, in front of the Y face (Y-1), midway along X
    let tip = [30.0, -1.0, -9.0];
    let hit =
        |o: JawOrient| contact_jaws_at(jaw_span(&BLOCK, Some(&fixture(o))), o, top, tip, &body);
    assert!(hit(JawOrient::YFront).is_some());
    assert!(hit(JawOrient::YBack).is_some());
    assert!(hit(JawOrient::XLeft).is_none());
}

/// The plate with its contour running along the line `path` (a thin cut past one face) and its
/// jaws gripping 9 of 10: the warnings.
fn warnings_for(o: Option<&str>, path: [[f64; 2]; 3]) -> Vec<String> {
    let libs = marcam::profiles::builtin_libraries();
    let mut v = serde_json::to_value(plate()).unwrap();
    if let Some(o) = o {
        v["setups"][0]["holding"]["orientation"] = json!(o);
    }
    let mut p: Project = serde_json::from_value(v).unwrap();
    p.setups[0].holding.jaws = Some(9.0);
    p.setups[0]
        .operations
        .retain(|o| matches!(o.op, marcam::job::Operation::Contour(_)));
    for o in &mut p.setups[0].operations {
        if let marcam::job::Operation::Contour(c) = &mut o.op {
            c.path = path.to_vec();
            c.side = "on".into();
        }
    }
    let job = p.setup_job(&p.setups[0], &libs).unwrap();
    let mesh = load_mesh(&job, Path::new(PLATE)).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    jaw_check(&job, &tps).into_iter().map(|(_, w)| w).collect()
}

#[test]
fn the_jaw_warning_follows_the_orientation() {
    let past_y = [[10.0, -2.0], [50.0, -2.0], [30.0, -1.9]];
    let past_x = [[-2.0, 10.0], [-2.0, 30.0], [-1.9, 20.0]];
    let jaw = |w: &Vec<String>| w.iter().any(|x| x.contains("cuts into the vise jaws"));
    // saved before orientations, or y_front: the Y faces' jaws
    for o in [None, Some("y_front"), Some("y_back")] {
        assert!(jaw(&warnings_for(o, past_y)), "{o:?} past Y");
        assert!(!jaw(&warnings_for(o, past_x)), "{o:?} past X");
    }
    for o in ["x_left", "x_right"] {
        assert!(jaw(&warnings_for(Some(o), past_x)), "{o} past X");
        assert!(!jaw(&warnings_for(Some(o), past_y)), "{o} past Y");
    }
}
