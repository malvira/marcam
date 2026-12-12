//! (survey item 2: picked faces by contact) on the op test part `op_sculpt`, its rotary setup:
//! the ball finish along the picked cylinder (Ø12, X-9..0) and the spiral on the picked revolved
//! surface, each by height (the default) and by contact. Both clean; by contact the along finish
//! stays on the cylinder and never cuts into the part, but every pass lifts at the cylinder's ends
//! (the ball touches the shoulder and the bar's end as high as the face there: not on it by
//! contact), so it takes about 3.5 times as long as by height, which zigzags round in one cut.
//! The spiral is the same either way.

mod op_parts;

use marcam::Move;
use serde_json::json;

fn rapids(tps: &[marcam::Toolpath]) -> usize {
    tps.iter()
        .flat_map(|t| t.moves.iter())
        .filter(|m| matches!(m, Move::Rapid { .. }))
        .count()
}

fn cut_x(tps: &[marcam::Toolpath]) -> (f64, f64) {
    let mut s = (f64::INFINITY, f64::NEG_INFINITY);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        if let Move::Cut { x, .. } = *m {
            s = (s.0.min(x), s.1.max(x));
        }
    }
    s
}

#[test]
fn op_sculpt_picked_faces_by_contact() {
    let p = op_parts::project("op_sculpt");
    let go = |id: &str, by: &str| {
        let mut o = op_parts::op(&p, "setup2", id);
        o["id"] = json!(format!("survey2_{id}_{by}"));
        o["on_faces_by"] = json!(by);
        let r = op_parts::run(&op_parts::only(&p, "setup2", &[], &[o]));
        op_parts::assert_clean(&r, &format!("{id} by {by}"), 0.01);
        let x = cut_x(&r.tps);
        eprintln!(
            "{id} by {by}: {} lines, {:.0} s, {} rapids, cut X {:.3}..{:.3}, deepest {:.4}",
            r.lines,
            r.secs,
            rapids(&r.tps),
            x.0,
            x.1,
            r.gouge
        );
        r
    };
    // the along finish on the cylinder
    let h = go("op5", "height");
    let c = go("op5", "contact");
    let x = cut_x(&c.tps);
    assert!(x.0 >= -9.0 - 1e-6 && x.1 <= 1e-6, "{x:?}");
    assert!(c.gouge <= h.gouge + 1e-6, "{} against {}", c.gouge, h.gouge);
    // (the cost: a lift at each pass's end; 885 s and 363 rapids on 12-12, by height 249 s)
    assert!((700.0..1060.0).contains(&c.secs), "{:.0} s", c.secs);
    assert!(rapids(&c.tps) > 100 && rapids(&h.tps) < 20);
    // the spiral on the revolved surface: the same program
    let hs = go("op6", "height");
    let cs = go("op6", "contact");
    assert_eq!(hs.nc.len(), cs.nc.len());
    for (a, b) in hs.nc.iter().zip(&cs.nc) {
        assert_eq!(
            a.lines().skip(1).collect::<Vec<_>>(),
            b.lines().skip(1).collect::<Vec<_>>()
        );
    }
}
