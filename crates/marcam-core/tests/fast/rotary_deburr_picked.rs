//! Rotary deburr on picked faces (Mar, 2026-12-12, of rotary wall finishing: "It doesn't look
//! like wall stays on the picked surfaces"; a deburr's picks were dropped the same way, its
//! operation had no `faces`): one fin's tip picked on picked_strip/mod.rs's hub, only that fin's
//! top edges are deburred, not the other two fins'.

use crate::picked_strip;

use picked_strip::*;
use serde_json::json;

/// The bit's tips every 0.05 mm along the feed moves, in the part's frame.
fn tips(moves: &[marcam::Move]) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let (mut x, mut r, mut a) = (0.0f64, 0.0f64, 0.0f64);
    let at = |x: f64, r: f64, a: f64| {
        let (s, c) = a.to_radians().sin_cos();
        [x, r * s, r * c]
    };
    for m in moves {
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
                let n = (((nx - x).abs() + (nr - r).abs() + r * (na - a).to_radians().abs()) / 0.05)
                    .ceil()
                    .max(1.0) as usize;
                for k in 1..=n {
                    let t = k as f64 / n as f64;
                    out.push(at(x + (nx - x) * t, r + (nr - r) * t, a + (na - a) * t));
                }
                (x, r, a) = (nx, nr, na);
            }
            _ => {}
        }
    }
    out
}

/// Which fin a tip is at (within 1.5 mm of its middle plane, out past the hub), if any.
fn fin_of(p: [f64; 3]) -> Option<usize> {
    (0..3).find(|&k| {
        let th = (120.0 * k as f64 + TWIST * (p[0] - X[0])).to_radians();
        let (s, c) = th.sin_cos();
        let (r, v) = (p[1] * c + p[2] * s, -p[1] * s + p[2] * c);
        r > HUB && v.abs() < 1.5
    })
}

#[test]
fn rotary_deburr_keeps_to_the_edges_of_the_faces_picked() {
    let (mesh, tip_of) = finned();
    let (ids, _) = picked(&mesh, &tip_of);
    let mut j = job(
        json!({"type": "rotary_deburr", "tool": 4, "x_range": [-30.0, -4.0], "faces": ids,
        "depth": 0.3, "min_angle": 45.0, "sample_mm": 0.2, "feed": 375.0, "plunge_feed": 60.0}),
    );
    let mut v = serde_json::to_value(&j).unwrap();
    v["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!({"number": 4, "description": "V-bit 90",
        "kind": "vbit", "angle": 90.0, "diameter": 4.0, "flute_length": 4.0}));
    v["stock"]["radius"] = json!(11.05);
    j = marcam::job::Job::from_json(&v.to_string()).unwrap();
    let (_, moves) = plan(&j, &mesh);
    let t = tips(&moves);
    let mut by = [0usize; 4];
    for p in &t {
        by[fin_of(*p).unwrap_or(3)] += 1;
    }
    eprintln!("tips by fin {by:?}");
    // the picked fin's top edges, both sides along it (26 mm and more)
    assert!(by[0] as f64 * 0.05 > 40.0, "{by:?}");
    // and no other fin's (before: all three fins' edges)
    assert_eq!(by[1] + by[2], 0, "{by:?}");
}
