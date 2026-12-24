//! Contour walls (survey item 28; tests/vise/contour_walls.rs is the picked walls'): ramps down along
//! the contour (or with Spiral, a lap a level; with both, the ramp), passes side by side, a
//! finishing pass at the full depth, a spring pass, an overlap at the start, ramped tabs, an
//! open path. Each against the contour as it was, on a vise: the part (inside the outline) left
//! the same, the wall reached, the NC clean, no rapid through the stock.

use marcam::job::Job;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::toolpath::Move;
use marcam::{cutter_for, limits_for, plan, post, verify_gcode};
use serde_json::{json, Value};

const MACHINE: &str = "makera-z1-4axis";
const OUTLINE: [[f64; 2]; 4] = [[10.0, 10.0], [50.0, 10.0], [50.0, 30.0], [10.0, 30.0]];

fn job(op: &Value) -> Job {
    let mut op = op.clone();
    op["id"] = json!("op1");
    let doc = json!({
        "schema_version": "0.2", "name": "walls",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0}],
        "setups": [{"id": "s", "name": "s", "machine": MACHINE,
                    "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [60.0, 40.0, 0.0]},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000, "operations": [op],
                    "outputs": [{"name": "out", "title": "out", "operations": ["op1"]}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

struct Run {
    secs: f64,
    /// Straight-down feed moves (plunges) below the top.
    plunges: usize,
    hm: Heightmap3,
}

fn run(op: &Value) -> Run {
    let job = job(op);
    let tps = plan(&job).unwrap();
    let m = marcam::profiles::builtin_machine(MACHINE).unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m);
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(st.rapid_hits.is_empty(), "a rapid through the stock");
    let mut plunges = 0;
    let mut at: Option<[f64; 3]> = None;
    for mv in &tps[0].moves {
        match mv {
            Move::Line3 { x, y, z, .. } => {
                if let Some(p) = at {
                    if (p[0] - x).abs() < 1e-9
                        && (p[1] - y).abs() < 1e-9
                        && *z < p[2] - 1e-9
                        && *z < -0.01
                    {
                        plunges += 1;
                    }
                }
                at = Some([*x, *y, *z]);
            }
            Move::Rapid3 { x, y, z } => {
                let p = at.unwrap_or([0.0; 3]);
                at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
            }
            _ => {}
        }
    }
    Run {
        secs: t.estimate.total_s,
        plunges,
        hm,
    }
}

fn base() -> Value {
    json!({"type": "contour", "tool": 1, "path": OUTLINE, "side": "outside", "depth": 4.0,
           "step_down": 1.0, "feed": 800.0, "plunge_feed": 60.0})
}

fn with(extra: Value) -> Value {
    let mut o = base();
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}

fn z_at(hm: &Heightmap3, x: f64, y: f64) -> f64 {
    let i = ((x - hm.x0) / hm.cell) as usize;
    let j = ((y - hm.y0) / hm.cell) as usize;
    hm.z[j * hm.nx + i]
}

/// The part inside the outline as it was (to 0.05 mm in from it) and the wall reached: cut to
/// the bottom just outside it (0.05 mm), all round.
fn same_part(old: &Heightmap3, new: &Heightmap3) {
    same_inside(old, new);
    wall_reached(new);
}

fn same_inside(old: &Heightmap3, new: &Heightmap3) {
    for j in 0..new.ny {
        for i in 0..new.nx {
            let (x, y) = (
                new.x0 + (i as f64 + 0.5) * new.cell,
                new.y0 + (j as f64 + 0.5) * new.cell,
            );
            let inside = (x - 30.0).abs() < 20.0 - 0.05 && (y - 20.0).abs() < 10.0 - 0.05;
            if inside {
                assert!(
                    (new.z[j * new.nx + i] - old.z[j * old.nx + i]).abs() < 1e-6,
                    "into the part at {x} {y}"
                );
            }
        }
    }
}

fn wall_reached(new: &Heightmap3) {
    let mut wall_low = 0usize;
    for k in 0..40 {
        let x = 10.5 + k as f64;
        for y in [9.9, 30.1] {
            if z_at(new, x, y) > -3.99 {
                wall_low += 1;
            }
        }
    }
    assert_eq!(wall_low, 0, "the wall not reached");
}

#[test]
fn ramped_down_along_the_contour_never_plunges() {
    let old = run(&base());
    let new = run(&with(json!({"ramp": 3.0})));
    eprintln!(
        "ramp: plunges {} -> {}, {:.0} s -> {:.0} s",
        old.plunges, new.plunges, old.secs, new.secs
    );
    assert!(old.plunges >= 4);
    assert_eq!(new.plunges, 0);
    same_part(&old.hm, &new.hm);
}

/// Ramp and Spiral both set: the ramp wins (Mar, 2026-12-15), the same moves as the ramp alone.
#[test]
fn ramp_wins_over_spiral() {
    let a = plan(&job(&with(json!({"ramp": 3.0, "lead_overlap": 1.0})))).unwrap();
    let b = plan(&job(&with(
        json!({"ramp": 3.0, "spiral": true, "lead_overlap": 1.0}),
    )))
    .unwrap();
    assert_eq!(a[0].moves, b[0].moves);
    let c = plan(&job(&with(json!({"spiral": true, "lead_overlap": 1.0})))).unwrap();
    assert_ne!(a[0].moves, c[0].moves);
}

/// Slot feed (survey item 48) with the walls' settings: the first pass at each level (cut full
/// width) at its share of the feed, the pass inside it at the feed.
#[test]
fn slot_feed_on_the_first_pass_with_the_walls_settings() {
    let tps = plan(&job(&with(
        json!({"xy_passes": 2, "xy_stepover": 1.2, "slot_feed": 0.6}),
    )))
    .unwrap();
    let mut feeds: Vec<f64> = tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { feed, .. } => Some(*feed),
            _ => None,
        })
        .filter(|f| *f > 100.0)
        .collect();
    feeds.sort_by(f64::total_cmp);
    feeds.dedup();
    assert_eq!(feeds, vec![480.0, 800.0], "{feeds:?}");
}

/// Round corners (survey item 26) with the walls' settings: the passes go round them on arcs too.
#[test]
fn round_corners_with_the_walls_settings() {
    let sharp = plan(&job(&with(json!({"xy_passes": 2, "xy_stepover": 1.2})))).unwrap();
    let round = plan(&job(&with(
        json!({"xy_passes": 2, "xy_stepover": 1.2, "corners": "round"}),
    )))
    .unwrap();
    assert_ne!(sharp[0].moves, round[0].moves);
    let r = run(&with(
        json!({"xy_passes": 2, "xy_stepover": 1.2, "corners": "round"}),
    ));
    assert_eq!(
        r.plunges,
        run(&with(json!({"xy_passes": 2, "xy_stepover": 1.2}))).plunges
    );
}

#[test]
fn spiral_down_along_the_contour_never_plunges() {
    // (main's Spiral with the item's settings: down along the contour a lap a level; 28's own
    // Ramp was left out for it, Mar 2026-12-15)
    let old = run(&base());
    let new = run(&with(json!({"spiral": true, "lead_overlap": 1.0})));
    eprintln!(
        "spiral: plunges {} -> {}, {:.0} s -> {:.0} s",
        old.plunges, new.plunges, old.secs, new.secs
    );
    assert!(old.plunges >= 4);
    assert_eq!(new.plunges, 0);
    same_part(&old.hm, &new.hm);
}

#[test]
fn passes_side_by_side_widen_the_slot_from_the_waste_side() {
    let old = run(&base());
    let new = run(&with(json!({"xy_passes": 3, "xy_stepover": 1.2})));
    // (2.4 mm further out: cut at 3 mm off the outline; the single pass reaches 3.175)
    eprintln!(
        "xy passes: {:.0} s -> {:.0} s; at 4.5 mm out {} -> {}",
        old.secs,
        new.secs,
        z_at(&old.hm, 30.0, 5.5),
        z_at(&new.hm, 30.0, 5.5)
    );
    assert!(z_at(&old.hm, 30.0, 5.5) > -0.01 && z_at(&new.hm, 30.0, 5.5) < -3.99);
    same_part(&old.hm, &new.hm);
}

#[test]
fn a_finishing_pass_at_the_full_depth_and_a_spring_pass() {
    let old = run(&base());
    let new = run(&with(json!({"finish_pass": 0.3, "spring_pass": true})));
    eprintln!("finishing + spring: {:.0} s -> {:.0} s", old.secs, new.secs);
    same_part(&old.hm, &new.hm);
}

#[test]
fn overlap_and_leads() {
    let old = run(&with(json!({"lead_in": 1.6, "lead_out": 1.6})));
    let new = run(&with(
        json!({"lead_in": 1.6, "lead_out": 1.6, "lead_overlap": 2.0}),
    ));
    same_part(&old.hm, &new.hm);
}

#[test]
fn ramped_tabs_are_wider_at_the_foot_and_as_high() {
    let old = run(&with(
        json!({"tabs": 4, "tab_width": 3.0, "tab_height": 1.0}),
    ));
    let new = run(&with(
        json!({"tabs": 4, "tab_width": 3.0, "tab_height": 1.0, "tab_ramp": 30.0}),
    ));
    // the material left outside the part (the tabs), and the tabs' top
    let left = |hm: &Heightmap3| {
        let mut v = 0.0;
        let mut top = f64::NEG_INFINITY;
        for j in 0..hm.ny {
            for i in 0..hm.nx {
                let (x, y) = (
                    hm.x0 + (i as f64 + 0.5) * hm.cell,
                    hm.y0 + (j as f64 + 0.5) * hm.cell,
                );
                let near = (x - 30.0).abs() < 20.0 + 3.0 && (y - 20.0).abs() < 10.0 + 3.0;
                let inside = (x - 30.0).abs() < 20.0 + 0.1 && (y - 20.0).abs() < 10.0 + 0.1;
                let z = hm.z[j * hm.nx + i];
                if near && !inside && z > -3.99 && z < -0.01 {
                    v += (z + 4.0) * hm.cell * hm.cell;
                    top = top.max(z);
                }
            }
        }
        (v, top)
    };
    let (vo, to) = left(&old.hm);
    let (vn, tn) = left(&new.hm);
    eprintln!("tabs: {vo:.1} mm3 (top {to:.2}) -> {vn:.1} mm3 (top {tn:.2})");
    assert!(vn > 1.3 * vo && (tn - to).abs() < 0.05);
    same_inside(&old.hm, &new.hm);
}

#[test]
fn an_open_path_traced_back_and_forth() {
    let r = run(
        &json!({"type": "contour", "tool": 1, "path": [[10.0, 20.0], [30.0, 25.0], [50.0, 20.0]],
                        "side": "on", "open": true, "depth": 2.0, "step_down": 0.5, "ramp": 5.0,
                        "feed": 800.0, "plunge_feed": 60.0}),
    );
    assert!(z_at(&r.hm, 20.0, 22.5) < -1.99 && z_at(&r.hm, 40.0, 22.5) < -1.99);
    // (not closed: nothing cut back from the end to the start)
    assert!(z_at(&r.hm, 30.0, 20.0) > -0.01);
    assert_eq!(r.plunges, 0);
}

/// None of the settings: the contour as it was.
#[test]
fn none_set_is_as_it_was() {
    let a = plan(&job(&base())).unwrap();
    let b = plan(&job(&with(
        json!({"ramp": 0.0, "xy_passes": 1, "finish_pass": 0.0}),
    )))
    .unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}
