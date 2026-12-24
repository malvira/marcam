//! (survey item 36: the flip wizard) on the op test part `op_block`, its vise setup and its
//! contour cut-out (op17). Not a toolpath setting: the wizard's answer for the part, and its
//! programs planned. As made, the cut-out goes 0.2 mm under the part (10.7 deep, 4 tabs), not
//! through the block: the wizard leaves it and adds the turned-over setup facing the block's
//! bottom 5 mm up to the part's. With the cut-out right through the block (15.7 deep, as the
//! wizard's own fixture has it) it also stops it at the part's bottom with no tabs. Every program
//! plans clean.

use crate::op_parts;

use marcam::project::Project;
use marcam::wizards::FlipWizard;
use serde_json::{json, Value};

/// The part's lowest and highest Z in the setup (its mesh as the project places it).
fn part_z(p: &Value) -> [f64; 2] {
    let mut q = op_parts::only(p, "setup1", &["op17"], &[]);
    q.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&q).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap().unwrap();
    let (lo, hi) = mesh.bounds().unwrap();
    [lo[2], hi[2]]
}

/// The wizard on `p`'s setup1: the project after it, the cut-out and the turned setup planned.
fn flip(p: &Value, z: [f64; 2]) -> (Value, op_parts::Run, op_parts::Run) {
    let mut proj = Project::from_json_any(&serde_json::to_string(p).unwrap())
        .unwrap()
        .0;
    let w = FlipWizard {
        setup: "setup1".into(),
        ..Default::default()
    };
    let res = w.run(&mut proj, z).unwrap();
    eprintln!("{:?}", res.notes);
    let v = serde_json::to_value(&proj).unwrap();
    assert_eq!(v["setups"].as_array().unwrap().len(), 2);
    let s2 = v["setups"][1].clone();
    let ids: Vec<&str> = s2["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    let cut = op_parts::run(&op_parts::only(&v, "setup1", &["op17"], &[]));
    let turned = op_parts::run(&op_parts::only(&v, s2["id"].as_str().unwrap(), &ids, &[]));
    op_parts::assert_clean(&cut, "the cut-out", 0.01);
    op_parts::assert_clean(&turned, "the turned setup", 0.01);
    eprintln!(
        "cut-out {} lines {:.0} s; turned {} lines {:.0} s",
        cut.lines, cut.secs, turned.lines, turned.secs
    );
    (v, cut, turned)
}

#[test]
fn op_block_flip_wizard() {
    let p = op_parts::project("op_block");
    let z = part_z(&p);
    assert!(
        (z[0] + 10.5).abs() < 1e-6 && (z[1] + 0.5).abs() < 1e-6,
        "{z:?}"
    );
    let before = op_parts::run(&op_parts::only(&p, "setup1", &["op17"], &[]));
    op_parts::assert_clean(&before, "the cut-out as made", 0.01);
    // as made: the cut-out is not through the block, left as it is
    let (v, cut, turned) = flip(&p, z);
    let c = op_parts::op(&v, "setup1", "op17");
    assert_eq!(c["depth"], json!(10.7));
    assert_eq!(c["tabs"], json!(4));
    assert_eq!(cut.nc, before.nc);
    let s2 = &v["setups"][1];
    assert_eq!(s2["stock"]["turn"], "x180");
    let face = &s2["operations"][0];
    assert_eq!(face["type"], "face");
    // (the block's bottom at -15.5 up to the part's at -10.5)
    assert!(
        (face["depth"].as_f64().unwrap() - 5.0).abs() < 1e-9,
        "{face}"
    );
    // right through the block: stopped at the part's bottom, no tabs
    let mut q = p.clone();
    for o in q["setups"][0]["operations"].as_array_mut().unwrap() {
        if o["id"] == "op17" {
            o["depth"] = json!(15.7);
        }
    }
    let through = op_parts::run(&op_parts::only(&q, "setup1", &["op17"], &[]));
    let (v2, cut2, turned2) = flip(&q, z);
    let c2 = op_parts::op(&v2, "setup1", "op17");
    assert!((c2["depth"].as_f64().unwrap() - 10.5).abs() < 1e-9, "{c2}");
    assert_eq!(c2["tabs"].as_u64().unwrap_or(0), 0);
    assert!(cut2.secs < through.secs, "{} {}", cut2.secs, through.secs);
    assert_eq!(turned2.nc, turned.nc);
    eprintln!(
        "through: {:.0} s; stopped {:.0} s + turned {:.0} s",
        through.secs, cut2.secs, turned2.secs
    );
    // (12-12: as made 1,144 s; through 1,645 s, stopped 1,097 s; the turned facing 695 s)
    assert!((556.0..834.0).contains(&turned.secs), "{}", turned.secs);
}
