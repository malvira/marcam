//! A rotary wall operation restricted to picked faces stays on them (2026-12-18). On the
//! op_impeller fixture, with the hub alone picked, the wall finish (at f8bb1fbb) cut the hub's
//! floor facing the walls with 56 poses touching the blades' end faces, off the axis with 2, and
//! upright over the axis cut only along the blades' end faces (1640 of its 9039 poses, all off
//! the picks); with a blade's side and the hub picked, 49, 2 and 1214 poses. Now the ball's side
//! stays clear of the unpicked part (`SideClear`, as the flowline's), at the tip each move goes
//! to, so no pose is off the picks, and the hub's floor is still cut where it can be.
//! (impeller-walls-pick-full.marcam, Mar's own part, had a pick whose wall pass ran 1.41 mm off
//! the picked wall at a blade's outer end, 5 poses; op_impeller's blades do not reproduce it.)
//!
//! Only what failed before is here, for the fast checks; the coverage floors on the picks, and
//! the offset paths with the hub, are `rotary_wall_coverage.rs`.
//!
//! The four paths: over the axis upright (`follow_walls` off, no offset), upright off the axis
//! (`y_offset`), and each facing the walls (`follow_walls`, the default).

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

/// Nothing off the picks, and at least `least` poses on the part.
fn stays_on(faces: &[&str], extra: &str, least: usize) {
    let f = checked(faces, extra);
    assert!(
        f.off == 0 && f.on_part >= least,
        "{extra:?}: the wall left its picks: {} off-pick poses, {} on-part (at least {least})",
        f.off,
        f.on_part
    );
}

/// The hub alone, over the axis upright: no wall to follow, nothing cut (the passes over the
/// hub run in the air), and the warning says so.
#[test]
fn a_hub_pick_cuts_nothing_over_the_axis_upright() {
    let f = checked(&[HUB], UPRIGHT);
    assert!(
        f.off == 0 && f.on_part == 0 && f.poses == 0 && f.no_wall_warning,
        "the wall cut with no picked wall: {} off-pick, {} on-part, {} poses, warned {}",
        f.off,
        f.on_part,
        f.poses,
        f.no_wall_warning
    );
}

/// The hub alone off the axis and facing the walls: its floor is cut, none of it off the picks.
#[test]
fn a_hub_pick_stays_on_the_hub_off_the_axis_and_facing_the_walls() {
    stays_on(&[HUB], OFFSET, 3700);
    stays_on(&[HUB], FACING, 4500);
    stays_on(&[HUB], OFFSET_FACING, 6700);
}

/// A wall and the hub beside it picked (a whole channel), over the axis upright and facing the
/// walls: the links between the passes ran along a blade's end face (1214 poses off the picks
/// upright, 49 facing).
#[test]
fn a_wall_with_the_hub_picked_stays_on_the_picks() {
    stays_on(&[SIDE, HUB], UPRIGHT, 430);
    stays_on(&[SIDE, HUB], FACING, 5100);
}
