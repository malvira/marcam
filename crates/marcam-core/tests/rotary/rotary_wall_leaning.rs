//! Rotary wall finishing on blades that lean over their channels and twist along the axis (Mar,
//! 2026-12-10, the impeller: "rotary wall finishing works ok for the lower wall but is terrible
//! for the upper wall"). On the face a blade leans over, a ball dropped from above jumps from the
//! channel's floor onto the blade's edge; the wall's line, found between two samples round the
//! axis, lay on that jump, and the pass along it went up the blade and down again at every point.

use marcam::job::Job;
use marcam::mesh::Mesh;
use marcam::toolpath::Move;
use serde_json::json;

/// A hub (radius 4) with four blades 1.2 mm thick out to radius 10, each with a lip 2 mm high
/// at its top reaching `lip` mm over the channel on one side, turning `twist` degrees a mm
/// along X, from X -18 to -8.
fn lipped(lip: f64, twist: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let (x0, x1, n) = (-18.0, -8.0, 40);
    // (its section, the root inside the hub; the lip's underside at radius 8)
    let sec = [
        (-0.6, 0.0),
        (0.6, 0.0),
        (0.6, 8.0),
        (0.6 + lip, 8.0),
        (0.6 + lip, 10.0),
        (-0.6, 10.0),
    ];
    let m = sec.len();
    for k in 0..4 {
        let ring = |x: f64| -> Vec<[f64; 3]> {
            let (s, c) = (k as f64 * 90.0 + twist * (x - x0)).to_radians().sin_cos();
            sec.iter()
                .map(|&(y, z)| [x, y * c - z * s, y * s + z * c])
                .collect()
        };
        let rings: Vec<Vec<[f64; 3]>> = (0..=n)
            .map(|i| ring(x0 + (x1 - x0) * i as f64 / n as f64))
            .collect();
        for w in rings.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            for i in 0..m {
                let j = (i + 1) % m;
                t.push([a[i], a[j], b[j]]);
                t.push([a[i], b[j], b[i]]);
            }
        }
        // (the ends: fanned from the lip's inner corner, inside the section)
        for (r, flip) in [(&rings[0], true), (&rings[n], false)] {
            for i in [3, 4, 5, 0] {
                let j = (i + 1) % m;
                t.push(if flip {
                    [r[2], r[j], r[i]]
                } else {
                    [r[2], r[i], r[j]]
                });
            }
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// How far above its level, at most, the tip goes along the first wall of each stretch (out
/// along X) and along the second (back).
fn above_level(moves: &[Move]) -> [f64; 2] {
    let mut worst = [0.0f64; 2];
    let (mut x, mut level, mut wall) = (None::<f64>, None::<f64>, None::<usize>);
    for m in moves {
        match m {
            // (the level: where it comes down from a rapid; a plunge within the pass is down off
            // the wall again)
            Move::Plunge { r, .. } if wall.is_none() => {
                level = Some(*r);
                wall = Some(0);
            }
            Move::Rapid { .. } => wall = None,
            Move::Cut { x: nx, r, .. } => {
                if let (Some(l), Some(w), Some(px)) = (level, wall, x) {
                    let w = if w == 0 && *nx < px - 1e-9 { 1 } else { w };
                    wall = Some(w);
                    worst[w] = worst[w].max(r - l);
                }
                x = Some(*nx);
                continue;
            }
            _ => {}
        }
        if let Move::Rapid { x: Some(nx), .. } = m {
            x = Some(*nx);
        }
    }
    worst
}

#[test]
fn rotary_wall_keeps_to_its_level_under_a_blade_leaning_over() {
    for twist in [3.0, -3.0] {
        let mesh = lipped(2.0, twist);
        let j = Job::from_json(
            &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
                "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
                "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
                "programs": [{"name": "p", "title": "p", "operations": [
                    {"type": "rotary_wall", "tool": 1, "x_range": [-17.0, -9.0], "step_down": 0.5,
                     "sample_mm": 0.2, "tolerance": 0.005, "follow_walls": false,
                     "feed": 375.0, "plunge_feed": 60.0}]}]})
            .to_string(),
        )
        .unwrap();
        let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        let w = above_level(&tps[0].moves);
        eprintln!(
            "twist {twist}: above level {w:?}, {} moves",
            tps[0].moves.len()
        );
        // along both faces at its level: not up onto the blade and down again
        assert!(w[0] < 0.045 && w[1] < 0.045, "twist {twist}: {w:?}");
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
    }
}
