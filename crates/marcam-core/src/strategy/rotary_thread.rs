//! Rotary thread milling: an outside screw thread cut round the bar the way a lathe cuts one with
//! a single-point tool. A V-bit stands radially over the axis (Y 0, its point towards the axis);
//! A turns continuously while X advances one lead (pitch x starts) a turn, so the point traces
//! the thread's helix and the V's flanks are the thread's. The V goes down to the thread's depth
//! in radial passes, each taking the same area of it (the first deepest, then less and less),
//! then spring passes at the depth.
//!
//! Sense: the work turns right-handed about +X with A (see [`crate::kinematics`]); the part's
//! point under the tool at angle A is at -A about X, so on a right-hand thread (advancing +X
//! while turning right-handed) X falls as A rises. A climb pass turns A up.
//!
//! Ends: past a free end the V starts (or finishes) in the air, its widest at the bar clear of
//! the end and `runout` beyond; at a shoulder it stops short of the shoulder's face by the V's
//! half-width there (as high as the shoulder stands, at most the tool's radius) and lifts
//! straight out.

use crate::det::Det;
use crate::job::RotaryThread;
use crate::toolpath::Builder;

/// What stands at each end of the thread, below and above it in X: None, nothing (the V runs
/// out in the air); Some(rise), a shoulder `rise` mm above the major radius.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ThreadEnds {
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

/// The V's depth below the major diameter for a V-bit of `angle` (degrees, included): the
/// one given, else where the V's flanks lie on the ISO profile's, half a pitch apart at the
/// pitch diameter (3/8 H below the major): 7/8 H for a 60° V, a sharp root.
pub fn depth_of(op: &RotaryThread, angle: f64) -> f64 {
    op.thread_depth.unwrap_or_else(|| {
        let h = 3f64.sqrt() / 2.0 * op.pitch;
        0.375 * h + op.pitch / (4.0 * (angle / 2.0).to_radians().dtan())
    })
}

/// The A (degrees) under which start `s` of `op`'s thread passes the tool at `x` (A 0: start 0
/// at `x_start` under the tool).
pub fn a_at(op: &RotaryThread, s: u32, x: f64) -> f64 {
    let lead = op.pitch * op.starts.max(1) as f64;
    let hand = if op.hand == "left" { -1.0 } else { 1.0 };
    -360.0 * s as f64 / op.starts.max(1) as f64 - hand * 360.0 * (x - op.x_start) / lead
}

