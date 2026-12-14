//! (Mar) In-process stock: each 2D operation starts at the material the operations before it
//! left in its way (and a stock carried in), not at the stock's top: "face the stock to the
//! first height, then a 2D contour around the first step starts at the faced height".

use marcam::carry::carry_stock;
use marcam::job::Job;
use marcam::project::Project;
use marcam::{Move, Toolpath};
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The plate's vise setup with `ops` only (one output file), no model.
fn plate_with(ops: Value) -> Value {
    let text = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    let ids: Vec<Value> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    v["setups"][0]["operations"] = ops;
    v["setups"][0]["part"] = json!([]);
    v["setups"][0]["outputs"] = json!([{"name": "all", "title": "all", "operations": ids}]);
    v["setups"] = json!([v["setups"][0]]);
    v
}

fn jobs(v: &Value) -> Vec<(String, Job)> {
    let libs = marcam::profiles::builtin_libraries();
    let dir = root().join("examples/plate");
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&dir).ok()).unwrap()
}

/// The heights each operation's feed moves end at, by operation (in planning order).
fn zs(tps: &[Toolpath]) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::new();
    for m in tps.iter().flat_map(|t| &t.moves) {
        match m {
            Move::Operation { .. } => out.push(Vec::new()),
            Move::Line3 { z, .. } => out.last_mut().unwrap().push(*z),
            _ => {}
        }
    }
    out
}

