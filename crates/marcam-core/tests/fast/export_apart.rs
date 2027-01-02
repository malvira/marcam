//! An NC export without an earlier cut (`export::left_out_of`): written only where the operation never
//! comes near what that cut took. (2027-01-02, machine safety) Each pair here that is let through is run
//! on the block with the earlier cut left standing: the same material taken, no rapid in it, and the
//! shank and holder clear as with it made. And a drill well away is let through.

use marcam::{Job, Move, Toolpath};
use serde_json::{json, Value};

/// A 100 x 60 x 20 block: `first`, a pocket near X20 Y20, then `last`, planned on what they left.
fn job(first: Value, last: Value) -> Job {
    let ops = json!([first, {"id": "mid", "type": "pocket", "tool": 1, "rect": [10.0, 10.0, 30.0, 30.0], "depth": 4.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0}, last]);
    let p = json!({
        "schema_version": "0.2", "name": "apart", "models": [],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 6, "stickout": 9},
            {"number": 2, "description": "6 flat", "kind": "flat", "diameter": 6, "flute_length": 25},
        ],
        "setups": [{
            "id": "vise", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [0.0, 0.0, -20.0], "max": [100.0, 60.0, 0.0]},
            "clearance": 5.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000, "operations": ops,
            "outputs": [{"name": "a", "title": "a", "operations": ["first", "mid", "last"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&p.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

fn pocket(id: &str, tool: u32, [x, y, w, h]: [f64; 4], depth: f64) -> Value {
    json!({"id": id, "type": "pocket", "tool": tool, "rect": [x, y, x + w, y + h], "depth": depth, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0})
}

fn left(job: &Job, tps: &[Toolpath]) -> Vec<(u32, Vec<u32>)> {
    marcam::export::left_out_of(job, tps, &|k| k == 1 || k == 2, &|_| false)
}

/// `tps` with the first operation's cuts not made.
fn without_first(tps: &[Toolpath]) -> Vec<Toolpath> {
    let mut out = tps.to_vec();
    let m = &mut out[0].moves;
    let at = |id: u32, m: &[Move]| {
        m.iter()
            .position(|m| matches!(m, Move::Operation { id: i, .. } if *i == id))
            .unwrap()
    };
    let (a, b) = (at(0, m), at(1, m));
    // (its tool stays in hand where it is)
    let kept: Vec<Move> = m[a..b]
        .iter()
        .filter(|m| !matches!(m, Move::Line3 { .. } | Move::Rapid3 { .. }))
        .cloned()
        .collect();
    m.splice(a..b, kept);
    out
}

/// What the last operation takes (mm3), and how deep its rapids go into the block.
fn run(job: &Job, tps: &[Toolpath]) -> (f64, f64) {
    let cell = 0.25;
    let mut hm = marcam::sim3::Heightmap3::new(&job.stock_box.unwrap(), cell);
    let (mut took, mut rapid) = (0.0, 0.0f64);
    for s in marcam::sim3::segments_of3(&tps[0].moves, 0) {
        let t = s.tool.unwrap();
        let c = marcam::cutter_for(t, job.tool(t).unwrap().shape).unwrap();
        let sum = |h: &marcam::sim3::Heightmap3| h.z.iter().sum::<f64>();
        let before = (s.op == 3).then(|| hm.z.clone());
        marcam::sim3::apply_segment3(&mut hm, &s, Some(&c), 0.1);
        if let Some(b) = before {
            took += (b.iter().sum::<f64>() - sum(&hm)) * cell * cell;
            if s.rapid {
                let deep = b.iter().zip(&hm.z).map(|(&a, &z)| a - z);
                rapid = rapid.max(deep.fold(0.0, f64::max));
            }
        }
    }
    (took, rapid)
}

#[test]
fn what_is_let_through_meets_nothing_the_cut_left_out_would_have_taken() {
    let (mut let_through, mut kept) = (0, 0);
    // (by turns everywhere on the block, shallow and deep, a pocket or a drill, the last one deep
    // enough for its shank and its holder to be below the block's top, or not)
    for k in 0..60u32 {
        let r =
            |a: u32, lo: f64, hi: f64| lo + (hi - lo) * f64::from((k * a + 7 * a) % 101) / 100.0;
        let (x, y) = (r(37, 5.0, 85.0), r(59, 5.0, 45.0));
        let first = if k % 3 == 0 {
            json!({"id": "first", "type": "drill", "tool": 2, "points": [[x, y]], "depth": r(23, 1.0, 12.0), "peck": 2.0, "retract": 1.0, "feed": 100.0})
        } else {
            pocket("first", 1 + k % 2, [x, y, 10.0, 10.0], r(23, 1.0, 5.0))
        };
        let last = pocket(
            "last",
            1,
            [r(71, 2.0, 70.0), r(83, 2.0, 40.0), 14.0, 14.0],
            [3.0, 8.0, 12.0][(k % 5).min(2) as usize],
        );
        let job = job(first, last);
        let Ok(tps) = marcam::plan(&job) else {
            continue;
        };
        if !left(&job, &tps).is_empty() {
            kept += 1;
            continue;
        }
        let_through += 1;
        let bare = without_first(&tps);
        let (with, without) = (run(&job, &tps), run(&job, &bare));
        assert!(
            (with.0 - without.0).abs() < 1e-3 && (with.1 - without.1).abs() < 1e-6,
            "{k}: takes {} mm3 (rapids {} deep), with the first cut left out {} ({})",
            with.0,
            with.1,
            without.0,
            without.1
        );
        let machine = marcam::profiles::builtin_machine("makera-carvera-4axis")
            .unwrap()
            .post;
        let hits = |t: &[Toolpath]| {
            let r = marcam::collision_check(&job, t, &machine).unwrap();
            format!("{:?}", r.iter().map(|r| r.count).collect::<Vec<_>>())
        };
        // (the pocket between them may itself meet what the first would have taken: counted in both only
        // where it does not)
        if marcam::export::left_out_of(&job, &tps, &|k| k == 1, &|_| false).is_empty() {
            assert_eq!(hits(&bare), hits(&tps), "{k}: the shank and holder");
        }
    }
    eprintln!("let through {let_through}, refused {kept}");
    assert!(let_through >= 10 && kept >= 10, "{let_through} {kept}");
}

#[test]
fn a_drill_well_away_does_not_stop_a_rest_cut() {
    let drill = |x: f64| json!({"id": "first", "type": "drill", "tool": 2, "points": [[x, 50.0]], "depth": 8.0, "peck": 2.0, "retract": 1.0, "feed": 100.0});
    let last = pocket("last", 1, [12.0, 12.0, 14.0, 14.0], 6.0);
    let far = job(drill(90.0), last.clone());
    let tps = marcam::plan(&far).unwrap();
    // (as it was: any earlier cut in no export)
    assert!(!marcam::export::left_out(&tps, &|k| k > 0, &|_| false).is_empty());
    assert!(left(&far, &tps).is_empty());
    // the pocket it deepens is needed as before; and a drill in its way
    let need = marcam::export::left_out_of(&far, &tps, &|k| k == 2, &|_| false);
    assert_eq!(need, vec![(2, vec![1])]);
    let mut near = drill(20.0);
    near["points"] = json!([[20.0, 20.0]]);
    let near = job(near, last);
    let tps = marcam::plan(&near).unwrap();
    assert!(!left(&near, &tps).is_empty());
}

#[test]
fn the_holder_counts_where_it_is_below_the_top() {
    // 6 mm between the two: the cutter is clear of what the first takes; 12 mm deep the holder (9 mm
    // over the tip, 10 mm wide each side) is in the block, over it
    let needs = |depth: f64| {
        let j = job(
            pocket("first", 1, [40.0, 20.0, 10.0, 10.0], 4.0),
            pocket("last", 1, [56.0, 20.0, 14.0, 14.0], depth),
        );
        let tps = marcam::plan(&j).unwrap();
        left(&j, &tps)
    };
    assert!(needs(3.0).is_empty());
    assert_eq!(needs(12.0), vec![(2, vec![0])]);
}