/// Cut `op`'s thread with a V-bit of `angle` (included, degrees) and radius `tool_r` at its
/// widest; rapids at `safe_r`, down to `approach_r` before feeding in.
pub fn rotary_thread(
    b: &mut Builder,
    angle: f64,
    tool_r: f64,
    safe_r: f64,
    approach_r: f64,
    op: &RotaryThread,
    ends: ThreadEnds,
) -> Result<(), String> {
    if [op.pitch, op.diameter]
        .iter()
        .any(|v| v.is_nan() || *v <= 0.0)
    {
        return Err("rotary thread: the pitch and the diameter must be more than 0".into());
    }
    if op.starts == 0 {
        return Err("rotary thread: one start or more".into());
    }
    match op.hand.as_str() {
        "right" | "left" => {}
        h => return Err(format!("rotary thread: hand {h:?}: right or left")),
    }
    let tan_h = (angle / 2.0).to_radians().dtan();
    if !(tan_h.is_finite() && tan_h > 1e-3) {
        return Err("rotary thread: the V-bit's angle must be between 0 and 180 degrees".into());
    }
    let depth = depth_of(op, angle) - op.leave_radial;
    let r_major = op.diameter / 2.0;
    if depth.is_nan() || depth <= 0.0 {
        return Err(format!(
            "rotary thread: the thread's depth ({:.3} mm) less the stock to leave is nothing",
            depth + op.leave_radial
        ));
    }
    if depth >= r_major {
        return Err(format!(
            "rotary thread: {depth:.3} mm deep is through a {} mm bar",
            op.diameter
        ));
    }
    // (the V's width at the major diameter, its widest the tool's: a wider V than the tool is not
    // cut by its flanks)
    if depth * tan_h > tool_r + 1e-9 {
        return Err(format!(
            "rotary thread: the V-bit (Ø{:.2}) is too small for a {} mm pitch: its V is {:.2} mm wide at the thread's top",
            2.0 * tool_r,
            op.pitch,
            2.0 * depth * tan_h
        ));
    }
    let (lo, hi) = if op.x_start <= op.x_end {
        (op.x_start, op.x_end)
    } else {
        (op.x_end, op.x_start)
    };
    // the point's travel: past a free end the V clear of the bar and the runout beyond; short of
    // a shoulder by the V's half-width as high as it stands
    let half = depth * tan_h;
    let end = |e: Option<f64>| match e {
        None => half + op.runout.max(0.0),
        Some(rise) => -(((depth + rise.max(0.0)) * tan_h).min(tool_r) + 0.1),
    };
    let (x_lo, x_hi) = (lo - end(ends.lo), hi + end(ends.hi));
    if x_hi - x_lo < op.pitch {
        return Err(format!(
            "rotary thread: X {lo:.2}..{hi:.2} is too short for the V between its shoulders"
        ));
    }
    // a climb pass turns A up: on a right-hand thread X then falls
    let up = op.direction != "conventional";
    let right = op.hand != "left";
    let (x0, x1) = if up == right {
        (x_hi, x_lo)
    } else {
        (x_lo, x_hi)
    };
    let sweep = (a_at(op, 0, x1) - a_at(op, 0, x0)).abs();
    let n = ((sweep / op.segment_deg.max(0.05)).ceil() as usize).max(1);
    // the depths: the same area of the V each pass (the area goes as the depth squared)
    let passes = op.passes.max(1);
    let depths: Vec<f64> = (1..=passes)
        .map(|k| depth * (k as f64 / passes as f64).sqrt())
        .chain(std::iter::repeat_n(depth, op.spring_passes as usize))
        .collect();
    let approach = approach_r.max(r_major + 0.5);
    b.comment(format!(
        "--- rotary thread {}{} x {} {} hand, {} start(s) ---",
        if op.diameter.fract() == 0.0 {
            "M"
        } else {
            "Ø"
        },
        op.diameter,
        op.pitch,
        op.hand,
        op.starts
    ));
    for &d in &depths {
        let r = r_major - d;
        for s in 0..op.starts {
            if crate::budget::over() {
                return Ok(());
            }
            b.rapid_r(safe_r);
            b.rapid(Some(x0), None, Some(a_at(op, s, x0)));
            b.rapid_r(approach);
            b.plunge(r, op.plunge_feed);
            for i in 1..=n {
                let x = x0 + (x1 - x0) * i as f64 / n as f64;
                b.cut(x, r, a_at(op, s, x), op.feed, op.plunge_feed);
            }
            // out radially, straight up the V
            b.rapid_r(safe_r);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::Move;

    pub(super) fn op(extra: serde_json::Value) -> RotaryThread {
        let mut v = serde_json::json!({
            "tool": 3, "x_start": -20.0, "x_end": -5.0, "diameter": 10.0, "pitch": 1.5,
            "feed": 300.0, "plunge_feed": 60.0
        });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        serde_json::from_value(v).unwrap()
    }

    /// Each pass's cuts: (x, r, a).
    pub(super) fn passes(o: &RotaryThread, ends: ThreadEnds) -> Vec<Vec<(f64, f64, f64)>> {
        let mut b = Builder::new();
        rotary_thread(&mut b, 60.0, 3.0, 15.0, 6.0, o, ends).unwrap();
        let mut out: Vec<Vec<(f64, f64, f64)>> = Vec::new();
        for m in &b.moves {
            match *m {
                Move::Plunge { r, .. } => out.push(vec![(b.x.unwrap_or(0.0), r, f64::NAN)]),
                Move::Cut { x, r, a, .. } => out.last_mut().unwrap().push((x, r, a)),
                _ => {}
            }
        }
        for p in &mut out {
            p.remove(0);
        }
        out
    }

    #[test]
    fn a_lead_a_turn_right_hand_x_falls_as_a_rises() {
        let o = op(serde_json::json!({}));
        let ps = passes(&o, ThreadEnds::default());
        assert_eq!(ps.len(), 4);
        for p in &ps {
            for w in p.windows(2) {
                let (dx, da) = (w[1].0 - w[0].0, w[1].2 - w[0].2);
                // climb: A up; right hand: X down, a pitch every 360 degrees
                assert!(da > 0.0 && dx < 0.0);
                assert!((-dx / da * 360.0 - 1.5).abs() < 1e-9);
            }
        }
        // left hand: X rises with A
        let l = passes(
            &op(serde_json::json!({"hand": "left"})),
            ThreadEnds::default(),
        );
        let (a, b) = (l[0][0], l[0][1]);
        assert!(b.2 > a.2 && b.0 > a.0);
        // conventional: A falls
        let c = passes(
            &op(serde_json::json!({"direction": "conventional"})),
            ThreadEnds::default(),
        );
        assert!(c[0][1].2 < c[0][0].2 && c[0][1].0 > c[0][0].0);
    }

    #[test]
    fn deeper_each_pass_by_the_same_area_to_seven_eighths_h() {
        let o = op(serde_json::json!({"spring_passes": 1}));
        let ps = passes(&o, ThreadEnds::default());
        let h = 3f64.sqrt() / 2.0 * 1.5;
        let d: Vec<f64> = ps.iter().map(|p| 5.0 - p[0].1).collect();
        assert_eq!(d.len(), 5);
        assert!(
            (d[3] - 0.875 * h).abs() < 1e-9 && (d[4] - d[3]).abs() < 1e-12,
            "{d:?}"
        );
        // the V's area (as the depth squared) the same each pass
        let area: Vec<f64> = (0..4)
            .map(|k| d[k] * d[k] - if k > 0 { d[k - 1] * d[k - 1] } else { 0.0 })
            .collect();
        assert!(area.iter().all(|a| (a - area[0]).abs() < 1e-9), "{area:?}");
        // half a pitch wide at the pitch diameter (3/8 H below the major)
        let w = 2.0 * (d[3] - 0.375 * h) * 30f64.to_radians().tan();
        assert!((w - 0.75).abs() < 1e-9, "{w}");
        // and each pass at one radius all along
        assert!(ps
            .iter()
            .all(|p| p.iter().all(|c| (c.1 - p[0].1).abs() < 1e-12)));
    }

    #[test]
    fn runs_out_past_free_ends_and_stops_short_of_shoulders() {
        let o = op(serde_json::json!({"passes": 1}));
        let depth = depth_of(&o, 60.0);
        let half = depth * 30f64.to_radians().tan();
        let p = &passes(&o, ThreadEnds::default())[0];
        let (first, last) = (p.first().unwrap().0, p.last().unwrap().0);
        // from past the front (X -5) to past the back (X -20): the V clear, 1 mm beyond
        // (the first cut a segment, 3 degrees of a 1.5 lead, on from the plunge)
        let seg = 1.5 * 3.0 / 360.0;
        assert!(
            (first - (-5.0 + half + 1.0 - seg)).abs() < 1e-9
                && (last - (-20.0 - half - 1.0)).abs() < 1e-9,
            "{first} {last}"
        );
        // a shoulder 2 mm proud at the back: stops short of its face by the V's half-width there
        let s = &passes(
            &o,
            ThreadEnds {
                lo: Some(2.0),
                hi: None,
            },
        )[0];
        let last = s.last().unwrap().0;
        assert!(
            (last - (-20.0 + (depth + 2.0) * 30f64.to_radians().tan() + 0.1)).abs() < 1e-9,
            "{last}"
        );
        // a tall one: the tool's radius
        let s = &passes(
            &o,
            ThreadEnds {
                lo: Some(20.0),
                hi: None,
            },
        )[0];
        assert!((s.last().unwrap().0 - (-20.0 + 3.1)).abs() < 1e-9);
    }

    #[test]
    fn several_starts_a_lead_of_their_pitches_apart_by_a_turn_over_them() {
        let o = op(serde_json::json!({"starts": 2, "passes": 1}));
        let ps = passes(&o, ThreadEnds::default());
        assert_eq!(ps.len(), 2);
        let (p0, p1) = (&ps[0], &ps[1]);
        // a lead of 3 a turn
        let (dx, da) = (p0[1].0 - p0[0].0, p0[1].2 - p0[0].2);
        assert!((-dx / da * 360.0 - 3.0).abs() < 1e-9);
        // the second start half a turn round from the first at the same X
        assert!(((p0[0].2 - p1[0].2) - 180.0).abs() < 1e-9 && (p0[0].0 - p1[0].0).abs() < 1e-12);
        // bad ones said
        let mut b = Builder::new();
        assert!(
            rotary_thread(&mut b, 60.0, 0.3, 15.0, 6.0, &o, ThreadEnds::default())
                .unwrap_err()
                .contains("too small")
        );
        let deep = op(serde_json::json!({"thread_depth": 6.0}));
        assert!(
            rotary_thread(&mut b, 60.0, 30.0, 15.0, 6.0, &deep, ThreadEnds::default())
                .unwrap_err()
                .contains("through")
        );
    }
}
