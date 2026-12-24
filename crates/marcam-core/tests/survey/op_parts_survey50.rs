//! (survey item 50: a G-code operation) on the op test part `op_block`: after the facing, its
//! flat-floor pocket and its cut-out (both the 3.175 mm cutter), a stop to check the pocket
//! between them. Before: two programs (the stop by hand between them). After: one, a custom
//! operation posted verbatim with the line alone, `M0 (check the pocket)`, between the pocket
//! and the cut-out. Both clean; the stop once, after the pocket's last cut and before the
//! cut-out's first; one start and tool change fewer, quicker.

use crate::op_parts;

use serde_json::json;

#[test]
fn op_block_stop_between_the_pocket_and_the_cut_out() {
    let p = op_parts::project("op_block");
    // before: the facing and the pocket, then the cut-out, two programs
    let mut before = op_parts::only(&p, "setup1", &["op1", "op3", "op17"], &[]);
    before["setups"][0]["outputs"] = json!([
        { "name": "a", "title": "the pocket (then stop by hand)", "operations": ["op1", "op3"] },
        { "name": "b", "title": "the cut-out", "operations": ["op17"] },
    ]);
    let b = op_parts::run(&before);
    op_parts::assert_clean(&b, "before", 0.01);
    // after: the stop between them, one program
    let stop = json!({ "id": "survey50", "name": "Stop to check the pocket", "type": "custom",
        "tool": 3, "gcode": "M0 (check the pocket)", "verbatim": true, "feed": 300.0,
        "plunge_feed": 60.0 });
    let mut cut = op_parts::op(&p, "setup1", "op17");
    cut["id"] = json!("survey50_cut");
    let a = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op3"], &[stop, cut]));
    op_parts::assert_clean(&a, "after", 0.01);
    eprintln!(
        "before: {} programs, {:.0} s, {} lines; after: {} program, {:.0} s, {} lines",
        b.nc.len(),
        b.secs,
        b.lines,
        a.nc.len(),
        a.secs,
        a.lines
    );
    assert_eq!((b.nc.len(), a.nc.len()), (2, 1));
    let lines: Vec<&str> = a.nc[0].lines().collect();
    let stops: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].starts_with("M0"))
        .collect();
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert_eq!(lines[stops[0]], "M0 (check the pocket)");
    // the pocket's cutting before it, the cut-out's after it (at the cut-out's depth, Z-10.7)
    let cut_at = |l: &str| l.starts_with("G1") || l.starts_with("G2") || l.starts_with("G3");
    assert!(lines[..stops[0]].iter().any(|l| cut_at(l)));
    assert!(lines[stops[0]..]
        .iter()
        .any(|l| cut_at(l) && l.contains("Z-10.700")));
    assert!(!lines[..stops[0]].iter().any(|l| l.contains("Z-10.700")));
    assert!(a.secs < b.secs, "{} against {}", a.secs, b.secs);
    // (12-12: before 1851 s in two programs, after 1789 s in one; a change of more than a fifth
    // is looked at)
    assert!((1430.0..2150.0).contains(&a.secs), "{}", a.secs);
}
