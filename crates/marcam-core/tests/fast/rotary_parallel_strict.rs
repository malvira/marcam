//! A rotary parallel finishing restricted to picked faces stays on them (2026-12-18): on
//! op_sculpt's revolved band (setup2 op6, a spiral over X -19 to -10) 9 of 9033 poses touched
//! the shoulder beyond the band and no picked face, 2.65 mm onto it at X -9: a plunge at the
//! band's end with the ball's side against the shoulder. The pass now stays clear of it, and
//! the points that stood against a wall are held off it by a hair instead of dropped (the
//! rings at the X range's ends and at the foot of a wall inside it kept their cuts).

use std::path::PathBuf;

/// What the check and the toolpaths say of setup2's rotary finish and rotary parallel, with
/// op6's X range replaced by `range` (its text) when given.
struct Checked {
    finish: (usize, usize),
    parallel: (usize, usize),
    /// op6's cut moves within 0.05 mm of X -19 and of X -10
    ends: [usize; 2],
}

fn run(range: Option<&str>) -> Checked {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_sculpt.marcam")).unwrap();
    let (mut text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    if let Some(r) = range {
        let at = text.find("type = \"rotary_parallel\"").unwrap();
        let old = "x_range = [-19.0, -10.0]";
        let k = at + text[at..].find(old).unwrap();
        text.replace_range(k..k + old.len(), &format!("x_range = {r}"));
    }
    let libs = marcam::profiles::builtin_libraries();
    let jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    let job = &jobs
        .iter()
        .find(|(id, _)| id == "setup2")
        .expect("setup2")
        .1;
    let mesh = marcam::load_mesh(job, &dir)
        .unwrap()
        .expect("the sculpt's mesh");
    let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
    let rows = marcam::pick_check::pick_check(job, &tps, &mesh, 0.2);
    // (op5 was a Rotary finish "along" once: it is read as a rotary parallel now, the line
    // before op6's spiral: the first of the two rows is it, the last op6)
    let ids: Vec<u32> = rows
        .iter()
        .filter(|r| r.kind == "rotary_parallel")
        .map(|r| r.op)
        .collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    let op6 = ids[1];
    let row = |id: u32| {
        let r = rows
            .iter()
            .find(|r| r.op == id)
            .unwrap_or_else(|| panic!("op {id} is checked (it has picked faces)"));
        assert!(
            r.off == 0,
            "op {id} left its picks: {} off-pick poses of {} on-part (reach {:.2} mm)",
            r.off,
            r.on_part,
            r.reach
        );
        (r.off, r.on_part)
    };
    let (finish, parallel) = (row(ids[0]), row(op6));
    let mut ends = [0usize; 2];
    let mut op = String::new();
    let mut cur = u32::MAX;
    for m in tps.iter().flat_map(|t| &t.moves) {
        match m {
            marcam::Move::Operation { kind, id, .. } => {
                op = kind.clone();
                cur = *id;
            }
            marcam::Move::Cut { x, .. } if op == "rotary_parallel" && cur == op6 => {
                for (n, end) in ends.iter_mut().zip([-19.0, -10.0]) {
                    *n += ((x - end).abs() <= 0.05) as usize;
                }
            }
            _ => {}
        }
    }
    println!("range {range:?}: finish {finish:?}, parallel {parallel:?}, end cuts {ends:?}");
    Checked {
        finish,
        parallel,
        ends,
    }
}

// (the floors sit a few % under what the engine before the fix cut: 9033 poses on the band,
// 230 and 185 cuts at the ends; and well above what dropping the points at the walls gives)

#[test]
fn a_rotary_parallel_on_picked_faces_keeps_them() {
    let r = run(None);
    assert!(r.finish.1 > 5400, "the rotary finish lost its coverage");
    assert!(
        r.parallel.1 >= 8800,
        "the rotary parallel lost coverage: {} poses on the band",
        r.parallel.1
    );
    // no lost coverage: the rings at both ends of the X range (-19 and -10: one ball radius
    // from the walls beyond them) are still cut, held off the walls, not dropped
    assert!(
        r.ends[0] >= 210 && r.ends[1] >= 165,
        "the rotary parallel's end rings were dropped: cuts at X -19 and -10 {:?}",
        r.ends
    );
}

#[test]
fn a_rotary_parallel_with_the_walls_inside_its_range_keeps_their_feet() {
    // (X -19.6 to -9.4: the walls at -20 and -9 are inside the range's reach; the clean-walls
    // rings at the walls' feet are tangent to them. Before: 144 cuts at X -19, 39 at X -10;
    // with the rings dropped, 94 and 26)
    let r = run(Some("[-19.6, -9.4]"));
    assert!(r.parallel.1 >= 8400, "poses on the band: {}", r.parallel.1);
    assert!(
        r.ends[0] >= 130 && r.ends[1] >= 35,
        "the foot rings were dropped: cuts at X -19 and -10 {:?}",
        r.ends
    );
}
