//! (survey item 44: more mesh features) on the op test part `op_block`: with `more`, every
//! pickable recognised before is still there and the corner shoulder is also a Step (open on
//! part of its edge); with the setup's `features = "more"` the operations plan the same G-code
//! (the shoulder's open pocket, the bores, the drilling) and clean.

use crate::op_parts;

use marcam::pickables::{pickables, Frame};
use serde_json::json;

#[test]
fn op_block_more_features() {
    let mut mesh = marcam::Mesh::load(&op_parts::dir().join("op_block.stl")).unwrap();
    // (as its project places it: 0.5 up)
    for t in mesh.triangles.iter_mut() {
        for v in t.iter_mut() {
            v[2] += 0.5;
        }
    }
    let frame = |more| Frame::Xyz {
        index_a: 0.0,
        sides: false,
        more,
    };
    let plain = pickables(&mesh, frame(false));
    let more = pickables(&mesh, frame(true));
    eprintln!("pickables: {} plain, {} more", plain.len(), more.len());
    for p in &plain {
        assert!(
            more.iter().any(|q| q.kind == p.kind && q.label == p.label),
            "{} no longer recognised",
            p.label
        );
    }
    let steps: Vec<_> = more.iter().filter(|q| q.kind == "step").collect();
    assert_eq!(
        steps.len(),
        1,
        "{:?}",
        steps.iter().map(|q| &q.label).collect::<Vec<_>>()
    );
    assert!(
        steps[0].label.starts_with("Step at Z-6.50, open"),
        "{}",
        steps[0].label
    );
    assert_eq!(more.len(), plain.len() + 1);
    // the setting is the setup's: the same programs
    let p = op_parts::project("op_block");
    let ids = ["op1", "op3", "op6", "op7", "op8"];
    let before = op_parts::run(&op_parts::only(&p, "setup1", &ids, &[]));
    let mut q = p.clone();
    q["setups"][0]["features"] = json!("more");
    let after = op_parts::run(&op_parts::only(&q, "setup1", &ids, &[]));
    op_parts::assert_clean(&after, "features = more", 0.01);
    let body = |nc: &[String]| {
        nc.iter()
            .map(|g| g.lines().skip(1).collect::<Vec<_>>().join("\n"))
            .collect::<Vec<_>>()
    };
    assert_eq!(body(&before.nc), body(&after.nc));
    eprintln!("{} lines, {:.0} s either way", after.lines, after.secs);
}
