//! (survey item 26: the tool-sequence wizard) on the op test part `op_block`: its 3D roughing
//! (op5, the round pocket round the dome, the 3.175 flat) alone in the setup, the wizard given a
//! 6 mm and a 4 mm flat beside it. Not a toolpath setting: the wizard's answer for the part, which
//! is to keep the 3.175 alone (the pocket is small: no sequence with a bigger tool is quicker),
//! the operation left as it was.

use crate::op_parts;

use serde_json::json;

#[test]
fn op_block_tool_sequence() {
    let mut p = op_parts::only(&op_parts::project("op_block"), "setup1", &["op5"], &[]);
    p.as_object_mut().unwrap().remove("test_setup");
    for (n, d) in [(9, 6.0), (10, 4.0)] {
        p["tools"].as_array_mut().unwrap().push(json!({"number": n,
            "description": format!("{d} mm flat end mill"), "kind": "flat", "diameter": d,
            "flute_length": 15.0}));
    }
    let (proj, _) =
        marcam::project::Project::from_json_any(&serde_json::to_string(&p).unwrap()).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    // (the part's model as the project loads it, as the CLI's wizard does)
    let mesh = proj
        .models
        .iter()
        .find_map(|m| match &m.kind {
            marcam::project::ModelKind::Mesh(src) => src.load(&op_parts::dir()).ok(),
            _ => None,
        })
        .unwrap();
    let w = marcam::wizards::ToolSequence {
        setup: "setup1".into(),
        op: "op5".into(),
        tools: vec![9, 10, 3],
    };
    let t = std::time::Instant::now();
    let (out, tried) = marcam::wizards::tool_sequence(&proj, &libs, &mesh, &w).unwrap();
    for t in &tried {
        eprintln!(
            "{:?} {:.0} s, {} cells over 0.5 mm",
            t.tools, t.seconds, t.over
        );
    }
    eprintln!("{:.1} s", t.elapsed().as_secs_f64());
    // (12-12: the 3.175 alone 289 s; the 6 mm first 456 s, the 4 mm first 671 s, both 848 s;
    // cells over 0.5 mm 54,753 to 53,904, the rest of the block left either way: the pocket round
    // the dome is small, a bigger tool's pass and its change cost more than they save)
    assert_eq!(tried.len(), 4);
    assert_eq!(tried[0].tools, vec![3]);
    assert!(tried[1..].iter().all(|t| t.seconds > tried[0].seconds));
    assert!(
        (231.0..347.0).contains(&tried[0].seconds),
        "{}",
        tried[0].seconds
    );
    // the operation as it was
    let s = out.setups.iter().find(|s| s.id == "setup1").unwrap();
    let ops: Vec<(String, u32, bool)> = s
        .operations
        .iter()
        .filter_map(|o| match &o.op {
            marcam::job::Operation::Rough3d(r) => Some((o.id.clone(), r.tool, r.rest)),
            _ => None,
        })
        .collect();
    assert_eq!(ops, vec![("op5".into(), 3, false)]);
    let before = proj.setups.iter().find(|s| s.id == "setup1").unwrap();
    assert_eq!(
        serde_json::to_value(&s.operations).unwrap(),
        serde_json::to_value(&before.operations).unwrap()
    );
    // its program plans clean
    let r = op_parts::run(&op_parts::only(
        &op_parts::project("op_block"),
        "setup1",
        &["op5"],
        &[],
    ));
    op_parts::assert_clean(&r, "the 3D roughing", 0.01);
}
