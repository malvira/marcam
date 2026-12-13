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
