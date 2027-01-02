//! 3D roughing's rapids never go through stock: the dome grid (a vise block with 4 x 3 half
//! domes of radius 5 in a pocket) roughed every way, and each rapid checked against the stock
//! as the moves before it left it.

use marcam::{load_mesh, plan_with_mesh, Job, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

const FLOOR: f64 = -6.0;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dome_grid")
}

/// The dome grid's job with its roughing's fields set by `set`.
fn job(set: Value) -> Job {
    let mut op = json!({"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
        "stepover": 1.2, "sample": 0.3, "step_down": 1.0, "floor": FLOOR, "leave_z": 0.2, "leave_xy": 0.2,
        "pattern": "zigzag", "direction": "climb", "feed": 600.0, "plunge_feed": 60.0});
    for (k, v) in set.as_object().unwrap() {
        op[k] = v.clone();
    }
    let project = json!({
        "schema_version": "0.2", "name": "dome_grid",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "ballnose_dome_grid.stl"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15},
            {"number": 2, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 15},
        ],
        "setups": [{
            "id": "vise", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-39.0, -32.0, -11.0], "max": [39.0, 32.0, 0.0]},
            "clearance": 5.0, "holding": {"kind": "vise", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000, "operations": [op],
            "outputs": [{"name": "dome", "title": "dome", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&d).ok())
            .unwrap();
    jobs.remove(0).1
}

/// The rapids through stock, each (move, where it ends), in a simulation of `cell` mm
/// cells, the moves taken `step` mm at a time (0.1: coarse enough to leave, beside a steep move,
/// stock the tool takes).
fn rapid_hits(job: &Job, cell: f64, step: f64) -> (Vec<String>, usize) {
    let mesh = load_mesh(job, &dir()).unwrap();
    let tps = plan_with_mesh(job, mesh.as_ref()).unwrap();
    let cutters = |t: u32| {
        job.tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    let mut hm = marcam::sim3::Heightmap3::new(&job.stock_box.unwrap(), cell);
    let mut out = Vec::new();
    let mut moves = 0;
    for tp in &tps {
        moves += tp.moves.len();
        for i in hm.cut(tp, &cutters, step) {
            let Move::Rapid3 { x, y, z } = tp.moves[i] else {
                unreachable!()
            };
            out.push(format!(
                "move {i}: {x:?} {y:?} {z:?} after {:?}",
                tp.moves[i.saturating_sub(1)]
            ));
        }
    }
    (out, moves)
}

#[test]
fn roughing_the_dome_grid_makes_no_rapid_through_stock() {
    let mut bad = Vec::new();
    for set in [
        json!({}),
        json!({"pattern": "one_way"}),
        json!({"pattern": "one_way", "direction": "conventional"}),
        json!({"angle": 30.0}),
        json!({"angle": 90.0}),
        json!({"leave_xy": 0.0, "leave_z": 0.0}),
        json!({"sample": 1.0}),
        json!({"step_down": 0.6}),
        json!({"step_down": 2.0}),
        json!({"pattern": "adaptive"}),
        json!({"tool": 2}),
        json!({"lead_in": 0.5}),
        json!({"rest": true}),
    ] {
        let (hits, moves) = rapid_hits(&job(set.clone()), 0.15, 0.1);
        println!("{set}: {} rapids through stock, {moves} moves", hits.len());
        if !hits.is_empty() {
            bad.push(format!(
                "{set}: {} {:?}",
                hits.len(),
                &hits[..hits.len().min(3)]
            ));
        }
    }
    assert!(bad.is_empty(), "rapids through stock:\n{}", bad.join("\n"));
}

/// (Slow: many settings, a finer simulation. `cargo test --release -- --ignored`.)
#[test]
#[ignore]
fn roughing_sweep() {
    let mut bad = Vec::new();
    for angle in [0.0, 17.0, 90.0] {
        for sample in [0.3, 0.7, 1.5] {
            for step_down in [0.5, 1.0] {
                for (tool, pattern) in [(1, "zigzag"), (2, "zigzag"), (1, "one_way")] {
                    let set = json!({"angle": angle, "sample": sample, "step_down": step_down,
                        "tool": tool, "pattern": pattern, "stepover": 0.9});
                    let (hits, _) = rapid_hits(&job(set.clone()), 0.1, 0.02);
                    if !hits.is_empty() {
                        bad.push(format!("{set}: {} {:?}", hits.len(), hits[0]));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} of 54:
{}",
        bad.len(),
        bad.join(
            "
"
        )
    );
}

/// (Mar's finish test plate: 8641 "rapid X/A move ... below safe radius" in its file) a rest
/// roughing after a roughing with a bigger tool crosses over what is left below the safe height
/// at the air feed, not as rapids: its G-code checks clean, and still no rapid goes through stock.
#[test]
fn rest_roughing_crosses_what_is_left_without_low_rapids() {
    let mut j = job(json!({}));
    let mut rest = j.programs[0].operations[0].clone();
    if let marcam::job::Operation::Rough3d(r) = &mut rest {
        r.tool = 2;
        r.rest = true;
        r.stepover = 0.8;
    }
    j.programs[0].operations.push(rest);
    let mesh = load_mesh(&j, &dir()).unwrap();
    let tps = plan_with_mesh(&j, mesh.as_ref()).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let low: Vec<String> = tps
        .iter()
        .flat_map(|tp| {
            marcam::verify_gcode(
                &marcam::post(tp, &profile.post),
                &marcam::limits_for(tp, &profile.post),
            )
        })
        .filter(|i| matches!(i.kind, marcam::verify::IssueKind::LowRapid { .. }))
        .map(|i| i.to_string())
        .collect();
    assert!(
        low.is_empty(),
        "{} low rapids: {:?}",
        low.len(),
        &low[..low.len().min(3)]
    );
    let (hits, _) = rapid_hits(&j, 0.15, 0.1);
    assert!(
        hits.is_empty(),
        "rapids through stock: {:?}",
        &hits[..hits.len().min(3)]
    );
}

/// (Machine safety) a rest roughing cuts only what the roughing before it left: an NC export of it
/// with that roughing in no export up to it would go through the whole block, so it is refused.
#[test]
fn an_export_of_a_rest_roughing_needs_the_roughing_before_it() {
    let needs = |rest: bool, rough_first: bool, pattern: &str| {
        let mut j = job(json!({}));
        let mut second = j.programs[0].operations[0].clone();
        if let marcam::job::Operation::Rough3d(r) = &mut second {
            r.tool = 2;
            r.rest = rest;
            r.stepover = 0.8;
            r.pattern = pattern.into();
        }
        if rough_first {
            j.programs[0].operations.push(second);
        } else {
            j.programs[0].operations = vec![second];
        }
        let mesh = load_mesh(&j, &dir()).unwrap();
        let tps = plan_with_mesh(&j, mesh.as_ref()).unwrap();
        move |picked: &[u32], before: &[u32]| {
            marcam::export::left_out(&tps, &|k| picked.contains(&k), &|k| before.contains(&k))
        }
    };
    for pattern in ["zigzag", "adaptive"] {
        assert_eq!(
            needs(true, true, pattern)(&[1], &[]),
            vec![(1, vec![0])],
            "{pattern}"
        );
        assert!(
            needs(false, true, pattern)(&[1], &[]).is_empty(),
            "{pattern}"
        );
    }
    let rest = needs(true, true, "zigzag");
    // the roughing in an export before it, or in the same one: written; and the roughing alone
    assert!(rest(&[1], &[0]).is_empty());
    assert!(rest(&[0, 1], &[]).is_empty());
    assert!(rest(&[0], &[]).is_empty());
    // with nothing cut before it: it takes the block as it comes
    assert!(needs(true, false, "zigzag")(&[0], &[]).is_empty());
}
