//! Finishing round the bar on a narrow strip picked: a fin's tip (Mar, 2026-12-10, one blade's
//! tip picked on the impeller: "rotary adaptive finish comes up with crazy over-zealous
//! toolpaths. it should really just machine the picked surface and follow the contour
//! smoothly"). See picked_strip/mod.rs.

mod picked_strip;

use picked_strip::*;
use serde_json::json;

#[test]
fn rotary_adaptive_finish_keeps_to_a_picked_strip_and_follows_it() {
    let (mesh, tip_of) = finned();
    let (ids, picked) = picked(&mesh, &tip_of);
    let j = job(
        json!({"type": "rotary_adaptive_finish", "tool": 3, "x_range": [-30.0, -4.0],
        "finish": 0.6, "faces": ids, "feed": 600.0, "plunge_feed": 100.0}),
    );
    let (tps, moves) = plan(&j, &mesh);
    let w = way(&moves, 0.05);
    if let Ok(f) = std::env::var("STRIP_DUMP") {
        std::fs::write(f, serde_json::to_string(&moves).unwrap()).unwrap();
    }
    let t = touch(&mesh, &picked, &w.cuts);
    eprintln!(
        "{t:?} longest {:.2} rapids {} ({:.0} mm) feed {:.0} mm",
        w.longest, w.rapids, w.rapid_length, w.feed_length
    );
    // it cuts the tip, all along it (two sides of 26 mm and more)
    assert!(t.on_picks as f64 * 0.05 > 52.0, "{t:?}");
    // the ball touches the rest of the part nowhere, and the picks' edges hardly
    assert_eq!(t.on_rest, 0, "{t:?}");
    assert!(t.on_edge * 50 <= t.cutting, "rolls over the edge: {t:?}");
    // along the strip, not across it: few ways in and out, no long move
    assert!(w.longest < 2.0, "a feed move of {:.2} mm", w.longest);
    assert!(w.rapids <= 45, "{} rapids", w.rapids);
    // and clean of the part
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.005), "{g:?}");
}
