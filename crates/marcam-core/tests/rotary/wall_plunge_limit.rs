//! A rotary wall finishing alone in its program (op test parts, 2026-12-10): its moves are poses
//! (the tool's tip and axis), which carry no plunge feed, so the program was checked against
//! 60 mm/min and its own plunges at 200 were said to be too fast (5142 issues on op_impeller).
//! It is held to its own plunge feed.

use std::path::PathBuf;

#[test]
fn a_rotary_wall_alone_is_held_to_its_own_plunge_feed() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    // its wall finishing (op4) alone, turned to face the walls, plunging at 200 mm/min
    let at = text.find("type = \"rotary_wall\"").unwrap();
    let (head, tail) = text.split_at(at);
    let tail = tail
        .replacen(
            "plunge_feed = 60.0",
            "plunge_feed = 200.0\nfollow_walls = true",
            1,
        )
        .replacen("x_range = [-13.5, 0.0]", "x_range = [-6.0, -4.0]", 1);
    let text = format!("{head}{tail}");
    let out = text.find("[[setups.outputs]]").unwrap();
    let text = format!(
        "{}[[setups.outputs]]\nname = \"wall\"\ntitle = \"Wall\"\noperations = [\"op4\"]\n",
        &text[..out]
    );
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let machine = marcam::profiles::builtin_machine("makera-z1-4axis")
        .unwrap()
        .post;
    let tp = &tps[0];
    assert!(
        tp.moves
            .iter()
            .any(|m| matches!(m, marcam::Move::Pose { feed: Some(_), .. })),
        "the wall's moves are poses"
    );
    let limits = marcam::limits_for(tp, &machine);
    assert_eq!(limits.plunge_feed, 200.0);
    let issues = marcam::verify_gcode(&marcam::post(tp, &machine), &limits);
    assert!(
        issues.is_empty(),
        "{} issues, first {:?}",
        issues.len(),
        issues.first()
    );
}
