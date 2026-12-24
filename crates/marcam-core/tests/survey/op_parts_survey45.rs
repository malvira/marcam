//! (survey item 45: descents fed by the stock, `descents: stock`) on the op test part
//! `op_impeller`: its wall finishing (op4, waterlines with the 2 mm ball) after its roughing
//! (op1), X -11.5..-1 (all its levels), its descents at the plunge feed (the default) and fed by the stock. Both plan clean;
//! the same moves (the G-code with its feeds and comments left out), the descents in the stock's
//! film marked and fed at the cutting feed, the program quicker.

use crate::op_parts;

use serde_json::json;

/// The G-code's moves without their feeds and comments.
fn places(nc: &[String]) -> Vec<String> {
    nc.iter()
        .flat_map(|g| g.lines())
        .filter(|l| !l.starts_with('(') && !l.starts_with(';'))
        .map(|l| {
            l.split_whitespace()
                .filter(|w| !w.starts_with('F'))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn op_impeller_wall_descents_by_the_stock() {
    let p = op_parts::project("op_impeller");
    let wall = |descents: &str| {
        let mut w = op_parts::op(&p, "setup1", "op4");
        w["id"] = json!("survey45");
        w["x_range"] = json!([-11.5, -1.0]);
        w["descents"] = json!(descents);
        op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[w]))
    };
    let before = wall("plunge");
    let after = wall("stock");
    let marked = |r: &op_parts::Run| {
        r.nc.iter()
            .map(|g| g.matches(marcam::verify::SOFT_BEGIN).count())
            .sum::<usize>()
    };
    let (mb, ma) = (marked(&before), marked(&after));
    eprintln!(
        "plunge: {} lines, {:.0} s, {mb} marked runs, gouge {:.4}\n\
         stock:  {} lines, {:.0} s, {ma} marked runs, gouge {:.4}",
        before.lines, before.secs, before.gouge, after.lines, after.secs, after.gouge
    );
    op_parts::assert_clean(&before, "plunge", 0.01);
    op_parts::assert_clean(&after, "stock", 0.01);
    let (pb, pa) = (places(&before.nc), places(&after.nc));
    assert_eq!(pb.len(), pa.len());
    let differ = pb.iter().zip(&pa).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} moves differ");
    assert_eq!(mb, 0);
    assert!(ma > 0);
    // (12-12, with the roughing: 2,735 s to 2,552 s, 41 marked runs; 12-14, main's later rotary
    // wall and roughing changes: 2,899 s to 2,649 s, 45 marked runs, 250 s saved)
    let saved = before.secs - after.secs;
    assert!((146.0..300.0).contains(&saved), "{saved:.0} s saved");
    assert!((33..50).contains(&ma), "{ma} marked runs");
    assert!(
        (2040.0..3060.0).contains(&after.secs),
        "{:.0} s",
        after.secs
    );
}
