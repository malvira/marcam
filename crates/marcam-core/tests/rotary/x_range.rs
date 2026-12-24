//! An operation's X range off the part or the bar is refused, saying where each is; past the
//! part's end, with bar beyond it, a finish stops at the end rather than going down its face to
//! the axis (Mar's impeller: "T2: radial depth 11.025 mm exceeds usable flute length").

use marcam::{Job, Mesh, Move, PROFILE_SEGMENTS};
use serde_json::{json, Value};

/// A hub 5 mm round from X -12 to -2 (its end faces flat discs to the axis) in a bar 11.125
/// round, 51.5 long.
fn part() -> Mesh {
    let prof = serde_json::from_value(json!({"points": [[-12.0, 5.0], [-2.0, 5.0]]})).unwrap();
    Mesh::revolve(&prof, PROFILE_SEGMENTS)
}

fn job(op: Value, flute: f64) -> Job {
    Job::from_json(
        &json!({
            "schema_version": "0.1", "name": "x_range",
            "stock": {"radius": 11.125, "length": 51.5}, "clearance": 3.0, "spindle_rpm": 12000,
            "part": {"mesh": {"file": "part.stl"}},
            "tools": [{"number": 2, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": flute}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]
        })
        .to_string(),
    )
    .unwrap()
}

fn parallel(x: [f64; 2]) -> Value {
    json!({"type": "rotary_parallel", "tool": 2, "pattern": "circular", "x_range": x,
        "stepover_mm": 0.5, "sample_mm": 0.25, "sample_deg": 10.0, "leave_radial": 0.1,
        "leave_axial": 0.1, "min_radius": 0.0, "clean_walls": true, "feed": 375.0,
        "plunge_feed": 60.0})
}

fn flowline(x: [f64; 2]) -> Value {
    json!({"type": "rotary_flowline", "tool": 2, "x_range": x, "stepover_mm": 0.5,
        "sample_mm": 0.25, "wall_height": 1.0, "feed": 375.0, "plunge_feed": 60.0})
}

/// The lowest the path cuts, and the X it goes to.
fn path(op: Value) -> (f64, f64, f64, Vec<String>) {
    let tps = marcam::plan_with_mesh(&job(op, 12.0), Some(&part())).unwrap();
    let (mut r_min, mut lo, mut hi) = (f64::MAX, f64::MAX, f64::MIN);
    for m in &tps[0].moves {
        if let Move::Cut { x, r, .. } = m {
            r_min = r_min.min(*r);
            lo = lo.min(*x);
            hi = hi.max(*x);
        }
    }
    (r_min, lo, hi, tps[0].notes.clone())
}

fn error(op: Value) -> String {
    marcam::plan_with_mesh(&job(op, 12.0), Some(&part()))
        .unwrap_err()
        .to_string()
}

#[test]
fn a_range_off_the_part_says_where_it_is() {
    for op in [parallel([69.6, 59.6]), flowline([59.6, 69.6])] {
        let e = error(op);
        assert!(
            e.contains("its X range 59.6 to 69.6 is off the part, at -12 to -2"),
            "{e}"
        );
        assert!(e.starts_with("op 1 rotary_"), "{e}");
        assert!(!e.contains("flute"), "{e}");
    }
    // over the bar, but behind the part
    let e = error(parallel([-20.0, -30.0]));
    assert!(
        e.contains("its X range -30 to -20 is off the part, at -12 to -2"),
        "{e}"
    );
    // a roughing one not over the bar
    let e = error(
        json!({"type": "rough3d", "tool": 2, "x_range": [59.6, 69.6],
        "y_range": [-5.0, 5.0], "stepover": 1.0, "step_down": 1.0, "sample": 0.5, "floor": 0.0,
        "feed": 300.0, "plunge_feed": 60.0}),
    );
    assert!(e.contains("its X range 59.6 to 69.6 is off the"), "{e}");
}

#[test]
fn past_the_parts_ends_the_tool_stays_out_of_the_bar() {
    for (what, op) in [
        ("parallel", parallel([0.0, -16.0])),
        ("flowline", flowline([-16.0, 0.0])),
        ("finish", {
            let mut v = parallel([0.0, -16.0]);
            v["type"] = json!("rotary_finish");
            v
        }),
    ] {
        let (r_min, lo, hi, warnings) = path(op);
        // (half the ball past each end: the ball still on its edge)
        assert!(
            lo >= -12.5 - 1e-6 && hi <= -1.5 + 1e-6,
            "{what}: X {lo} to {hi}"
        );
        assert!(r_min > 4.8, "{what}: down to r {r_min}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("past the part's end there is bar")),
            "{what}: {warnings:?}"
        );
    }
    // a range on the part as it is, and no warning
    let (r_min, lo, hi, warnings) = path(parallel([-2.0, -12.0]));
    assert!((lo + 12.0).abs() < 1e-6 && (hi + 2.0).abs() < 1e-6);
    assert!(r_min > 4.9, "{r_min}");
    assert!(
        !warnings.iter().any(|w| w.contains("X range")),
        "{warnings:?}"
    );
    // (a minimum radius keeps it out itself: the range as it is)
    let mut op = parallel([0.0, -16.0]);
    op["min_radius"] = json!(4.0);
    let (r_min, lo, ..) = path(op);
    assert!((lo + 16.0).abs() < 1e-6 && r_min >= 4.0, "{lo} {r_min}");
}

#[test]
fn flutes_too_short_for_the_cut_are_said_by_operation_with_what_clears() {
    // (no roughing before it: 6 mm into the whole bar with 4 mm of flutes)
    let j = job(parallel([-2.0, -12.0]), 4.0);
    let tps = marcam::plan_with_mesh(&j, Some(&part())).unwrap();
    let m = marcam::Machine::makera_z1();
    let r = marcam::collision_check(&j, &tps, &m).unwrap().remove(0);
    assert!(r.count > 0, "{r:?}");
    let n = &r.needs[0];
    assert_eq!(
        (n.op, n.kind.as_str(), n.tool),
        (Some(0), "rotary_parallel", 2)
    );
    let need = n.flute_length.unwrap();
    assert!((5.8..6.3).contains(&need), "{need}");
    // (with that: nothing)
    let j = job(parallel([-2.0, -12.0]), need);
    let r = marcam::collision_check(&j, &tps, &m).unwrap().remove(0);
    assert_eq!(r.count, 0, "{:?}", r.collisions.first());
}

/// What the gouge check says of `ops` planned for `planned`, checked against `real`.
fn said(ops: Vec<Value>, planned: &Mesh, real: &Mesh) -> Vec<String> {
    let mut j = job(ops[0].clone(), 12.0);
    let mut v = serde_json::to_value(&j).unwrap();
    v["programs"][0]["operations"] = json!(ops);
    v["stock"]["radius"] = json!(14.0);
    v["tools"][0]["flute_length"] = json!(30.0);
    v["tools"].as_array_mut().unwrap().push(
        json!({"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 30.0}),
    );
    j = Job::from_json(&v.to_string()).unwrap();
    let tps = marcam::plan_with_mesh(&j, Some(planned)).unwrap();
    marcam::gouge_check(&j, &tps, Some(real))
        .unwrap()
        .iter()
        .flat_map(|g| g.said())
        .collect()
}

fn parting(x: f64, side: &str) -> Value {
    json!({"type": "parting", "tool": 1, "x": x, "side": side, "stop_radius": 1.6,
        "depth_per_rev": 0.32, "feed": 180.0, "plunge_feed": 60.0})
}

#[test]
fn a_parting_into_the_part_is_said() {
    // Mar's: the part moved to X -12 to -2, its parting left at X -10: the groove from -10 to
    // -13.2, 2 mm of it the part's, down to r 1.6 where the part is 5 round
    let p = part();
    let w = said(vec![parting(-10.0, "left")], &p, &p);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].starts_with("GOUGE: op 1 parting cuts 3.4") && w[0].contains("into the part, at X -"),
        "{w:?}"
    );
    // at its back, at its front on the other side: none; on the line, half the tool is in it
    for (x, side, n) in [
        (-12.0, "left", 0),
        (-2.0, "right", 0),
        (-12.0, "right", 1),
        (-12.0, "centered", 1),
        (-12.5, "left", 0),
    ] {
        let w = said(vec![parting(x, side)], &p, &p);
        assert_eq!(w.len(), n, "X {x} {side}: {w:?}");
    }
    // a chamfer on the part's edge is meant
    let mut c = parting(-12.0, "left");
    c["chamfer"] = json!(0.5);
    assert!(said(vec![c], &p, &p).is_empty());
    // after a finish with the same plan: said of the parting, not of the finish
    let w = said(
        vec![parallel([-2.0, -12.0]), parting(-10.0, "left")],
        &p,
        &p,
    );
    assert!(w.len() == 1 && w[0].contains("op 2 parting"), "{w:?}");
}

#[test]
fn every_operation_that_follows_the_part_is_checked() {
    // planned for a hub 5 round, the part there 7 round: into it, said of each (the roughing
    // in 2 mm steps down to 6)
    let hub = |r: f64| {
        let prof = serde_json::from_value(json!({"points": [[-12.0, r], [-2.0, r]]})).unwrap();
        Mesh::revolve(&prof, PROFILE_SEGMENTS)
    };
    let (small, big) = (hub(5.0), hub(7.0));
    let mut finish = parallel([-3.0, -11.0]);
    finish["type"] = json!("rotary_finish");
    finish["leave_radial"] = json!(0.0);
    let mut par = parallel([-3.0, -11.0]);
    par["leave_radial"] = json!(0.0);
    par["leave_axial"] = json!(0.0);
    let rough = json!({"type": "rotary_rough", "tool": 1, "x_range": [-11.0, -3.0],
        "step_x": 1.5, "step_down": 2.0, "sample_mm": 0.5, "sample_deg": 10.0,
        "leave_radial": 0.0, "feed": 300.0, "plunge_feed": 60.0});
    let indexed = json!({"type": "rough3d", "tool": 1, "x_range": [-11.0, -3.0],
        "y_range": [-8.0, 8.0], "stepover": 1.25, "sample": 0.4, "step_down": 1.6, "floor": 0.0,
        "leave_z": 0.0, "leave_xy": 0.0, "pattern": "adaptive", "index_count": 4,
        "feed": 300.0, "plunge_feed": 60.0});
    for (what, op) in [
        ("rotary_parallel", finish), // (written as the retired rotary_finish)
        ("rotary_parallel", par),
        ("rotary_rough", rough),
        ("rough3d", indexed),
    ] {
        let fine = said(vec![op.clone()], &small, &small);
        assert!(fine.is_empty(), "{what}: {fine:?}");
        let w = said(vec![op], &small, &big);
        assert!(
            w.len() == 1 && w[0].contains(&format!("op 1 {what} cuts ")),
            "{what}: {w:?}"
        );
    }
    // (between fins: a channel to follow, walls to finish) against the same part 1 mm bigger
    let fins = Mesh::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/finned_hub.stl"
    )))
    .unwrap();
    let (lo, hi) = fins.bounds().unwrap();
    let at = |x: f64| x - hi[0];
    let moved = Mesh {
        triangles: fins
            .triangles
            .iter()
            .map(|t| t.map(|p| [at(p[0]), p[1], p[2]]))
            .collect(),
        faces: Vec::new(),
    };
    let grown = Mesh {
        triangles: moved
            .triangles
            .iter()
            .map(|t| t.map(|p| [p[0], p[1] * 1.15, p[2] * 1.15]))
            .collect(),
        faces: Vec::new(),
    };
    let x = [at(lo[0]) + 2.0, -2.0];
    for (what, op) in [
        ("rotary_flowline", flowline(x)),
        (
            "rotary_wall",
            json!({"type": "rotary_wall", "tool": 2, "x_range": x, "step_down": 0.5,
                "feed": 375.0, "plunge_feed": 60.0}),
        ),
    ] {
        let fine = said(vec![op.clone()], &moved, &moved);
        assert!(fine.is_empty(), "{what}: {fine:?}");
        let w = said(vec![op], &moved, &grown);
        assert!(
            w.len() == 1 && w[0].contains(&format!("op 1 {what} cuts ")),
            "{what}: {w:?}"
        );
    }
}
