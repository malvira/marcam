//! Finishing round the bar on a narrow strip picked: a fin's tip (Mar, 2026-12-10, one blade's
//! tip picked on the impeller: "rotary adaptive finish comes up with crazy over-zealous
//! toolpaths. it should really just machine the picked surface and follow the contour
//! smoothly"). See picked_strip/mod.rs.

use crate::picked_strip;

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

/// (Mar, 2026-12-10, a blade's tip picked for a rotary flowline on the impeller: "flowline is
/// better, but still machines down off the picked face")
#[test]
fn rotary_flowline_keeps_to_a_picked_strip() {
    let (mesh, tip_of) = finned();
    let (ids, picked) = picked(&mesh, &tip_of);
    let j = job(
        json!({"type": "rotary_flowline", "tool": 3, "x_range": [-30.0, -4.0], "span": "sector",
        "stepover_mm": 0.25, "sample_mm": 0.2, "faces": ids, "feed": 600.0, "plunge_feed": 100.0}),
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
    // it cuts the tip all along it, and the ball neither touches the rest of the part nor rolls
    // over the tip's edges down the fin's sides (before: three quarters of the cut on the edges)
    assert!(t.on_picks as f64 * 0.05 > 52.0, "{t:?}");
    assert_eq!(t.on_rest, 0, "{t:?}");
    assert!(t.on_edge * 50 <= t.cutting, "rolls over the edge: {t:?}");
    assert!(w.rapids <= 24, "{} rapids", w.rapids);
    // (the facets' few microns, as before)
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
}

/// (Mar, 2026-12-10, the impeller: "rotary deburr also takes a weird path", two slots across the
/// blades' tops where they turn steeply down) the fins' top edges deburred: where a fin's top
/// turns down its 56° slope, across the fin, the bit's tip was `depth` under the crease, buried
/// below the slope, and the cone cut a V-groove across the fin. Every tip is on the part's
/// surface: on a fin's side, or out on its slope.
#[test]
fn rotary_deburr_chamfers_a_crease_without_a_groove() {
    let (mesh, _) = finned();
    let mut j = job(
        json!({"type": "rotary_deburr", "tool": 4, "x_range": [-30.0, -4.0],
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
    // the tips (every 0.05 mm of the feed moves), and how deep each is inside a fin (its
    // thickness and its height), at most
    let mut tips: Vec<[f64; 3]> = Vec::new();
    let (mut x, mut r, mut a) = (0.0f64, 0.0f64, 0.0f64);
    let at = |x: f64, r: f64, a: f64| {
        let (s, c) = a.to_radians().sin_cos();
        [x, r * s, r * c]
    };
    for m in &moves {
        match *m {
            marcam::Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                x = nx.unwrap_or(x);
                r = nr.unwrap_or(r);
                a = na.unwrap_or(a);
            }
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
                    tips.push(at(x + (nx - x) * t, r + (nr - r) * t, a + (na - a) * t));
                }
                (x, r, a) = (nx, nr, na);
            }
            _ => {}
        }
    }
    let mut buried = 0.0f64;
    let mut across = 0;
    for p in &tips {
        for k in 0..3 {
            let th = (120.0 * k as f64 + TWIST * (p[0] - X[0])).to_radians();
            let (s, c) = th.sin_cos();
            let (r, v) = (p[1] * c + p[2] * s, -p[1] * s + p[2] * c);
            if r > HUB && (-12.2..=-11.8).contains(&p[0]) && v.abs() < 0.3 {
                across += 1;
            }
            let inside = (0.5 * THICK - v.abs()).min(tip(p[0]) - r);
            buried = buried.max(inside);
        }
    }
    eprintln!(
        "{} tips, {across} across the crease, buried {buried:.3}",
        tips.len()
    );
    // (the crease chamfered, across each fin)
    assert!(across > 0, "the crease is left");
    assert!(buried < 0.03, "a tip {buried:.3} mm inside a fin");
}
