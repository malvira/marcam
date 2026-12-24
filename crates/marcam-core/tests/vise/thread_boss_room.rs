//! Outside thread milling round a boss on a shoulder (op test parts, bug 1, 2026-12-10): on
//! op_block the side the tool came down and went in on was open on the part, but 10 mm out it
//! was in the block the outline's contour had not cut yet: the holder check flagged 3 moves,
//! 4 mm deep. The tool comes down where the block, as the operations before it left it, is open.

use std::path::PathBuf;

#[test]
fn round_a_boss_the_tool_comes_down_where_the_block_is_cut() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_block.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    // its facing, the shoulder's pocket and the boss's thread (op13) only
    let mut out = String::new();
    for (i, part) in text.split("[[setups.operations]]\n").enumerate() {
        if i > 0 {
            out.push_str("[[setups.operations]]\n");
            let keep = ["id = \"op1\"\n", "id = \"op2\"\n", "id = \"op13\"\n"]
                .iter()
                .any(|id| part.starts_with(id));
            if !keep {
                out.push_str(&part.replacen("enabled = true", "enabled = false", 1));
                continue;
            }
        }
        out.push_str(part);
    }
    assert!(out.contains("type = \"thread_mill\""));
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&out, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let machine = marcam::profiles::builtin_machine("makera-z1-4axis")
        .unwrap()
        .post;
    let reports = marcam::collision_check(&job, &tps, &machine).unwrap();
    let hit: usize = reports.iter().map(|r| r.count).sum();
    assert_eq!(hit, 0, "{reports:?}");
    // (it was said where no side is open at all: here there is room)
    assert!(
        tps.iter()
            .flat_map(|t| &t.notes)
            .all(|w| !w.contains("no side is open")),
        "{:?}",
        tps.iter().flat_map(|t| &t.notes).collect::<Vec<_>>()
    );
}
