//! (survey item 47: coastline links) on the op test part `op_block`: its raster3d on its picked
//! faces (the dome, the round pocket's floor and wall), after the part's rough3d, with `links`
//! "lift" (the default) and "coast" (at depth along the faces where that is quicker). Both
//! clean; coasting has fewer rapids and takes less time.

use crate::op_parts;

use serde_json::json;

fn rapids(nc: &[String]) -> usize {
    nc.iter()
        .flat_map(|g| g.lines())
        .filter(|l| l.starts_with("G0"))
        .count()
}

#[test]
fn op_block_dome_finish_coasts() {
    let p = op_parts::project("op_block");
    let rough = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[]));
    let mut got = Vec::new();
    for links in ["lift", "coast"] {
        let mut f = op_parts::op(&p, "setup1", "op10");
        f["id"] = json!("survey47");
        f["links"] = json!(links);
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[f]));
        op_parts::assert_clean(&r, links, 0.01);
        let (secs, g0) = (r.secs - rough.secs, rapids(&r.nc) - rapids(&rough.nc));
        eprintln!(
            "{links}: finish {secs:.0} s, {} lines, {g0} rapids, deepest {:.4}",
            r.lines - rough.lines,
            r.gouge
        );
        got.push((secs, g0));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.1 < b.1 && a.0 < b.0, "{got:?}");
    // (12-12: lifting 505 s, 186 rapids; coasting 428 s, 5 rapids; a change of more than a
    // fifth is looked at)
    assert!((345.0..515.0).contains(&a.0), "{got:?}");
    assert!(a.1 <= 10, "{got:?}");
}
