//! (survey item 7: pieces cut in a short tour, `order: tour`) on the op test part `op_impeller`:
//! its rotary deburr (op5, the blades' sharp edges) in the order found (`nearest`, the default)
//! and in a tour, after the roughing (op1: on the whole bar the holder check leaves every edge).
//! Both plan clean; the same cuts, in less time, the rapids far shorter.

use crate::op_parts;

use serde_json::json;

const PRE: [&str; 1] = ["op1"];

/// The cuts (X, radius, A on the turn), sorted: the same set either way.
fn cuts(r: &op_parts::Run) -> Vec<String> {
    let mut c: Vec<String> = r
        .tps
        .iter()
        .flat_map(|t| &t.moves)
        .filter_map(|m| match m {
            marcam::Move::Cut { x, r, a, .. } => {
                Some(format!("{:.3} {:.3} {:.2}", x, r, a.rem_euclid(360.0)))
            }
            _ => None,
        })
        .collect();
    c.sort();
    c
}

fn feed_mm(r: &op_parts::Run) -> f64 {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    r.tps
        .iter()
        .map(|t| marcam::estimate::estimate_toolpath(t, &m).estimate.feed_mm)
        .sum()
}

fn rapid_s(r: &op_parts::Run) -> f64 {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    r.tps
        .iter()
        .map(|t| marcam::estimate::estimate_toolpath(t, &m).estimate.rapid_s)
        .sum()
}

#[test]
fn op_impeller_deburr_in_a_tour() {
    let p = op_parts::project("op_impeller");
    let deburr = |order: &str| {
        let mut d = op_parts::op(&p, "setup1", "op5");
        d["id"] = json!(format!("survey7_{order}"));
        d["order"] = json!(order);
        op_parts::run(&op_parts::only(&p, "setup1", &PRE, &[d]))
    };
    let before = deburr("nearest");
    let after = deburr("tour");
    let (rb, ra) = (rapid_s(&before), rapid_s(&after));
    eprintln!(
        "nearest: {} lines, {:.1} s ({rb:.1} s rapids), gouge {:.4}\n\
         tour:    {} lines, {:.1} s ({ra:.1} s rapids), gouge {:.4}",
        before.lines, before.secs, before.gouge, after.lines, after.secs, after.gouge
    );
    op_parts::assert_clean(&before, "nearest", 0.01);
    op_parts::assert_clean(&after, "tour", 0.01);
    // the same cuts: as many, the same feed length; only the ends of runs cut the other way
    // round differ (a run's first point is its plunge, not a cut)
    let (cb, ca) = (cuts(&before), cuts(&after));
    let differ = cb.iter().filter(|c| !ca.contains(c)).count();
    let (fb, fa) = (feed_mm(&before), feed_mm(&after));
    eprintln!(
        "{} cuts either way, {differ} ends differ; feed {fb:.1} mm and {fa:.1} mm",
        cb.len()
    );
    assert_eq!(cb.len(), ca.len());
    assert!(
        differ * 100 < cb.len(),
        "{differ} of {} cuts differ",
        cb.len()
    );
    assert!((fa - fb).abs() < 0.005 * fb, "feed {fa} against {fb}");
    // (12-12: rapids 57.9 s to 18.3 s, the whole 2,161.9 s to 2,122.2 s with the roughing)
    assert!(ra < 0.6 * rb, "rapids {ra:.1} s against {rb:.1} s");
    assert!(
        after.secs < before.secs,
        "{} against {}",
        after.secs,
        before.secs
    );
    assert!((14.6..22.0).contains(&ra), "rapids {ra:.1} s");
}
