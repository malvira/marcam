//! Choosing the roughing tools (survey item 26): on `tests/fixtures/tool_sequence` (a tray,
//! `tray.scad`: a wide 10 mm deep pocket with 1.7 mm corners and a 3.6 mm slot), the before
//! setup roughs it all with the 3.175, the one tool that reaches everything. The tool-sequence
//! wizard, given a 6 mm (T1), a 4 mm (T2) and the 3.175 (T3), plans, times and simulates every
//! sequence ending with the 3.175 and picks the 6 mm then the 3.175 as rest roughing: faster
//! than the 3.175 alone, and no more left on the part. Taking the 4 mm between is slower: its
//! extra pass costs more than it saves the 3.175.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn the_wizard_picks_big_then_small() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/tool_sequence");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("tool_sequence_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("tray.stl")).unwrap();
    let w = marcam::wizards::ToolSequence {
        setup: "before".into(),
        op: "rough".into(),
        tools: vec![1, 2, 3],
    };
    let (out, tried) = marcam::wizards::tool_sequence(&p, &libs, &mesh, &w).unwrap();
    for t in &tried {
        eprintln!(
            "{:?} {:.0} s, {} cells over 0.5 mm",
            t.tools, t.seconds, t.over
        );
    }
    assert_eq!(tried.len(), 4);
    let chosen = &tried[0];
    assert_eq!(chosen.tools, vec![1, 3]);
    let alone = tried.iter().find(|t| t.tools == vec![3]).unwrap();
    assert!(
        chosen.seconds < alone.seconds * 0.9,
        "{chosen:?} vs {alone:?}"
    );
    assert!(chosen.over as f64 <= alone.over as f64 * 1.02 + 50.0);
    // the operation replaced by two: the 6 mm, then the 3.175 as rest roughing
    let s = out.setups.iter().find(|s| s.id == "before").unwrap();
    let ops: Vec<(String, u32, bool)> = s
        .operations
        .iter()
        .map(|o| match &o.op {
            marcam::job::Operation::Rough3d(r) => (o.id.clone(), r.tool, r.rest),
            _ => panic!("{}", o.id),
        })
        .collect();
    assert_eq!(
        ops,
        vec![("rough".into(), 1, false), ("rough_2".into(), 3, true)]
    );
    assert_eq!(s.outputs[0].operations, vec!["rough", "rough_2"]);
}
