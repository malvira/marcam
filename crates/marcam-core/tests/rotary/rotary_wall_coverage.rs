//! What a rotary wall operation on picked faces still cuts on them (2026-12-18): the poses on the
//! part, over the axis upright, off the axis (`y_offset`) and facing the walls (`follow_walls`),
//! must not fall below what f8bb1fbb's wall cut on the picks (the ball's side stays clear of the
//! unpicked part, `SideClear`, which also lets it touch a convex edge of the picks: a blade's
//! side up to where it meets the blade's top). The regression cases that failed before are
//! `rotary_wall_strict.rs`; these are the full suite's.

use std::path::PathBuf;

/// The op_impeller fixture as project text, with the directory the mesh source loads from.
fn bundle() -> (String, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    (text, dir)
}

/// The impeller's hub face (its face region's id, stable across re-meshes): picked, but not a
/// wall the wall operation can follow.
const HUB: &str = "f5e43e8a0";

/// One of the impeller's blade side faces.
const SIDE: &str = "fbc280361";

/// The impeller's blade walls (8 face regions; their ids are stable across re-meshes): the
/// full wall pick.
const WALLS: [&str; 8] = [
    "fbc280361",
    "fbc280361-2",
    "fbc280361-3",
    "fbc280361-4",
    "fbc280361-5",
    "fbc280361-6",
    "fbc280361-7",
    "fbc280361-8",
];

/// What the picked-faces check found of op4, and whether the plan warned that no wall is picked.
struct Found {
    off: usize,
    on_part: usize,
    poses: usize,
    no_wall_warning: bool,
}

/// Plan op4 (the rotary wall) alone with `faces` picked and its `extra` parameter lines (after
/// its type line), and run the picked-faces check on its program.
fn checked(faces: &[&str], extra: &str) -> Found {
    let (text, dir) = bundle();
    let ids = faces
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let at = text.find("type = \"rotary_wall\"").unwrap();
    let (head, tail) = text.split_at(at);
    let tail = tail.replacen(
        "type = \"rotary_wall\"",
        &format!("type = \"rotary_wall\"\nfaces = [{ids}]\n{extra}"),
        1,
    );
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
    let mesh = marcam::load_mesh(&job, &dir)
        .unwrap()
        .expect("the impeller's mesh");
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let no_wall_warning = tps
        .iter()
        .flat_map(|t| &t.notes)
        .any(|n| n.contains("no wall of the picked faces"));
    let rows = marcam::pick_check::pick_check(&job, &tps, &mesh, 0.2);
    // one row, for op4: only operations with picked faces get one, so its absence means the
    // pick never landed in the job
    let row = rows
        .iter()
        .find(|r| r.kind == "rotary_wall")
        .expect("the wall is checked (it has picked faces)");
    let f = Found {
        off: row.off,
        on_part: row.on_part,
        poses: row.poses,
        no_wall_warning,
    };
    eprintln!(
        "{faces:?} {}: off {} on_part {} poses {} warned {}",
        extra.replace('\n', " "),
        f.off,
        f.on_part,
        f.poses,
        f.no_wall_warning
    );
    f
}

/// The four ways the wall is planned.
const UPRIGHT: &str = "follow_walls = false\n";
const OFFSET: &str = "y_offset = 4.0\nfollow_walls = false\n";
const FACING: &str = "";
const OFFSET_FACING: &str = "y_offset = 4.0\n";

/// Picked walls: nothing off the picks, and a wall's worth cut on them.
fn keeps_walls(faces: &[&str], extra: &str, least: usize) {
    let f = checked(faces, extra);
    assert!(
        f.off == 0 && f.on_part >= least,
        "{extra:?}: the wall left its picks: {} off-pick poses, {} on-part (at least {least})",
        f.off,
        f.on_part
    );
}

// (the floors are f8bb1fbb's counts on the picks, less 3%)

#[test]
fn picked_blade_walls_keep_their_coverage_over_the_axis() {
    keeps_walls(&[SIDE], UPRIGHT, 330);
    keeps_walls(&WALLS, UPRIGHT, 2550);
}

#[test]
fn a_picked_blade_wall_keeps_its_coverage_off_the_axis() {
    keeps_walls(&[SIDE], OFFSET, 1600);
}

#[test]
fn picked_blade_walls_keep_their_coverage_facing_the_walls() {
    keeps_walls(&[SIDE], FACING, 520);
    keeps_walls(&WALLS, FACING, 4000);
}

/// The way impeller-walls-pick-full.marcam cuts (a picked blade side, the tool 4 mm off the
/// axis, facing the walls), on op_impeller's blade.
#[test]
fn a_picked_blade_wall_keeps_its_coverage_off_the_axis_facing_the_walls() {
    keeps_walls(&[SIDE], OFFSET_FACING, 950);
}

/// A wall and the hub beside it picked, off the axis: the hub's floor passes stay (the parent cut
/// 5527 poses on the part off the axis upright, 8125 with the offset facing the walls, their
/// off-pick poses included), kept to within 5%.
#[test]
fn a_wall_with_the_hub_keeps_the_hub_passes_off_the_axis() {
    keeps_walls(&[SIDE, HUB], OFFSET, 5250);
    keeps_walls(&[SIDE, HUB], OFFSET_FACING, 7700);
}
