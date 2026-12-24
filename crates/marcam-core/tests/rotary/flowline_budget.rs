//! (Mar, 2026-12-10: a rotary flowline over the blades' sides facing the walls refused as "too
//! fine to plan" on his impeller at normal finish settings) facing the walls gets the finishing
//! budget, as the adaptive finishes do, the Y offset worked out or typed; over the axis, or with
//! one Y for each side, the usual one.

use marcam::job::Operation;
use marcam::{budget, op_limit};
use serde_json::json;

fn flowline(sides: &str, follow: bool, y: f64) -> Operation {
    serde_json::from_value(json!({
        "type": "rotary_flowline", "tool": 2, "x_range": [-17.0, -7.0], "stepover_mm": 0.25,
        "sides": sides, "follow_walls": follow, "y_offset": y, "feed": 375.0, "plunge_feed": 60.0,
    }))
    .unwrap()
}

#[test]
fn facing_the_walls_gets_the_finishing_budget() {
    for sides in ["plus", "minus", "both"] {
        assert_eq!(
            op_limit(&flowline(sides, true, 0.0)),
            budget::FINISH_LIMIT,
            "{sides}, facing the walls"
        );
        assert_eq!(
            op_limit(&flowline(sides, false, 0.0)),
            budget::OP_LIMIT,
            "{sides}, one Y for each side"
        );
        // (a Y offset given: Y varies from it, facing the walls as much work)
        assert_eq!(
            op_limit(&flowline(sides, true, 2.0)),
            budget::FINISH_LIMIT,
            "{sides}, a Y offset given, facing the walls"
        );
        assert_eq!(
            op_limit(&flowline(sides, false, 2.0)),
            budget::OP_LIMIT,
            "{sides}, a Y offset given, one Y for each side"
        );
    }
    assert_eq!(
        op_limit(&flowline("over_axis", true, 0.0)),
        budget::OP_LIMIT,
        "over the axis"
    );
}
