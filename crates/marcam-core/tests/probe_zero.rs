//! Probing the work zero for a part's second side (survey item 44): on
//! `tests/fixtures/probe_zero` (a block with a pocket in each side, `twosided.scad`), op 2 turns
//! it over and cuts the underside in G55. Before, the program starts from wherever G55 was set
//! by hand. With `post.probe` it first stops for the probe, touches the block's top and its low
//! X and Y faces (`G38.2`), sets G55 from them (`G10 L20 P2`: Z 0, X and Y the faces less the
//! ball's radius) and stops for the probe to come out; the cutting after it is the same line for
//! line, and the NC check reads it with no issue. The program says the probing needs checking
//! on the machine: it has not been run on one.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn op_2_probes_its_zero() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/probe_zero");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("probe_zero_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("twosided.stl")).unwrap();
    let mut jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    // (each op 2 from what op 1 left)
    marcam::carry::carry_stock(&mut jobs, &|_| Some(mesh.clone()), None).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = marcam::plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
        let nc = marcam::post(&tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        out.push(nc);
    }
    let (b, a) = (&out[0], &out[1]);
    let count = |nc: &str, p: &str| nc.lines().filter(|l| l.starts_with(p)).count();
    assert_eq!(count(b, "G38.2"), 0);
    assert_eq!(count(a, "G38.2"), 3);
    for set in [
        "G10 L20 P2 Z0.000",
        "G10 L20 P2 X-1.000",
        "G10 L20 P2 Y-1.000",
    ] {
        assert!(a.lines().any(|l| l == set), "{set}\n{a}");
    }
    assert_eq!(count(a, "M0"), 2);
    assert!(a.contains("MACHINE CHECK NEEDED"));
    // the cutting the same, from the tool change on
    let from = |nc: &str| nc[nc.find("T1 M6").unwrap()..].to_string();
    assert_eq!(from(a), from(b));
}

#[test]
fn the_check_reads_probing_and_offsets() {
    // (a G10 line is no move; a G38.2 is a feed move, not a rapid below the safe height)
    let nc =
        "G90\nG0 Z5\nG0 X-5 Y5\nG1 Z-3 F100\nG38.2 X3 F100\nG10 L20 P2 X-1\nG1 X-5 F100\nG0 Z5\n";
    let limits = marcam::verify::Limits {
        plunge_feed: 100.0,
        safe_r: 5.0,
        feed_mode: marcam::machine::FeedMode::DegreesAsLength,
        surface_radius_pad: 0.0,
        ramp_angle: 0.0,
    };
    assert!(marcam::verify_gcode(nc, &limits).is_empty());
}
