//! (survey item 26: contour corners as arcs) on the op test part `op_block`: a contour round the
//! part's top above the shoulder (the outline less the open shoulder's corner, from the stock's
//! top down to the shoulder's floor, 7 mm), whose two corners where the shoulder meets the
//! outline, (37, 5) and (55, 22), the tool goes round. With sharp corners (as before) it runs
//! out where the offsets meet and turns sharply back; with `corners = "round"` it goes round
//! them on arcs: fewer sharp turns, a shorter path, G2/G3 in the program. Both plan clean. The
//! part's own cut-out (its corners rounded already) plans clean with round corners too, the
//! same length and no sharper.

use crate::op_parts;

use marcam::{Move, Toolpath};
use serde_json::{json, Value};

/// The feed moves in XY at a level: (length, turns sharper than 45 degrees).
fn contour_moves(tps: &[Toolpath]) -> (f64, usize) {
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match m {
            Move::Line3 { x, y, z, .. } => pts.push([*x, *y, *z]),
            Move::Rapid3 { .. } if !pts.is_empty() => runs.push(std::mem::take(&mut pts)),
            _ => {}
        }
    }
    runs.push(pts);
    let (mut len, mut sharp) = (0.0, 0);
    for r in runs.iter().filter(|r| r.len() > 1) {
        for w in r.windows(2) {
            if (w[0][2] - w[1][2]).abs() < 1e-9 {
                len += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            }
        }
        let dirs: Vec<[f64; 2]> = r
            .windows(2)
            .filter(|w| (w[0][2] - w[1][2]).abs() < 1e-9)
            .filter_map(|w| {
                let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dy);
                (l > 1e-6).then(|| [dx / l, dy / l])
            })
            .collect();
        for d in dirs.windows(2) {
            if d[0][0] * d[1][0] + d[0][1] * d[1][1] < 45f64.to_radians().cos() {
                sharp += 1;
            }
        }
    }
    (len, sharp)
}

fn arcs(nc: &[String]) -> usize {
    nc.iter()
        .flat_map(|g| g.lines())
        .filter(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
        .count()
}

/// The part's top above the shoulder (counter-clockwise): the outline, corners r 3, less the
/// corner x 37.., y ..22.
fn top_outline() -> Vec<[f64; 2]> {
    let arc = |c: [f64; 2], a0: f64, out: &mut Vec<[f64; 2]>| {
        for k in 0..=8 {
            let t = (a0 + 90.0 * k as f64 / 8.0).to_radians();
            out.push([c[0] + 3.0 * t.cos(), c[1] + 3.0 * t.sin()]);
        }
    };
    let mut p = vec![[37.0, 5.0], [37.0, 22.0], [55.0, 22.0]];
    arc([52.0, 40.0], 0.0, &mut p);
    arc([8.0, 40.0], 90.0, &mut p);
    arc([8.0, 8.0], 180.0, &mut p);
    p
}

fn contour(own: &Value, corners: &str) -> Value {
    let mut o = own.clone();
    o["id"] = json!(format!("survey26c_{corners}"));
    o.as_object_mut().unwrap().remove("picks");
    o["path"] = json!(top_outline());
    o["depth"] = json!(7.0);
    o["tabs"] = json!(0);
    o["corners"] = json!(corners);
    o
}

#[test]
fn op_block_contour_corners_as_arcs() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op17");
    let mut got = Vec::new();
    for corners in ["sharp", "round"] {
        let r = op_parts::run(&op_parts::only(
            &p,
            "setup1",
            &[],
            &[contour(&own, corners)],
        ));
        op_parts::assert_clean(&r, corners, 0.01);
        let (len, sharp) = contour_moves(&r.tps);
        let a = arcs(&r.nc);
        eprintln!(
            "{corners}: {} lines, {:.0} s, path {len:.0} mm, {sharp} sharp turns, {a} arcs",
            r.lines, r.secs
        );
        got.push((len, sharp, a, r.secs));
    }
    let mut cut_out = own.clone();
    cut_out["id"] = json!("survey26c_cut_out");
    cut_out["corners"] = json!("round");
    let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[cut_out]));
    let b = op_parts::run(&op_parts::only(&p, "setup1", &["op17"], &[]));
    eprintln!(
        "the cut-out: sharp {} lines {} arcs, round {} lines {} arcs",
        b.lines,
        arcs(&b.nc),
        r.lines,
        arcs(&r.nc)
    );
    op_parts::assert_clean(&r, "the cut-out, round corners", 0.01);
    // (its corners already round: the same cut, no turn sharper; it may start elsewhere)
    let (cb, cr) = (contour_moves(&b.tps), contour_moves(&r.tps));
    eprintln!("the cut-out: sharp {cb:?}, round {cr:?} (path mm, sharp turns)");
    assert!(
        cr.1 <= cb.1 && (cr.0 - cb.0).abs() < 0.01 * cb.0,
        "{cb:?} {cr:?}"
    );
    let (b, a) = (got[0], got[1]);
    // the two corners round on every one of the 18 levels
    assert!(a.1 + 36 <= b.1, "{got:?}");
    assert!(a.2 >= b.2 + 36, "{got:?}");
    assert!(a.0 < b.0 - 10.0, "{got:?}");
    assert!(a.3 <= b.3, "{got:?}");
    // (18 sharp turns and 108 arcs on 12-12: a change of more than a fifth is looked at)
    assert!(
        (14..=22).contains(&a.1) && (86..=130).contains(&a.2),
        "{got:?}"
    );
}
