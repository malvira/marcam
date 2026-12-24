//! Finishing round the bar with the body picked and a fin's tip not (Mar's impeller, 2026-12-11:
//! its body picked, the finishing too fine to plan at every place on the slider since the picks
//! are kept to, 5f5ed4b). Each level along a fin's side broke where the ball rolls over the
//! tip's edge, into pieces of two points each led in and out. See picked_strip/mod.rs.

use crate::picked_strip;

use picked_strip::*;
use serde_json::json;

#[test]
fn rotary_adaptive_finish_on_a_picked_body_keeps_its_levels_whole() {
    let (mesh, tip_of) = finned();
    let (regions, of) = marcam::geometry::face_regions(&mesh, 30.0);
    // (every face but the first fin's tip)
    let mut ids: Vec<String> = Vec::new();
    for (k, &r) in of.iter().enumerate() {
        if !tip_of[k] && !ids.contains(&regions[r].id) {
            ids.push(regions[r].id.clone());
        }
    }
    let picked: Vec<bool> = of.iter().map(|&r| ids.contains(&regions[r].id)).collect();
    let j = job(
        json!({"type": "rotary_adaptive_finish", "tool": 3, "x_range": [-30.0, -4.0],
        "finish": 0.0, "faces": ids, "feed": 600.0, "plunge_feed": 100.0}),
    );
    let (tps, moves) = plan(&j, &mesh);
    let w = way(&moves, 0.05);
    let t = touch(&mesh, &picked, &w.cuts);
    eprintln!(
        "{t:?} moves {} rapids {} ({:.0} mm) feed {:.0} mm",
        moves.len(),
        w.rapids,
        w.rapid_length,
        w.feed_length
    );
    // on the picks only, the fin's tip not cut
    assert_eq!(t.on_rest, 0, "{t:?}");
    // a level's pieces joined over the tip's edge: 5 353 ways in and out unjoined, 3 370 joined
    // from pieces in the middle of a level (v4.8.4), 2 729 joined in order, 2 357 with a level's
    // piece linked along the surface to the next below it (2026-12-12; Mar's impeller at 0.4:
    // 5 h 17 to 2 h 02)
    assert!(w.rapids <= 2500, "{} rapids", w.rapids);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
}
