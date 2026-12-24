//! (survey item 15: feed from engagement) on the op test part `op_block`: its 3D roughing of the
//! round pocket round the dome (3.175 flat, 1.6 mm levels, F300), after the facing, with
//! `mrr_cap` and without (the feed as given). Both plan clean; with the cap no sideways cut
//! removes much more than it (as given the slotting cuts remove about twice it), and the block
//! comes out the same.

use crate::op_parts;

use marcam::dropcutter::Cutter;
use marcam::job::StockBox;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{Move, Toolpath};
use serde_json::json;

const TOOL: Cutter = Cutter::Flat { radius: 1.5875 };
const CAP: f64 = 12.0;

fn stock() -> StockBox {
    StockBox {
        min: [0.0, 0.0, -15.5],
        max: [60.0, 48.0, 0.0],
    }
}

/// The highest removal rate of a sideways cut (mm3/s, cuts over 0.5 mm long), the programs cut
/// in turn on 0.1 mm cells.
fn peak_rate(tps: &[Toolpath]) -> f64 {
    let mut hm = Heightmap3::new(&stock(), 0.1);
    let mut top = 0.0f64;
    for tp in tps {
        let mut at: Option<[f64; 3]> = None;
        for m in &tp.moves {
            match *m {
                Move::Rapid3 { x, y, z } => {
                    let p = at.unwrap_or([0.0, 0.0, 0.0]);
                    at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
                }
                Move::Line3 { x, y, z, feed, .. } => {
                    let to = [x, y, z];
                    if let Some(from) = at {
                        let side = (to[0] - from[0]).hypot(to[1] - from[1]);
                        let len = side.hypot(to[2] - from[2]);
                        let k = ((len / 0.05).ceil() as usize).max(1);
                        let mut v = 0.0;
                        for s in 1..=k {
                            let t = s as f64 / k as f64;
                            v += hm.stamp_volume(
                                &TOOL,
                                from[0] + (to[0] - from[0]) * t,
                                from[1] + (to[1] - from[1]) * t,
                                from[2] + (to[2] - from[2]) * t,
                            );
                        }
                        if side > 0.5 && (to[2] - from[2]).abs() < side {
                            top = top.max(v / len * feed / 60.0);
                        }
                    }
                    at = Some(to);
                }
                _ => {}
            }
        }
    }
    top
}

/// The block as the programs leave it (0.25 mm cells).
fn left(tps: &[Toolpath]) -> Vec<f64> {
    let mut hm = Heightmap3::new(&stock(), 0.25);
    for tp in tps {
        let hits = simulate3(&mut hm, tp, &|_| Some(TOOL), 0.1).rapid_hits;
        assert!(hits.is_empty(), "{hits:?}");
    }
    hm.z
}

#[test]
fn op_block_roughing_fed_from_engagement() {
    let p = op_parts::project("op_block");
    let mut capped = op_parts::op(&p, "setup1", "op5");
    capped["id"] = json!("survey15");
    capped["mrr_cap"] = json!(CAP);
    let given = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op5"], &[]));
    let sched = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[capped]));
    let (r0, r1) = (peak_rate(&given.tps), peak_rate(&sched.tps));
    let note = sched
        .tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .find_map(|m| match m {
            Move::Comment { text } if text.starts_with("feed schedule:") => Some(text.clone()),
            _ => None,
        });
    eprintln!(
        "as given: peak {r0:.1} mm3/s, {} lines, {:.0} s; mrr_cap {CAP}: peak {r1:.1} mm3/s, {} lines, {:.0} s, deepest {:.4}; {note:?}",
        given.lines, given.secs, sched.lines, sched.secs, sched.gouge
    );
    op_parts::assert_clean(&given, "the feed as given", 0.01);
    op_parts::assert_clean(&sched, "mrr_cap", 0.01);
    assert!(note.is_some(), "no feed schedule note");
    // as given the slotting cuts remove well over the cap; scheduled no more than a little over
    // it (0.1 mm cells against the schedule's own)
    assert!(r0 > 1.5 * CAP, "as given {r0}");
    assert!(r1 < CAP * 1.15, "scheduled {r1}");
    // the time about the same: the slotting cuts slowed, the light ones and the air sped up (12-12
    // 674 against 667 s; 12-14, with main's roughing levels at each flat, more light passes:
    // 671 against 672 s)
    assert!(
        (sched.secs - given.secs).abs() < 0.03 * given.secs,
        "{} against {}",
        sched.secs,
        given.secs
    );
    // no long sideways cut fed under a third of the feed (the schedule's floor): 12-12 51 of them,
    // down to 2.6 mm/min (an F1 0.0006 mm move of the plan eased out over its neighbours)
    let mut at = [0.0f64; 3];
    let mut slow = Vec::new();
    for m in sched.tps.iter().flat_map(|t| t.moves.iter()) {
        match *m {
            Move::Rapid3 { x, y, z } => {
                at = [x.unwrap_or(at[0]), y.unwrap_or(at[1]), z.unwrap_or(at[2])]
            }
            Move::Line3 { x, y, z, feed, .. } => {
                let side = (x - at[0]).hypot(y - at[1]);
                if side > 0.5 && (z - at[2]).abs() < side && feed < 99.9 {
                    slow.push(feed);
                }
                at = [x, y, z];
            }
            _ => {}
        }
    }
    assert!(
        slow.is_empty(),
        "{} cuts fed under 100 mm/min: {slow:?}",
        slow.len()
    );
    // the same block left
    let (z0, z1) = (left(&given.tps), left(&sched.tps));
    assert!(z0.iter().zip(&z1).all(|(a, b)| (a - b).abs() < 1e-9));
}
