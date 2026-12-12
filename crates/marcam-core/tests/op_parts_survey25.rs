//! (survey item 25: blade symmetry, `symmetry`, opt-in) on the op test part `op_impeller`: its
//! four blades found 4-fold; a rotary finish along X (ball, lines 3 degrees apart, op_sculpt's
//! op5 without its pick) over the whole part, X -13.5..0, planned over the whole turn (the default) and over one sector replayed
//! round. Both plan clean; the replay's cuts lie on the whole turn's passes at the same radius.
//! (No gain expected: the item is opt-in, rotary finish lines plan in well under a second.)
//! (Not X -10..-2, the blades alone: there the whole turn, main's code, cuts 0.50 mm into the
//! part at X -10.0, A 198, the range's end on the blades' back end; reported.)

mod op_parts;

use marcam::Move;
use serde_json::json;

fn cuts(r: &op_parts::Run) -> Vec<(f64, f64, f64)> {
    r.tps
        .iter()
        .flat_map(|t| &t.moves)
        .filter_map(|m| match m {
            Move::Cut { x, r, a, .. } => Some((*x, *r, a.rem_euclid(360.0))),
            _ => None,
        })
        .collect()
}

#[test]
fn op_impeller_blade_symmetry() {
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    assert_eq!(marcam::symmetry::symmetry_order(&mesh, None, 0.02), 4);
    let p = op_parts::project("op_impeller");
    let finish = |sym: bool| {
        let mut f = op_parts::op(&op_parts::project("op_sculpt"), "setup2", "op5");
        f["id"] = json!(format!("survey25_{sym}"));
        f["x_range"] = json!([-13.5, 0.0]);
        f.as_object_mut().unwrap().remove("geometry");
        f.as_object_mut().unwrap().remove("picks");
        f["symmetry"] = json!(sym);
        let t = std::time::Instant::now();
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[f]));
        let c = cuts(&r);
        eprintln!(
            "symmetry {sym}: {} lines, {:.0} s, {} cuts, planned and checked in {:.2} s, gouge {:.4}",
            r.lines,
            r.secs,
            c.len(),
            t.elapsed().as_secs_f64(),
            r.gouge
        );
        (r, c)
    };
    let (whole, wc) = finish(false);
    let (sector, sc) = finish(true);
    op_parts::assert_clean(&whole, "the whole turn", 0.01);
    op_parts::assert_clean(&sector, "one sector replayed", 0.01);
    let key = |c: &(f64, f64, f64)| {
        (
            (c.0 * 10000.0).round() as i64,
            (c.2 * 100.0).round() as i64 % 36000,
        )
    };
    // (a step's wall: several cuts at one X and A, its radii each)
    let mut map: std::collections::HashMap<_, Vec<f64>> = Default::default();
    for c in &wc {
        map.entry(key(c)).or_default().push(c.1);
    }
    let (mut same, mut worst, mut off) = (0, 0.0f64, Vec::new());
    for c in &sc {
        if let Some(rs) = map.get(&key(c)) {
            // (down a step's wall the radius is anywhere between its top and foot)
            let lo = rs.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = rs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let d = (lo - c.1).max(c.1 - hi).max(0.0);
            same += 1;
            worst = worst.max(d);
            if d > 0.01 {
                off.push((c.0, c.2, d, lo, hi));
            }
        }
    }
    eprintln!(
        "{} replayed cuts off the whole turn's radius by over 0.01 mm: {:?}",
        off.len(),
        &off[..off.len().min(4)]
    );
    eprintln!(
        "{same} of {} replayed cuts at a whole-turn cut's place, radius within {worst:.4}",
        sc.len()
    );
    // (12-12: 6,963 cuts over the whole turn, 7,000 replayed, 6,860 at a whole-turn cut's place;
    // 32 of those off its radius, all on the steps at X -10 and -1 (the blades' back end, the
    // hub's front) where the passes go down a wall: the same part either way, both clean)
    assert!(same * 100 > 95 * sc.len(), "{same} of {}", sc.len());
    assert!(off.len() * 100 < sc.len(), "{} off", off.len());
    assert!(
        (sc.len() as f64 - wc.len() as f64).abs() < 0.02 * wc.len() as f64,
        "{} cuts against {}",
        sc.len(),
        wc.len()
    );
    assert!((5600..8400).contains(&sc.len()), "{} cuts", sc.len());
}
