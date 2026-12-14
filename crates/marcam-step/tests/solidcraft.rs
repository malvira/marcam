//! SolidCraft designs as parts (tests/fixtures/solidcraft, made with solidcraft-cli from the
//! .json scripts beside them): the parameter list, values changing the part, face names
//! following the design through a change, configurations, and typed errors that leave the part.

use marcam::geometry::face_regions;
use marcam::Mesh;
use marcam_step::solidcraft::{self, BuildOptions, Error, Part};
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/solidcraft")
        .join(name);
    std::fs::read(p).unwrap()
}

fn bracket() -> solidcraft::Design {
    solidcraft::open(&fixture("bracket.sc")).unwrap()
}

fn build(d: &solidcraft::Design, values: &[(&str, &str)]) -> Result<Part, Error> {
    let ov: Vec<(String, String)> = values
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    d.build(&ov, &BuildOptions::default())
}

fn volume(m: &Mesh) -> f64 {
    m.triangles
        .iter()
        .map(|[a, b, c]| {
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

/// Face `name`'s triangles' heights (the lowest and highest z of its corners).
fn z_range(p: &Part, name: &str) -> (f64, f64) {
    let n = p
        .face_names
        .iter()
        .position(|f| f == name)
        .unwrap_or_else(|| panic!("{name} in {:?}", p.face_names)) as u32
        + 1;
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (t, f) in p.mesh.triangles.iter().zip(&p.mesh.faces) {
        if *f == n {
            for v in t {
                lo = lo.min(v[2]);
                hi = hi.max(v[2]);
            }
        }
    }
    (lo, hi)
}

#[test]
fn the_parameters_come_in_design_order_with_units_comments_and_favourites() {
    let d = bracket();
    assert_eq!(d.name(), "bracket");
    let ps = d.params();
    let users: Vec<&str> = ps
        .iter()
        .filter(|p| p.source == "user")
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(
        users,
        [
            "width",
            "height",
            "depth",
            "thickness",
            "hole_d",
            "hole_count",
            "fillet_r",
            "pocket_depth",
            "label"
        ]
    );
    let w = ps.iter().find(|p| p.name == "width").unwrap();
    assert_eq!(
        (w.kind, w.value, w.display_unit.as_str(), w.favourite),
        ("length", Some(80.0), "mm", true)
    );
    assert_eq!(w.comment, "Plate length along X");
    assert!(ps.iter().find(|p| p.name == "height").unwrap().favourite);
    assert!(!ps.iter().find(|p| p.name == "depth").unwrap().favourite);
    let n = ps.iter().find(|p| p.name == "hole_count").unwrap();
    assert_eq!((n.kind, n.value), ("number", Some(3.0)));
    let l = ps.iter().find(|p| p.name == "label").unwrap();
    assert_eq!((l.kind, l.text.as_deref()), ("text", Some("BRKT-1")));
    // the features' own dimensions come after, as "feature" parameters
    assert!(ps
        .iter()
        .any(|p| p.source == "feature" && p.expression == "width / 3"));
    // configurations: the table's rows, the one saved active
    let rows: Vec<&str> = d.configurations().iter().map(|r| r.name.as_str()).collect();
    assert!(
        rows.contains(&"Standard") && rows.contains(&"Long arm"),
        "{rows:?}"
    );
    assert_eq!(d.active_configuration(), Some("Standard"));
    let long = d
        .configurations()
        .iter()
        .find(|r| r.name == "Long arm")
        .unwrap();
    assert_eq!(long.values.get("width").map(String::as_str), Some("100 mm"));
    assert_eq!(long.suppress.values().filter(|s| **s).count(), 1);
}

#[test]
fn the_part_is_built_at_the_values_given() {
    let d = bracket();
    let p = build(&d, &[]).unwrap();
    assert_eq!(p.bodies, 1);
    assert_eq!(p.mesh.bounds(), Some(([0.0, 0.0, 0.0], [80.0, 40.0, 38.0])));
    assert_eq!(p.faces, p.face_names.len());
    // each face's triangles carry its number, as a STEP import's: the engine's face regions
    let (regions, _) = face_regions(&p.mesh, 30.0);
    assert_eq!(regions.len(), p.faces);
    // plate + arm + fillet less the pocket and three 6 mm holes
    let v0 = volume(&p.mesh);
    assert!((v0 - 43_125.0).abs() < 60.0, "{v0}");
    // a plain number is in the parameter's unit; an expression is taken as SolidCraft takes it
    let wide = build(&d, &[("width", "100")]).unwrap();
    let (lo, hi) = wide.mesh.bounds().unwrap();
    assert!(
        close(lo, [0.0; 3]) && close(hi, [100.0, 40.0, 38.0]),
        "{lo:?} {hi:?}"
    );
    let expr = build(&d, &[("width", "depth * 2.5")]).unwrap();
    assert!(close(expr.mesh.bounds().unwrap().1, [100.0, 40.0, 38.0]));
    let inch = build(&d, &[("height", "1 in")]).unwrap();
    assert!(close(inch.mesh.bounds().unwrap().1, [80.0, 40.0, 33.4]));
    // one more hole: one more face
    let four = build(&d, &[("hole_count", "4")]).unwrap();
    assert_eq!(four.faces, p.faces + 1);
    assert!(volume(&four.mesh) < v0);
    // the parameters as built
    assert_eq!(
        wide.params
            .iter()
            .find(|q| q.name == "width")
            .unwrap()
            .value,
        Some(100.0)
    );
}

#[test]
fn face_names_follow_the_design_through_a_change() {
    let d = bracket();
    let a = build(&d, &[]).unwrap();
    let b = build(&d, &[("pocket_depth", "5 mm"), ("width", "90 mm")]).unwrap();
    assert_eq!(a.face_names, b.face_names);
    assert!(a.inferred.iter().all(|i| !i));
    // the pocket's floor (the Pocket box's bottom face) moves down with its depth
    let floor = "Bracket/F4:-z";
    let (lo, hi) = z_range(&a, floor);
    assert!(
        (lo - 5.0).abs() < 1e-6 && (hi - 5.0).abs() < 1e-6,
        "{lo} {hi}"
    );
    let (lo, hi) = z_range(&b, floor);
    assert!(
        (lo - 3.0).abs() < 1e-6 && (hi - 3.0).abs() < 1e-6,
        "{lo} {hi}"
    );
    // the faces keep their numbers when the topology does not change
    let n = |p: &Part| p.face_names.iter().position(|f| f == floor).unwrap();
    assert_eq!(n(&a), n(&b));
}

#[test]
fn a_configuration_row_sets_values_and_suppresses_features() {
    let d = bracket();
    let opts = BuildOptions {
        configuration: Some("Long arm".into()),
        ..Default::default()
    };
    let p = d.build(&[], &opts).unwrap();
    let (lo, hi) = p.mesh.bounds().unwrap();
    assert!(
        close(lo, [0.0; 3]) && close(hi, [100.0, 40.0, 53.0]),
        "{lo:?} {hi:?}"
    );
    // the pocket is suppressed: its faces are gone
    assert!(
        !p.face_names.iter().any(|f| f.contains("F4:")),
        "{:?}",
        p.face_names
    );
    // values typed over a row win
    let opts = BuildOptions {
        configuration: Some("Long arm".into()),
        ..Default::default()
    };
    let p = d
        .build(&[("width".into(), "120 mm".into())], &opts)
        .unwrap();
    assert!(close(p.mesh.bounds().unwrap().1, [120.0, 40.0, 53.0]));
    let bad = BuildOptions {
        configuration: Some("Nope".into()),
        ..Default::default()
    };
    assert!(matches!(
        d.build(&[], &bad),
        Err(Error::UnknownConfiguration { .. })
    ));
}

#[test]
fn a_bad_value_is_a_typed_error_and_leaves_the_design() {
    let d = bracket();
    let before = build(&d, &[]).unwrap();
    match build(&d, &[("nope", "3")]) {
        Err(Error::UnknownParameter { parameter, .. }) => assert_eq!(parameter, "nope"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        build(&d, &[("width", "abc")]),
        Err(Error::Overrides { .. })
    ));
    assert!(build(&d, &[("width", "")]).is_err());
    assert!(build(&d, &[("width", "30 deg")]).is_err());
    // a value that makes a feature fail
    let e = build(&d, &[("fillet_r", "50 mm")]).unwrap_err();
    assert!(
        matches!(e, Error::Evaluation { .. } | Error::Other { .. }),
        "{e:?}"
    );
    if let Error::Evaluation { failures, .. } = &e {
        assert!(!failures.is_empty());
    }
    // the errors serialise with their kind, for the web app's red line
    let j = serde_json::to_value(build(&d, &[("nope", "3")]).unwrap_err()).unwrap();
    assert_eq!(j["kind"], "unknown_parameter");
    assert_eq!(j["parameter"], "nope");
    // the design is as it was
    let after = build(&d, &[]).unwrap();
    assert_eq!(after.mesh.triangles, before.mesh.triangles);
}

#[test]
fn the_knob_turns_along_x() {
    let d = solidcraft::open(&fixture("knob.sc")).unwrap();
    let p = d.build(&[], &BuildOptions::default()).unwrap();
    let (lo, hi) = p.mesh.bounds().unwrap();
    assert!(
        (lo[0]).abs() < 1e-6 && (hi[0] - 43.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
    assert!(
        (hi[1] - 15.0).abs() < 0.02 && (hi[2] - 15.0).abs() < 0.02,
        "{hi:?}"
    );
    let q = d
        .build(&[("knob_d".into(), "40".into())], &BuildOptions::default())
        .unwrap();
    assert!((q.mesh.bounds().unwrap().1[1] - 20.0).abs() < 0.02);
    assert_eq!(p.face_names, q.face_names);
    // the chord: finer is more triangles
    let fine = d
        .build(
            &[],
            &BuildOptions {
                chord: 0.002,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(fine.mesh.triangles.len() > p.mesh.triangles.len());
}

#[test]
fn not_a_design() {
    assert!(matches!(
        solidcraft::open(b"solid x\nendsolid x\n"),
        Err(Error::Read { .. })
    ));
    assert!(solidcraft::is_design(b"PK\x03\x04", "part.sc"));
    assert!(!solidcraft::is_design(b"PK\x03\x04", "part.3mf"));
    assert!(solidcraft::is_design(
        br#"{"format": "solidcraft/3", "x": 1}"#,
        "part.json"
    ));
    assert!(!solidcraft::is_design(
        br#"{"operations": []}"#,
        "project.json"
    ));
    assert_eq!(
        solidcraft::parse_params(&["width=90 mm".into(), " n = 4 ".into()]).unwrap(),
        [
            ("width".to_string(), "90 mm".to_string()),
            ("n".to_string(), "4".to_string())
        ]
    );
    assert!(solidcraft::parse_params(&["width".into()]).is_err());
}

// ---------------------------------------------------------------- picks by their faces' names

fn bracket_project(
    design: &solidcraft::Design,
) -> (serde_json::Value, Vec<marcam::pickables::Pickable>, Part) {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/solidcraft/bracket.project.json"),
    )
    .unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let part = design.build(&[], &BuildOptions::default()).unwrap();
    let mesh = part.mesh.clone();
    let (_, placed, frame) = marcam::pickables::setup_part(&p, None, None, 0.0, &|src| {
        src.placed(mesh.clone()).map_err(|e| e.to_string())
    })
    .unwrap();
    let list = marcam::pickables::pickables(&placed, frame);
    (serde_json::to_value(&p).unwrap(), list, part)
}

fn names_of(part: &Part) -> marcam::replace::FaceNames {
    marcam::replace::FaceNames {
        names: part.face_names.clone(),
        inferred: part.inferred.clone(),
    }
}

/// The project with one operation of `kind` picking `pick` (its signature, with `names`).
fn with_op(project: &serde_json::Value, kind: &str, sig: serde_json::Value) -> serde_json::Value {
    let mut p = project.clone();
    p["setups"][0]["operations"] = serde_json::json!([{
        "id": "op1", "type": kind, "tool": 1, "depth": 3.0, "step_down": 1.0, "stepover": 1.0,
        "feed": 600.0, "plunge_feed": 150.0, "picks": [sig]
    }]);
    p
}

fn replace_at(
    project: &serde_json::Value,
    part: &Part,
) -> (serde_json::Value, Vec<marcam::replace::OpReport>) {
    let mesh = part.mesh.clone();
    marcam::replace::replace_model_named(
        project,
        "part",
        "bracket.sc",
        &|src| src.placed(mesh.clone()).map_err(|e| e.to_string()),
        &|_, _| Some(3.175),
        Some(&names_of(part)),
    )
    .unwrap()
}

#[test]
fn a_pocket_made_deeper_stays_picked_by_its_faces_names() {
    let d = bracket();
    let (project, list, part) = bracket_project(&d);
    let pocket = list.iter().find(|p| p.kind == "pocket").unwrap();
    let mut sig = pocket.signature.clone();
    sig["names"] = serde_json::json!(names_of(&part).names_of(pocket).unwrap());
    let p = with_op(&project, "pocket", sig);
    let deeper = build(&d, &[("pocket_depth", "5 mm")]).unwrap();
    let (out, report) = replace_at(&p, &deeper);
    assert!(report[0].ok && report[0].by_shape.is_empty(), "{report:?}");
    let got = &out["setups"][0]["operations"][0]["picks"][0];
    assert!(
        (got["data"]["depth"].as_f64().unwrap() - 5.0).abs() < 1e-6,
        "{got}"
    );
    assert!(got["names"]
        .as_array()
        .is_some_and(|a| a.iter().any(|n| n == "Bracket/F4:-z")));
    // the same without names: the shape alone is not there any more
    let mut bare = p.clone();
    bare["setups"][0]["operations"][0]["picks"][0]
        .as_object_mut()
        .unwrap()
        .remove("names");
    let (_, report) = replace_at(&bare, &deeper);
    assert!(!report[0].ok, "{report:?}");
}

#[test]
fn a_name_gone_falls_back_to_the_shape_and_says_so() {
    let d = bracket();
    let (project, list, part) = bracket_project(&d);
    let top = list
        .iter()
        .find(|p| {
            p.kind == "flat_face" && (p.data["z"].as_f64() == Some(38.0) || p.label.contains("Z38"))
        })
        .unwrap();
    let mut sig = top.signature.clone();
    // (a name the design no longer has: a feature suppressed, a face split)
    sig["names"] = serde_json::json!(["Bracket/F9:gone"]);
    let p = with_op(&project, "face", sig);
    let (out, report) = replace_at(&p, &part);
    assert!(report[0].ok, "{report:?}");
    assert_eq!(report[0].by_shape, std::slice::from_ref(&top.label));
    // found again, the pick keeps the names it has now
    let got = &out["setups"][0]["operations"][0]["picks"][0];
    assert_eq!(
        got["names"],
        serde_json::json!(names_of(&part).names_of(top).unwrap())
    );
    // the pocket suppressed (a configuration row): its names and its shape gone, in error
    let pocket = list.iter().find(|p| p.kind == "pocket").unwrap();
    let mut sig = pocket.signature.clone();
    sig["names"] = serde_json::json!(names_of(&part).names_of(pocket).unwrap());
    let p = with_op(&project, "pocket", sig);
    let long = d
        .build(
            &[],
            &BuildOptions {
                configuration: Some("Long arm".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let (_, report) = replace_at(&p, &long);
    assert!(!report[0].ok, "{report:?}");
    assert_eq!(report[0].by_shape, std::slice::from_ref(&pocket.label));
}

#[test]
fn an_inferred_name_must_agree_with_the_shape() {
    let d = bracket();
    let (_, list, part) = bracket_project(&d);
    // the three holes' walls look alike but stand apart: each found by its shape (its place)
    let holes: Vec<_> = list
        .iter()
        .filter(|p| p.kind == "surface" && p.label.contains("150.7"))
        .collect();
    assert_eq!(
        holes.len(),
        3,
        "{:?}",
        list.iter().map(|p| &p.label).collect::<Vec<_>>()
    );
    let names = names_of(&part);
    let (a, b) = (holes[0], holes[1]);
    assert_eq!(marcam::replace::find(&a.signature, &list).unwrap().id, a.id);
    // the first wall's signature with the second's names
    let mut sig = a.signature.clone();
    sig["names"] = serde_json::json!(names.names_of(b).unwrap());
    // names followed through the design's history win
    assert_eq!(
        marcam::replace::find_by_name(&sig, &list, &names)
            .unwrap()
            .id,
        b.id
    );
    // names worked out from the geometry (inferred) must agree with it: the shape wins
    let guessed = marcam::replace::FaceNames {
        inferred: vec![true; names.names.len()],
        ..names.clone()
    };
    assert_eq!(
        marcam::replace::find_by_name(&sig, &list, &guessed)
            .unwrap()
            .id,
        a.id
    );
}

/// The saved model (`sc_cache`, what the STEP module alone reads) is the part a build at the
/// saved values gives: the same triangles, faces and face names.
#[test]
fn the_saved_model_is_the_part_built_at_the_saved_values() {
    for name in ["bracket.sc", "knob.sc"] {
        let sc = fixture(name);
        let saved = marcam_step::sc_cache::read_design(&sc, marcam_step::DEFAULT_CHORD).unwrap();
        let built = build(&solidcraft::open(&sc).unwrap(), &[]).unwrap();
        assert_eq!(saved.face_names, built.face_names, "{name}");
        assert_eq!(saved.mesh.faces, built.mesh.faces, "{name}");
        assert_eq!(
            saved.mesh.triangles.len(),
            built.mesh.triangles.len(),
            "{name}"
        );
        for (a, b) in saved.mesh.triangles.iter().zip(&built.mesh.triangles) {
            assert!(
                a.iter().zip(b).all(|(p, q)| close(*p, *q)),
                "{name}: {a:?} vs {b:?}"
            );
        }
    }
}

/// A design changed since it was saved has a saved model of another document: refused.
#[test]
fn a_saved_model_of_another_document_is_refused() {
    let sc = fixture("bracket.sc");
    let list = marcam::archive::entries(&sc).unwrap();
    let mut doc = marcam::archive::read(&sc, "document.json", &list).unwrap();
    doc.push(b' ');
    // the same entries with document.json one byte longer
    let mut files: Vec<(String, Vec<u8>)> = list
        .iter()
        .map(|(n, _)| (n.clone(), marcam::archive::read(&sc, n, &list).unwrap()))
        .collect();
    files
        .iter_mut()
        .find(|(n, _)| n == "document.json")
        .unwrap()
        .1 = doc;
    let zip = marcam::project_file::write_bundle("", &files);
    let e = marcam_step::sc_cache::read_design(&zip, 0.01).unwrap_err();
    assert!(e.contains("not of this document"), "{e}");
    assert!(marcam_step::sc_cache::read_design(b"{}", 0.01).is_err());
}
