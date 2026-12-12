//! (The toolpath survey, 2026-12-10) an adaptive pocket's wall laps keep the tool's radius from
//! the walls everywhere, round a corner of the part that stands into the pocket too: the grid's
//! loop cut across it, and the smoothing after (0.01 mm, both ways) more, 0.009 mm into it
//! with a 3.175 mm flat (the G-code's `G1 X28.413 Y27.226` came 1.5811 from the corner at X30
//! Y21.6).

use marcam::{plan_with_mesh, Move};
use serde_json::json;

/// The pocket of the survey's plate: an L, an arm to the right (X 30..48) and a slot up.
const OUTLINE: [[f64; 2]; 12] = [
    [6.0, 11.0],
    [30.0, 11.0],
    [30.0, 17.4],
    [48.0, 17.4],
    [48.0, 21.6],
    [30.0, 21.6],
    [30.0, 29.0],
    [20.5, 29.0],
    [20.5, 36.0],
    [15.5, 36.0],
    [15.5, 29.0],
    [6.0, 29.0],
];

fn wall_distance(p: [f64; 2]) -> f64 {
    (0..OUTLINE.len())
        .map(|k| {
            let (a, b) = (OUTLINE[k], OUTLINE[(k + 1) % OUTLINE.len()]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]))
                .clamp(0.0, 1.0);
            (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn an_adaptive_pockets_laps_clear_a_corner_standing_into_it() {
    let project = json!({
        "schema_version": "0.2", "name": "corner", "models": [],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "spiral-o-metal-3.175x12"}],
        "setups": [{
            "id": "s", "name": "vise", "machine": "makera-z1-4axis", "clearance": 5.0,
            "part": [], "spindle_rpm": 12000,
            "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [60.0, 40.0, 0.0]},
            "holding": {"kind": "vise", "tailstock": false},
            "operations": [{"id": "p", "type": "pocket", "tool": 1, "paths": [OUTLINE],
                "depth": 4.0, "step_down": 2.0, "stepover": 0.25, "adaptive": true,
                "feed": 800.0, "plunge_feed": 60.0}],
            "outputs": [{"name": "p", "title": "p", "operations": ["p"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, None).unwrap();
    let r = 3.175 / 2.0;
    let (mut nearest, mut at) = (f64::INFINITY, [0.0; 2]);
    let mut from: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
        let to = match *m {
            Move::Line3 { x, y, z, .. } => [x, y, z],
            Move::Rapid3 { x, y, z } => {
                let p = from.unwrap_or([0.0, 0.0, 10.0]);
                from = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
                continue;
            }
            _ => continue,
        };
        if let Some(a) = from.filter(|a| to[2] < -0.01 && a[2] < -0.01) {
            for k in 0..=50 {
                let t = k as f64 / 50.0;
                let p = [a[0] + (to[0] - a[0]) * t, a[1] + (to[1] - a[1]) * t];
                let d = wall_distance(p);
                if d < nearest {
                    (nearest, at) = (d, p);
                }
            }
        }
        from = Some(to);
    }
    assert!(
        nearest >= r - 1e-6,
        "the tool's centre {nearest:.5} mm from a wall (its radius {r}) at X{:.3} Y{:.3}",
        at[0],
        at[1]
    );
}
