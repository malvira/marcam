//! Probing the work zero for a part's second side (survey item 44): on
//! `tests/fixtures/probe_zero` (a block with a pocket in each side, `twosided.scad`), op 2 turns
//! it over and cuts the underside in G55. Before, the program starts from wherever G55 was set
//! by hand. With `post.probe` it first stops for the probe, makes the jogged spot the corner +
//! 5 mm, touches the block's top and its low X and Y faces (`G38.3` down beside it, `G38.2` at
//! the face), sets G55 from them (`G10 L20 P2`: Z 0, X and Y the faces less the calibrated ball
//! radius) and stops for the probe to come out; the cutting after it is the same line for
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
    assert_eq!(count(b, "G38"), 0);
    // the top, then each side: down beside it stopping at a touch, then the face
    assert_eq!(count(a, "G38.2"), 3);
    assert_eq!(count(a, "G38.3"), 2);
    let at = |l: &str| {
        a.lines()
            .position(|x| x == l)
            .unwrap_or_else(|| panic!("{l}\n{a}"))
    };
    // the jogged spot made the corner + 5 mm before any move: nothing from the old G55
    let jog = at("G10 L20 P2 X0.000 Y0.000 Z5.000");
    let first_move = a.lines().position(|l| l.starts_with("G0 X")).unwrap();
    assert!(jog < first_move);
    // the faces set past the calibrated ball radius (0.985, not the nominal 1)
    for set in [
        "G10 L20 P2 Z0.000",
        "G10 L20 P2 X-0.985",
        "G10 L20 P2 Y-0.985",
    ] {
        at(set);
    }
    // the two stops, and one after each descent to check it went all the way down
    assert_eq!(count(a, "M0"), 4);
    assert_eq!(
        a.matches("went down to Z-3.000 without touching").count(),
        2
    );
    assert!(a.contains("MACHINE CHECK NEEDED"));
    assert!(a.contains("tool length offset must be the active one"));
    // the cutting the same, from the tool change on
    let from = |nc: &str| nc[nc.find("T1 M6").unwrap()..].to_string();
    assert_eq!(from(a), from(b));

    // the probe as its own tool, and jaws gripping up to 2.5 mm under the top: its length
    // measured at its own tool change; the Y faces (the jaws') left out, said so
    let mut job = jobs.iter().find(|(s, _)| s == "after").unwrap().1.clone();
    let sb = job.stock_box.unwrap();
    // (the descent to 3 mm under the top; the jaws 2.5 mm under: less than 1 mm clear)
    job.jaws = Some(sb.max[2] - sb.min[2] - 2.5);
    job.post.as_mut().unwrap().probe.as_mut().unwrap().tool = Some(9);
    let tp = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap().remove(0);
    let nc = marcam::post(&tp, &m.post);
    assert!(nc.lines().any(|l| l.starts_with("T9 M6")), "{nc}");
    assert_eq!(count(&nc, "G38.3"), 1);
    assert!(
        !nc.contains("fit the probe") && nc.contains("the next tool change puts the probe away")
    );
    assert!(nc.contains("the low Y face is not probed"), "{nc}");
    assert!(!nc.contains("G10 L20 P2 Y"));
    assert!(marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post)).is_empty());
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
