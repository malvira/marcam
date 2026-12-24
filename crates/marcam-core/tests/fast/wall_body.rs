//! (2026-12-13, the full-size test impeller after roughing: rotary wall on a picked blade side,
//! 4 mm off the axis facing the walls, put the holder 5 mm into the blade beside it near the hub,
//! the shank into it too) off the axis, the tool's shank and holder are kept clear of the part:
//! the tool lifted where they would meet it, a pose turned only as far as they stay clear. A fin's
//! side picked (picked_strip/mod.rs), the tool with a shank 8 mm wide from 2 mm above its 2 mm
//! ball: upright beside the side, the ball on it, that shank went 1.4 mm into the fin. (Facing the
//! walls, the tool turned there leans its shank off the fin: checked too, as it must stay so.)

use crate::picked_strip;

use marcam::Move;
use picked_strip::*;
use serde_json::json;

/// The shank's radius, from this far above the tip, to the stickout.
const SHANK: f64 = 4.0;
const FLUTE: f64 = 2.0;
const STICKOUT: f64 = 20.0;

/// `left`: the stock an operation before it leaves on the part (mm), which the shank must keep
/// clear of too.
fn shank_clear(follow_walls: bool, left: f64) {
    let (mesh, _) = finned();
    let side = first_fin_side(&mesh);
    let (ids, picked) = picked(&mesh, &side);
    let mut j = job(
        json!({"type": "rotary_wall", "tool": 3, "x_range": [-30.0, -13.0],
        "step_down": 0.5, "sample_mm": 0.2, "y_offset": 0.9, "follow_walls": follow_walls,
        "faces": ids, "feed": 600.0, "plunge_feed": 100.0}),
    );
    if left > 0.0 {
        // (a rotary roughing before it, coarse, leaving `left` on the part)
        let rough = json!({"type": "rotary_rough", "tool": 3, "x_range": [-30.0, -13.0],
            "step_down": 3.0, "step_x": 3.0, "sample_deg": 12.0, "leave_radial": left,
            "feed": 600.0, "plunge_feed": 100.0});
        j.programs[0]
            .operations
            .insert(0, serde_json::from_value(rough).unwrap());
    }
    let t3 = j.tools.iter_mut().find(|t| t.number == 3).unwrap();
    t3.flute_length = Some(FLUTE);
    t3.shank_diameter = Some(2.0 * SHANK);
    t3.stickout = Some(STICKOUT);
    let (tps, moves) = plan(&j, &mesh);
    // the shank along each pose's axis, against the part's triangles near it: balls inside it
    let mut poses = 0;
    let mut worst = 0.0f64;
    for m in &moves {
        let Move::Pose {
            tip,
            axis,
            feed: Some(_),
        } = m
        else {
            continue;
        };
        poses += 1;
        let near: Vec<&[[f64; 3]; 3]> = mesh
            .triangles
            .iter()
            .filter(|t| t.iter().any(|p| (p[0] - tip[0]).abs() < SHANK + 1.0))
            .collect();
        let mut h = FLUTE + 0.25;
        while h <= STICKOUT {
            let p = [0, 1, 2].map(|k| tip[k] + h * axis[k]);
            let d = near
                .iter()
                .map(|t| tri_dist(p, t))
                .fold(f64::INFINITY, f64::min);
            // (a ball inside the shank, the stock left on the part included: as wide as it, or
            // as far as its start below)
            worst = worst.max((SHANK + left).min(h - FLUTE + left) - d);
            h += 0.25;
        }
    }
    eprintln!(
        "follow_walls {follow_walls}, {left} mm left: {poses} poses, shank at most {worst:.3} mm into the part and what is left on it"
    );
    assert!(poses > 0);
    assert!(worst < 0.02, "the shank {worst:.3} mm into the part");
    // still on the side, where the shank lets it (its top 3 mm), nothing else
    let w = way(&moves, 0.05);
    let t = touch(&mesh, &picked, &w.cuts);
    assert!(t.on_picks > 0, "{t:?}");
    assert_eq!(t.on_rest, 0, "{t:?}");
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
}

#[test]
fn rotary_wall_off_the_axis_keeps_its_shank_clear() {
    shank_clear(false, 0.0);
}

#[test]
fn rotary_wall_facing_the_walls_keeps_its_shank_clear() {
    shank_clear(true, 0.0);
}

/// (2026-12-13, the full-size test impeller: 234 shank hits in the wall pass, each in the 0.3 and
/// 0.6 mm its roughings left on the blades beside the face cut) the stock the operations before
/// left on the part is kept clear of too.
#[test]
fn rotary_wall_off_the_axis_keeps_its_shank_clear_of_what_was_left() {
    shank_clear(false, 0.5);
}

#[test]
fn rotary_wall_facing_the_walls_keeps_its_shank_clear_of_what_was_left() {
    shank_clear(true, 0.5);
}
