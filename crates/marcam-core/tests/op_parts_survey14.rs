//! (survey item 14: the A axis's top rate in the post, the machine's `max_a_rate`) on the op test
//! part `op_turned`: its rotary finish (op2, a helix round the diameters, A turning fast) and
//! its helical knurl (op3), posted for the Z1 as it is and with `max_a_rate` 3600 deg/min. Both
//! plan clean (the program as planned, verified on the Z1's own post); capped, A turns no faster
//! than 3600 deg/min on any cut and the program says the longer time; the moves are the same.
//! Each move is timed as the Z1 reads F (`linear_or_arc`, main's v6.0.10).

mod op_parts;

use marcam::{post, Machine};

/// The highest A rate (deg/min) of the program's feed moves, and their total minutes, each move
/// timed as the machine reads its F (`feed_length` in its feed mode: on the Z1 a move with A and
/// a linear part takes the larger of the two, the A arc at the tip's radius, a pure turn deg/min).
fn a_rates(g: &str, m: &Machine) -> (f64, f64) {
    let inverse = m.feed_mode == marcam::FeedMode::InverseTime;
    let mut p = [0.0f64; 4];
    let (mut top, mut mins) = (0.0f64, 0.0f64);
    for l in g.lines() {
        let mut q = p;
        let mut f = None;
        let mut g1 = false;
        for w in l.split_whitespace() {
            let (c, v) = w.split_at(1);
            let v: f64 = match v.parse() {
                Ok(v) => v,
                Err(_) => continue,
            };
            match c {
                "X" => q[0] = v,
                "Y" => q[1] = v,
                "Z" => q[2] = v,
                "A" => q[3] = v,
                "F" => f = Some(v),
                "G" if v == 1.0 => g1 = true,
                _ => {}
            }
        }
        if g1 {
            if let Some(f) = f {
                let da = (q[3] - p[3]).abs();
                let radius = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
                let len = marcam::machine::feed_length(
                    m.feed_mode,
                    m.surface_radius_pad,
                    [q[0] - p[0], q[1] - p[1], q[2] - p[2], q[3] - p[3]],
                    radius,
                );
                let t = if inverse { 1.0 / f } else { len / f };
                if t > 1e-9 {
                    mins += t;
                    if da > 0.05 {
                        top = top.max(da / t);
                    }
                }
            }
        }
        p = q;
    }
    (top, mins)
}

/// The program's moves without their feeds.
fn places(g: &str) -> Vec<String> {
    g.lines()
        .filter(|l| !l.starts_with('('))
        .map(|l| {
            l.split_whitespace()
                .filter(|w| !w.starts_with('F'))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn op_turned_a_no_faster_than_the_axis() {
    let p = op_parts::project("op_turned");
    let r = op_parts::run(&op_parts::only(&p, "setup1", &["op2", "op3"], &[]));
    op_parts::assert_clean(&r, "finish and knurl", 0.01);
    let base = Machine::makera_z1();
    let capped = Machine {
        max_a_rate: Some(3600.0),
        ..base.clone()
    };
    let (mut t0, mut t1, mut top0, mut top1) = (0.0, 0.0, 0.0f64, 0.0f64);
    for tp in &r.tps {
        let (g0, g1) = (post(tp, &base), post(tp, &capped));
        assert_eq!(places(&g0), places(&g1), "the same moves");
        let (a, m) = a_rates(&g0, &base);
        let (b, n) = a_rates(&g1, &capped);
        top0 = top0.max(a);
        top1 = top1.max(b);
        t0 += m;
        t1 += n;
    }
    eprintln!(
        "as it is: A up to {top0:.0} deg/min, {t0:.2} min of feed; capped: A up to {top1:.0} deg/min, {t1:.2} min"
    );
    // (12-12: as it is A up to 4,298 deg/min, 14.77 min of feed; capped 3,600, 15.27 min.
    // G94 F printed to whole numbers: a hair over the cap)
    assert!(top0 > 3600.0, "{top0}");
    assert!(top1 <= 3600.0 * 1.03, "{top1}");
    assert!(t1 > t0, "{t1} {t0}");
    assert!((3440.0..5160.0).contains(&top0), "{top0}");
    assert!((12.2..18.3).contains(&t1), "{t1}");
}
