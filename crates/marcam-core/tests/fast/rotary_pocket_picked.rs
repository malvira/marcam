//! A rotary pocket on picked faces (Mar, 2026-12-12, of rotary wall finishing: "It doesn't look
//! like wall stays on the picked surfaces"; a rotary pocket's picks were dropped the same way,
//! its operation had no `faces`): on picked_strip/mod.rs's hub, the hub's floor of one channel
//! picked (painted), only that channel is cleared, not the other two.

use crate::picked_strip;

use picked_strip::*;
use serde_json::json;

/// The channel a point is in (0: from the first fin to the second, round the twist).
fn channel_of(p: [f64; 3]) -> usize {
    let phi = p[2].atan2(p[1]).to_degrees();
    let u = (phi - TWIST * (p[0] - X[0])).rem_euclid(360.0);
    (u / 120.0) as usize % 3
}

#[test]
fn rotary_pocket_clears_the_channel_picked_alone() {
    let (mesh, _) = finned();
    // the hub's facets from 70 to 100 degrees: the first channel's floor all along
    let on: Vec<bool> = (0..mesh.triangles.len())
        .map(|k| k < 2 * 72 && (14..20).contains(&(k / 2)))
        .collect();
    let id = marcam::surface::painted_id(&on);
    let j = job(
        json!({"type": "rotary_pocket", "tool": 3, "x_range": [-30.0, -4.0],
        "faces": [id], "step_down": 1.5, "stepover": 0.4, "feed": 600.0, "plunge_feed": 100.0}),
    );
    let (_, moves) = plan(&j, &mesh);
    // (the part's frame: A turns Z towards Y)
    let at = |x: f64, r: f64, a: f64| {
        let (s, c) = a.to_radians().sin_cos();
        [x, r * s, r * c]
    };
    let (mut x, mut r, mut a) = (0.0f64, 0.0f64, 0.0f64);
    let mut by = [0usize; 3];
    for m in &moves {
        match *m {
            marcam::Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => (x, r, a) = (nx.unwrap_or(x), nr.unwrap_or(r), na.unwrap_or(a)),
            marcam::Move::Plunge { r: nr, .. } => r = nr,
            marcam::Move::Cut {
                x: nx,
                r: nr,
                a: na,
                ..
            } => {
                (x, r, a) = (nx, nr, na);
                by[channel_of(at(x, r, a))] += 1;
            }
            _ => {}
        }
    }
    eprintln!("cuts by channel {by:?}");
    // the channel picked cleared (5,013 cuts), and no other (before: all three)
    assert!(by[0] > 2000, "{by:?}");
    assert_eq!(by[1] + by[2], 0, "{by:?}");
}
