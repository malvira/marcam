//! (survey item 48: slot feed, ramps along the contour) on the op test part `op_block`: its
//! flat-floor pocket (as offset loops: the slot feed is a shaped pocket's, not adaptive
//! clearing's) and its cut-out contour (without tabs: a ramping contour has none), after the
//! facing, the 3.175 mm cutter. "before": as set, F300; "matched": the code as before at F180
//! everywhere (the slots' load after); "after": F300, `slot_feed = 0.6` on both and the contour
//! ramping down along itself at 3 degrees. All clean; after: the full-width passes at 180, the
//! rest at 300, no straight plunge below the top, quicker than matched.

use crate::op_parts;

use serde_json::{json, Value};

/// (straight plunges below the top, the lowest and highest feeds at a constant height)
fn measure(nc: &str) -> (usize, f64, f64) {
    let (mut z, mut x, mut y, mut f) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut plunges, mut lo, mut hi) = (0usize, f64::INFINITY, 0.0f64);
    for l in nc.lines() {
        let s = l.split(['(', ';']).next().unwrap_or("");
        let g1 = s.split_whitespace().any(|w| w == "G1" || w == "G01");
        let (mut nx, mut ny, mut nz) = (x, y, z);
        for w in s.split_whitespace() {
            let v = w[1..].parse::<f64>();
            match (w.as_bytes()[0], v) {
                (b'X', Ok(v)) => nx = v,
                (b'Y', Ok(v)) => ny = v,
                (b'Z', Ok(v)) => nz = v,
                (b'F', Ok(v)) => f = v,
                _ => {}
            }
        }
        // (below the faced top, -0.5)
        if g1 && nz < -0.51 {
            if nx == x && ny == y && nz < z {
                plunges += 1;
            } else if nz == z {
                lo = lo.min(f);
                hi = hi.max(f);
            }
        }
        (x, y, z) = (nx, ny, nz);
    }
    (plunges, lo, hi)
}

#[test]
fn op_block_slot_feed_and_spiral_contour() {
    let p = op_parts::project("op_block");
    let ops = |feed: f64, after: bool| -> Vec<Value> {
        let mut pocket = op_parts::op(&p, "setup1", "op3");
        pocket["id"] = json!("survey48_pocket");
        pocket["adaptive"] = json!(false);
        pocket["feed"] = json!(feed);
        let mut contour = op_parts::op(&p, "setup1", "op17");
        contour["id"] = json!("survey48_contour");
        contour["tabs"] = json!(0);
        contour["feed"] = json!(feed);
        if after {
            pocket["slot_feed"] = json!(0.6);
            contour["slot_feed"] = json!(0.6);
            // (down in a spiral: main's Spiral; 48's own contour ramp left out, Mar 12-15)
            contour["spiral"] = json!(true);
        }
        vec![pocket, contour]
    };
    let face = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[]));
    let mut got = Vec::new();
    for (what, feed, after) in [
        ("before", 300.0, false),
        ("matched", 180.0, false),
        ("after", 300.0, true),
    ] {
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &ops(feed, after)));
        op_parts::assert_clean(&r, what, 0.01);
        let (plunges, lo, hi) = measure(&r.nc.join("\n"));
        let secs = r.secs - face.secs;
        eprintln!("{what}: {secs:.0} s, {plunges} plunges, feeds {lo}..{hi}");
        got.push((secs, plunges, lo, hi));
    }
    // before: everything at the feed, plunges
    assert_eq!((got[0].2, got[0].3), (300.0, 300.0), "{got:?}");
    assert!(got[0].1 > 0, "{got:?}");
    // after: the full-width passes at 180, the rest at 300; no straight plunge below the top
    assert_eq!((got[2].2, got[2].3), (180.0, 300.0), "{got:?}");
    assert_eq!(got[2].1, 0, "{got:?}");
    assert!(got[2].0 < got[1].0, "{got:?}");
    // (12-12: before 1184 s, matched 1942 s, after 1864 s; a change of more than a fifth is
    // looked at)
    assert!((1490.0..2240.0).contains(&got[2].0), "{got:?}");
}
