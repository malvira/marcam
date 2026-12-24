//! Rotary wall finishing on a picked wall (Mar, 2026-12-12: "It doesn't look like wall stays on
//! the picked surfaces"): the faces a pick set were dropped (the operation had no `faces`), and
//! every wall in the X range was finished. One fin's one side picked (picked_strip/mod.rs's
//! fins): the tool touches that side alone, all down it, and no other fin's walls nor the hub.

use crate::picked_strip;

use picked_strip::*;
use serde_json::json;

fn wall_on_one_side(follow_walls: bool) {
    let (mesh, _) = finned();
    let side = first_fin_side(&mesh);
    let (ids, picked) = picked(&mesh, &side);
    let j = job(
        json!({"type": "rotary_wall", "tool": 3, "x_range": [-30.0, -13.0],
        "step_down": 0.5, "sample_mm": 0.2, "follow_walls": follow_walls, "faces": ids,
        "feed": 600.0, "plunge_feed": 100.0}),
    );
    let (tps, moves) = plan(&j, &mesh);
    let w = way(&moves, 0.05);
    let t = touch(&mesh, &picked, &w.cuts);
    eprintln!(
        "follow_walls {follow_walls}: {t:?} rapids {} ({:.0} mm) feed {:.0} mm",
        w.rapids, w.rapid_length, w.feed_length
    );
    // down the picked side all along it: some 13 levels of 17 mm (before: every fin's both sides)
    assert!(t.on_picks as f64 * 0.05 > 150.0, "{t:?}");
    // nothing else: no other wall, not the hub, not over the side's edge onto the fin's tip
    assert_eq!(t.on_rest, 0, "{t:?}");
    assert!(t.on_edge * 50 <= t.cutting, "rolls over the edge: {t:?}");
    // a way down and up a level, not one per stretch between samples
    assert!(w.rapids <= 4 * 40, "{} rapids", w.rapids);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
}

#[test]
fn rotary_wall_finishes_the_picked_wall_alone() {
    wall_on_one_side(false);
}

#[test]
fn rotary_wall_facing_the_walls_finishes_the_picked_wall_alone() {
    wall_on_one_side(true);
}
