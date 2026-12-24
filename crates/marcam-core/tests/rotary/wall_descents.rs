//! (2026-12-13, the full-size test impeller: rotary wall on the picked blade sides 15.7 mm off
//! the axis, after a stepped roughing that cannot reach under the blades' lean: 15 rapids
//! through the stock, the tip up to 4 mm in) off the axis, the rotary wall pass came down to
//! each level by rapid to 0.5 mm over where it starts, whatever the operations before left
//! there. Its descents now stop over the stock as the moves before left it and feed the rest of
//! the way. A fin's side picked (picked_strip/mod.rs) on the bar as it comes, nothing cut
//! first: every descent was a rapid through the bar.

use crate::picked_strip;

use marcam::Move;
use picked_strip::*;
use serde_json::json;

const PLUNGE: f64 = 100.0;

#[test]
fn rotary_wall_off_the_axis_feeds_its_descents_into_the_stock() {
    let (mesh, _) = finned();
    let side = first_fin_side(&mesh);
    let (ids, _) = picked(&mesh, &side);
    let j = job(
        json!({"type": "rotary_wall", "tool": 3, "x_range": [-30.0, -13.0],
        "step_down": 0.5, "sample_mm": 0.2, "y_offset": 0.9, "faces": ids,
        "feed": 600.0, "plunge_feed": PLUNGE}),
    );
    let (tps, moves) = plan(&j, &mesh);
    let s = marcam::simulate_job(&j, &tps, Some(&mesh), 0.1, 240, 0.02).unwrap();
    let st = &s.programs[0].1;
    assert!(
        st.rapid_hits.is_empty(),
        "{} rapid(s) through the stock: moves {:?}",
        st.rapid_hits.len(),
        st.rapid_hits
    );
    // the descents fed through the bar: longer than the 0.5 mm over the start they were
    let fed = moves
        .windows(2)
        .filter(|w| match (&w[0], &w[1]) {
            (
                Move::Pose { tip: a, .. },
                Move::Pose {
                    tip: b,
                    feed: Some(f),
                    ..
                },
            ) => *f == PLUNGE && (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt() > 0.6,
            _ => false,
        })
        .count();
    assert!(fed > 0, "no descent fed through the bar");
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
}