fn top(z: &[f64]) -> f64 {
    z.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

fn circle(cx: f64, cy: f64, r: f64) -> Vec<[f64; 2]> {
    (0..72)
        .map(|k| {
            let a = k as f64 * std::f64::consts::TAU / 72.0;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

fn face(id: &str, depth: f64) -> Value {
    json!({"id": id, "type": "face", "tool": 1, "depth": depth, "step_down": 0.5, "stepover": 0.6, "feed": 300.0, "plunge_feed": 60.0})
}

fn contour(id: &str, r: f64, depth: f64) -> Value {
    json!({"id": id, "type": "contour", "tool": 1, "path": circle(30.0, 20.0, r), "side": "outside", "depth": depth, "step_down": 1.0, "feed": 300.0, "plunge_feed": 60.0})
}

#[test]
fn a_stepped_boss_each_cut_starts_at_the_material_left() {
    // face 1 down; a contour round the first step (r 8) to -4: from the faced height, no pass
    // above it; a pocket clears round it to -4; a contour round a smaller step inside the
    // cleared area (r 6, to -7) starts at -4
    let ops = json!([
        face("f", 1.0),
        contour("c1", 8.0, 4.0),
        {"id": "p", "type": "pocket", "tool": 1, "rect": [12.0, 4.0, 48.0, 36.0], "depth": 4.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0},
        contour("c2", 6.0, 7.0),
    ]);
    let v = plate_with(ops.clone());
    let js = jobs(&v);
    let tps = marcam::plan(&js[0].1).unwrap();
    let z = zs(&tps);
    assert_eq!(z.len(), 4);
    // the facing: from the stock's top as before, to -1
    assert!((top(&z[0]) + 0.5).abs() < 1e-9, "{}", top(&z[0]));
    // the first contour: its first pass cuts from -1 (the faced height) to -2; none above
    assert!((top(&z[1]) + 2.0).abs() < 1e-9, "{:?}", z[1]);
    assert!((z[1].iter().copied().fold(0.0, f64::min) + 4.0).abs() < 1e-9);
    // the pocket: from -1 too (the faced top round the boss)
    assert!(top(&z[2]) < -1.0 + 1e-9, "{}", top(&z[2]));
    // the second contour: inside the cleared area, from -4 down: -5, -6, -7
    assert!((top(&z[3]) + 5.0).abs() < 1e-9, "{:?}", top(&z[3]));
    assert!((z[3].iter().copied().fold(0.0, f64::min) + 7.0).abs() < 1e-9);
    // off: from the stock's top, as before
    let mut off = ops.clone();
    for o in off.as_array_mut().unwrap() {
        o["in_process"] = json!(false);
    }
    let z0 = zs(&marcam::plan(&jobs(&plate_with(off))[0].1).unwrap());
    assert!((top(&z0[1]) + 1.0).abs() < 1e-9 && (top(&z0[3]) + 1.0).abs() < 1e-9);
    // (and on, the same final depths with fewer passes)
    assert!(z[3].len() < z0[3].len());
}

#[test]
fn an_operation_alone_plans_as_before() {
    // the first operation of a setup (nothing cut before it): the same moves either way
    let on = marcam::plan(&jobs(&plate_with(json!([contour("c", 8.0, 3.0)])))[0].1).unwrap();
    let mut c = contour("c", 8.0, 3.0);
    c["in_process"] = json!(false);
    let off = marcam::plan(&jobs(&plate_with(json!([c])))[0].1).unwrap();
    assert_eq!(
        serde_json::to_string(&on[0].moves).unwrap(),
        serde_json::to_string(&off[0].moves).unwrap()
    );
}

#[test]
fn a_carried_block_is_faced_from_where_it_was_left() {
    // setup 1 faces the plate 0.5 down; setup 2 takes it (not turned) and faces it to -1: one
    // pass at -1, not one at -0.5 in the air first
    let mut v = plate_with(json!([face("f1", 0.5)]));
    let mut s2 = v["setups"][0].clone();
    s2["id"] = json!("vise2");
    s2["stock"] = json!({"shape": "from_previous"});
    s2["operations"] = json!([face("f2", 1.0)]);
    s2["outputs"] = json!([{"name": "two", "title": "two", "operations": ["f2"]}]);
    v["setups"] = json!([v["setups"][0], s2]);
    let mut js = jobs(&v);
    carry_stock(&mut js, &|_| None, None).unwrap();
    let z = zs(&marcam::plan(&js[1].1).unwrap());
    assert!((top(&z[0]) + 1.0).abs() < 1e-9, "{:?}", top(&z[0]));
}

/// The block after `tps` (0.1 mm cells).
fn block(job: &Job, tps: &[Toolpath]) -> marcam::sim3::Heightmap3 {
    let sb = job.stock_box.unwrap();
    let mut hm = marcam::sim3::Heightmap3::new(&sb, 0.1);
    let cutter = |t: u32| {
        job.tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    for seg in marcam::sim3::segments3(tps) {
        let c = seg.tool.and_then(cutter);
        marcam::sim3::apply_segment3(&mut hm, &seg, c.as_ref(), 0.05);
    }
    hm
}

/// How far the last operation feeds level with its tool wholly inside `area` ([x0, y0, x1,
/// y1], the tool's radius in from it): in the air there, where the one before cleared deeper.
fn fed_inside(tps: &[Toolpath], area: [f64; 4]) -> f64 {
    let r = 3.175 / 2.0 + 0.1;
    let inside = |p: [f64; 2]| {
        p[0] > area[0] + r && p[0] < area[2] - r && p[1] > area[1] + r && p[1] < area[3] - r
    };
    let (mut at, mut len) = (None::<[f64; 3]>, 0.0);
    for m in tps.iter().flat_map(|t| &t.moves) {
        match m {
            Move::Operation { .. } => len = 0.0,
            Move::Rapid3 { x, y, z } => {
                let a = at.unwrap_or([0.0; 3]);
                at = Some([x.unwrap_or(a[0]), y.unwrap_or(a[1]), z.unwrap_or(a[2])]);
            }
            Move::Line3 { x, y, z, .. } => {
                if let Some(a) = at {
                    if (a[2] - z).abs() < 1e-9 {
                        // (sampled every 0.1 mm)
                        let l = (x - a[0]).hypot(y - a[1]);
                        let n = (l / 0.1).ceil().max(1.0) as usize;
                        for i in 0..n {
                            let t = (i as f64 + 0.5) / n as f64;
                            if inside([a[0] + (x - a[0]) * t, a[1] + (y - a[1]) * t]) {
                                len += l / n as f64;
                            }
                        }
                    }
                }
                at = Some([*x, *y, *z]);
            }
            _ => {}
        }
    }
    len
}

#[test]
fn a_facing_or_pocket_after_a_deeper_cut_leaves_out_what_it_cleared() {
    // (Mar: "it doesn't seem like 3axis facing or pocket takes previous cuts into
    // consideration and recuts them") a pocket clears [8, 8, 32, 32] to -5 first; then each of
    // these faces or pockets the plate to -3, over it: no pass in the air over that pocket, the
    // same block left as when it cut everything
    let first = json!({"id": "p0", "type": "pocket", "tool": 1, "rect": [8.0, 8.0, 32.0, 32.0], "depth": 5.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0});
    let square = json!([[
        [2.0, 2.0],
        [58.0, 2.0],
        [58.0, 38.0],
        [2.0, 38.0],
        [2.0, 2.0]
    ]]);
    let pocket = |extra: Value| {
        let mut p = json!({"id": "p1", "type": "pocket", "tool": 1, "depth": 3.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        p
    };
    let seconds = [
        ("facing", face("f", 3.0)),
        (
            "rect pocket",
            pocket(json!({"rect": [2.0, 2.0, 58.0, 38.0]})),
        ),
        ("outline pocket", pocket(json!({"paths": square}))),
        (
            "outline pocket, ramped",
            pocket(json!({"paths": square, "ramp": 3.0})),
        ),
        (
            "adaptive pocket",
            pocket(json!({"paths": square, "adaptive": true})),
        ),
    ];
    for (what, second) in seconds {
        let plan = |in_process: bool| {
            let mut s = second.clone();
            s["in_process"] = json!(in_process);
            let js = jobs(&plate_with(json!([first.clone(), s])));
            let tps = marcam::plan(&js[0].1).unwrap();
            (js[0].1.clone(), tps)
        };
        let (job, on) = plan(true);
        let (_, off) = plan(false);
        let (air_on, air_off) = (
            fed_inside(&on, [8.0, 8.0, 32.0, 32.0]),
            fed_inside(&off, [8.0, 8.0, 32.0, 32.0]),
        );
        assert!(
            air_off > 500.0,
            "{what}: {air_off:.0} mm over the pocket before"
        );
        // (each pass's way into the material from the air beside it: a sample a stretch; the
        // adaptive pocket links at depth across what is open, the cleared pocket too)
        let most = if what.starts_with("adaptive") {
            0.15
        } else {
            0.05
        };
        assert!(
            air_on < most * air_off,
            "{what}: {air_on:.0} mm fed over the cleared pocket ({air_off:.0} mm cutting all)"
        );
        // the same block left
        let (a, b) = (block(&job, &on), block(&job, &off));
        let worst =
            a.z.iter()
                .zip(&b.z)
                .map(|(p, q)| (p - q).abs())
                .fold(0.0, f64::max);
        assert!(worst < 0.01, "{what}: the block differs by {worst} mm");
    }
}

#[test]
fn a_facing_or_pocket_alone_plans_as_before() {
    // nothing cut before it: the same moves, in-process stock on or off
    for op in [
        face("f", 2.0),
        json!({"id": "p", "type": "pocket", "tool": 1, "rect": [5.0, 5.0, 40.0, 30.0], "depth": 3.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0}),
    ] {
        let mut off = op.clone();
        off["in_process"] = json!(false);
        let a = marcam::plan(&jobs(&plate_with(json!([op])))[0].1).unwrap();
        let b = marcam::plan(&jobs(&plate_with(json!([off])))[0].1).unwrap();
        assert_eq!(
            serde_json::to_string(&a[0].moves).unwrap(),
            serde_json::to_string(&b[0].moves).unwrap()
        );
    }
}

#[test]
fn an_export_without_the_cut_a_facing_skips_is_refused() {
    // (machine safety) a named NC export posts the operations as planned for the setup: the
    // facing after the pocket skips what the pocket cleared, so an export of the facing without
    // the pocket (and no export before it holding the pocket) would cut stock it took for air
    let pocket = json!({"id": "p0", "type": "pocket", "tool": 1, "rect": [8.0, 8.0, 32.0, 32.0], "depth": 5.0, "step_down": 1.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0});
    let tps = marcam::plan(&jobs(&plate_with(json!([pocket, face("f", 3.0)])))[0].1).unwrap();
    let from: Vec<(u32, Option<u32>)> = tps
        .iter()
        .flat_map(|t| &t.moves)
        .filter_map(|m| match m {
            Move::Operation {
                id, on_stock_from, ..
            } => Some((*id, *on_stock_from)),
            _ => None,
        })
        .collect();
    // the pocket cut the block as it came; the facing planned on what the pocket left
    assert_eq!(from, vec![(0, None), (1, Some(0))]);
    let left = |picked: &[u32], before: &[u32]| {
        marcam::export::left_out(&tps, &|k| picked.contains(&k), &|k| before.contains(&k))
    };
    // the facing alone: it needs the pocket
    assert_eq!(left(&[1], &[]), vec![(1, vec![0])]);
    // the pocket in an export before it, or in the same one: written
    assert!(left(&[1], &[0]).is_empty());
    assert!(left(&[0, 1], &[]).is_empty());
    // the pocket alone needs nothing
    assert!(left(&[0], &[]).is_empty());
    // the facing with nothing before it: planned on the block as it came, written alone
    let alone = marcam::plan(&jobs(&plate_with(json!([face("f", 3.0)])))[0].1).unwrap();
    assert!(marcam::export::left_out(&alone, &|_| true, &|_| false).is_empty());
    assert!(marcam::export::left_out(&alone, &|k| k == 0, &|_| false).is_empty());
}
