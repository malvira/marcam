//! (2026-12-12, the full-size test impeller with its blade sides as faces: rotary wall on one
//! picked side, which leans over its floor) over the axis the tool reached only the top 4 mm of
//! that side, 2% of it; upright 4 mm off the axis, facing the walls, it reaches 91% (about all a
//! 2 mm ball can), but at a 0.3 mm step it was refused as "too fine to plan". The tool off the
//! axis (a Y offset, or facing the walls) gets the finishing budget, as the flowline facing the
//! walls; over the axis, the usual one.

use marcam::job::Operation;
use marcam::{budget, op_limit};
use serde_json::json;

fn wall(follow: bool, y: f64) -> Operation {
    serde_json::from_value(json!({
        "type": "rotary_wall", "tool": 2, "x_range": [-19.4, 0.0], "step_down": 0.3,
        "follow_walls": follow, "y_offset": y, "feed": 375.0, "plunge_feed": 60.0,
    }))
    .unwrap()
}

#[test]
fn off_the_axis_gets_the_finishing_budget() {
    assert_eq!(
        op_limit(&wall(true, 4.0)),
        budget::FINISH_LIMIT,
        "Y offset, facing the walls"
    );
    assert_eq!(
        op_limit(&wall(false, 4.0)),
        budget::FINISH_LIMIT,
        "Y offset"
    );
    assert_eq!(
        op_limit(&wall(true, 0.0)),
        budget::FINISH_LIMIT,
        "facing the walls"
    );
    assert_eq!(
        op_limit(&wall(false, 0.0)),
        budget::OP_LIMIT,
        "over the axis"
    );
}
