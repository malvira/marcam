//! (survey item 16: short links in 3D roughing) on the op test part `op_block`: its 3D roughing
//! of the round pocket round the dome (3.175 flat, zigzag, 1.6 mm levels), after the facing, with
//! `short_links` and without. Every row is cut short at the dome: as before each link goes up to
//! the safe height; with short links the near ones stay low. Both plan clean, fewer rapids up
//! high, quicker, no rapid cuts anything, and the block comes out the same.

use crate::op_parts;

use marcam::dropcutter::Cutter;
use marcam::job::StockBox;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{Move, Toolpath};
use serde_json::json;

/// The rapids up to the safe height (the stock's top + the setup's clearance, 3 mm).
fn up_high(tps: &[Toolpath]) -> usize {
    tps.iter()
        .flat_map(|t| t.moves.iter())
        .filter(|m| matches!(m, Move::Rapid3 { z: Some(q), .. } if *q >= 3.0 - 1e-6))
        .count()
}

/// The block as the programs leave it (0.1 mm cells), no rapid cutting.
fn left(tps: &[Toolpath]) -> Vec<f64> {
    let stock = StockBox {
        min: [0.0, 0.0, -15.5],
        max: [60.0, 48.0, 0.0],
    };
    let mut hm = Heightmap3::new(&stock, 0.1);
    for tp in tps {
        let c = |_: u32| Some(Cutter::Flat { radius: 1.5875 });
        let hits = simulate3(&mut hm, tp, &c, 0.05).rapid_hits;
        assert!(hits.is_empty(), "{hits:?}");
    }
    hm.z
}

#[test]
fn op_block_roughing_short_links() {
    let p = op_parts::project("op_block");
    let mut short = op_parts::op(&p, "setup1", "op5");
    short["id"] = json!("survey16");
    short["short_links"] = json!(true);
    let before = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op5"], &[]));
    let after = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[short]));
    let (u0, u1) = (up_high(&before.tps), up_high(&after.tps));
    eprintln!(
        "to the safe height: {u0} rapids up high, {} lines, {:.0} s; short links: {u1}, {} lines, {:.0} s, deepest {:.4}",
        before.lines, before.secs, after.lines, after.secs, after.gouge
    );
    op_parts::assert_clean(&before, "links to the safe height", 0.01);
    op_parts::assert_clean(&after, "short links", 0.01);
    assert!(u1 < u0, "{u0} {u1}");
    // (184 and 90 on 12-12, the facing's own among them: a change of more than a fifth is looked at;
    // 12-14, main's roughing levels at each flat: 152 and 58, the same 94 links kept low)
    assert!((46..=70).contains(&u1), "{u1} rapids up high");
    assert!(after.secs < before.secs, "{} {}", before.secs, after.secs);
    let (z0, z1) = (left(&before.tps), left(&after.tps));
    assert!(z0.iter().zip(&z1).all(|(a, b)| (a - b).abs() < 1e-9));
}
