//! (survey item 26 part a: arcs at one A) on the op test part `op_sculpt`: its ball finish run
//! along X (passes at one A each, 3 degrees apart) over the revolved surface, after the rotary
//! roughing, without and with `arc_fit`. Both clean; with it the curved stretches of each pass are written as G18 arcs:
//! a fifth fewer lines for the same path, the same time.

use crate::op_parts;

use serde_json::json;

fn arcs(nc: &[String]) -> usize {
    nc.iter()
        .flat_map(|p| p.lines())
        .filter(|l| {
            l.starts_with("G2 ")
                || l.starts_with("G3 ")
                || l.contains("G18 G2")
                || l.contains("G18 G3")
        })
        .count()
}

#[test]
fn op_sculpt_rotary_finish_arcs_at_one_a() {
    let p = op_parts::project("op_sculpt");
    let go = |fit: bool| {
        let mut o = op_parts::op(&p, "setup2", "op5");
        // (over the revolved surface, op6's range, shoulders to shoulders)
        o["x_range"] = op_parts::op(&p, "setup2", "op6")["x_range"].clone();
        o.as_object_mut().unwrap().remove("geometry");
        o["id"] = json!(if fit {
            "survey26_arcs"
        } else {
            "survey26_lines"
        });
        o["pattern"] = json!("along");
        o["arc_fit"] = json!(fit);
        let r = op_parts::run(&op_parts::only(&p, "setup2", &["op4"], &[o]));
        op_parts::assert_clean(&r, if fit { "arc fit" } else { "lines" }, 0.01);
        eprintln!(
            "arc_fit {fit}: {} lines, {} arcs, {:.0} s, deepest {:.4}",
            r.lines,
            arcs(&r.nc),
            r.secs,
            r.gouge
        );
        r
    };
    let a = go(false);
    let b = go(true);
    assert_eq!(arcs(&a.nc), 0);
    assert!(arcs(&b.nc) > 50, "{} arcs", arcs(&b.nc));
    // (13,788 lines to 11,152 on 12-12: the surface's curved stretches as 288 arcs)
    assert!(
        b.lines * 10 < a.lines * 9,
        "{} against {}",
        b.lines,
        a.lines
    );
    assert!(
        (b.secs - a.secs).abs() < 0.03 * a.secs,
        "{:.0} against {:.0} s",
        b.secs,
        a.secs
    );
}
