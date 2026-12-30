//! A 2D contour that clears the stock beside it (Mar, 2026-12-30: "cut out a box in stock but to
//! clear the rest on the perimeter not just follow the contour"): `clear_width` and `clear_rest`,
//! simulated: what was asked is gone, the part, the other outlines picked, what stands beside them
//! and the vise's jaws are as they were.

use marcam::job::Job;
use marcam::mesh::Mesh;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::toolpath::Move;
use marcam::{cutter_for, gouge_check, jaw_check, limits_for, plan_with_mesh, post, verify_gcode};
use serde_json::{json, Value};

const MACHINE: &str = "makera-z1-4axis";
/// The stock: 80 x 60, 12 high, its top at Z0.
const W: f64 = 80.0;
const H: f64 = 60.0;
/// The box cut out of it.
const BOX: [f64; 4] = [25.0, 20.0, 55.0, 40.0];
const D: f64 = 6.0;

fn rect(r: [f64; 4]) -> Value {
    json!([[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]])
}

/// Boxes `[x0, y0, x1, y1, z0, z1]` as one mesh.
fn boxes(b: &[[f64; 6]]) -> Mesh {
    let mut t: Vec<[[f64; 3]; 3]> = Vec::new();
    for &[x0, y0, x1, y1, z0, z1] in b {
        let v = |i: usize| {
            [
                if i & 1 == 0 { x0 } else { x1 },
                if i & 2 == 0 { y0 } else { y1 },
                if i & 4 == 0 { z0 } else { z1 },
            ]
        };
        for q in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            t.push([v(q[0]), v(q[1]), v(q[2])]);
            t.push([v(q[0]), v(q[2]), v(q[3])]);
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// The box standing on a plate under the cut.
fn part() -> Vec<[f64; 6]> {
    vec![
        [0.0, 0.0, W, H, -12.0, -6.0],
        [BOX[0], BOX[1], BOX[2], BOX[3], -6.0, 0.0],
    ]
}

fn op(extra: Value) -> Value {
    let mut o = json!({"id": "op1", "type": "contour", "tool": 1, "path": rect(BOX), "side": "outside",
        "depth": 6.0, "step_down": 2.0, "feed": 800.0, "plunge_feed": 100.0});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}

fn job_of(ops: &[Value], jaws: f64) -> Job {
    let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
    let doc = json!({
        "schema_version": "0.2", "name": "clear",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "description": "flat 6", "kind": "flat", "diameter": D, "flute_length": 20.0}],
        "setups": [{"id": "s", "name": "s", "machine": MACHINE,
                    "stock": {"shape": "box", "min": [0.0, 0.0, -12.0], "max": [W, H, 0.0]},
                    "holding": {"kind": "vise", "tailstock": false, "jaws": jaws},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000, "operations": ops,
                    "outputs": [{"name": "out", "title": "out", "operations": ids}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

struct Run {
    job: Job,
    tps: Vec<marcam::Toolpath>,
    hm: Heightmap3,
    warnings: Vec<String>,
    text: String,
}

/// Planned and simulated: the NC clean, no rapid through the stock, nothing cut into the part.
fn run_ops(ops: &[Value], mesh: Option<&Mesh>, jaws: f64) -> Run {
    let job = job_of(ops, jaws);
    let tps = plan_with_mesh(&job, mesh).unwrap();
    let m = marcam::profiles::builtin_machine(MACHINE).unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.2);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.1);
    assert!(st.rapid_hits.is_empty(), "a rapid through the stock");
    if let Some(mesh) = mesh {
        for g in gouge_check(&job, &tps, Some(mesh)).unwrap() {
            assert!(g.max_depth < 0.02, "gouge {}", g.max_depth);
        }
    }
    let warnings: Vec<String> = tps[0].notes.clone();
    assert!(
        !warnings.iter().any(|w| w.contains("GOUGE")),
        "{warnings:?}"
    );
    Run {
        job,
        tps,
        hm,
        warnings,
        text,
    }
}

fn run(extra: Value, mesh: Option<&Mesh>) -> Run {
    run_ops(&[op(extra)], mesh, 0.0)
}

/// How far (x, y) is outside a rectangle (0 in it).
fn out_of(r: [f64; 4], x: f64, y: f64) -> f64 {
    let dx = (r[0] - x).max(x - r[2]).max(0.0);
    let dy = (r[1] - y).max(y - r[3]).max(0.0);
    dx.hypot(dy)
}

/// Every cell: `want` gives the height it is to be at (None: not looked at).
fn check(r: &Run, want: impl Fn(f64, f64) -> Option<f64>) {
    let (mut bad, mut first) = (0, None);
    for j in 0..r.hm.ny {
        for i in 0..r.hm.nx {
            let (x, y) = r.hm.centre(i, j);
            let z = r.hm.z[j * r.hm.nx + i];
            if let Some(w) = want(x, y) {
                if (z - w).abs() > 0.011 {
                    bad += 1;
                    first.get_or_insert((x, y, z, w));
                }
            }
        }
    }
    assert_eq!(bad, 0, "cells wrong, the first (x, y, z, wanted) {first:?}");
}

fn cut_moves(r: &Run) -> Vec<[f64; 3]> {
    r.tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
            _ => None,
        })
        .collect()
}

#[test]
fn off_it_is_the_contour_as_it_was() {
    let m = boxes(&part());
    let a = run(json!({}), Some(&m));
    let b = run(json!({"clear_width": 0.0, "clear_rest": false}), Some(&m));
    assert_eq!(a.text, b.text);
    // (and the slot alone, its sharp corners a little further out: the rest still stands)
    check(&a, |x, y| {
        (out_of(BOX, x, y) > 1.21 * D + 0.2).then_some(0.0)
    });
}

#[test]
fn clear_the_rest_leaves_the_box_standing_alone() {
    let m = boxes(&part());
    let extras = [
        json!({"clear_rest": true}),
        json!({"clear_rest": true, "direction": "conventional"}),
        json!({"clear_rest": true, "spiral": true}),
        json!({"clear_rest": true, "lead_in": 3.0, "lead_out": 3.0}),
        json!({"clear_rest": true, "ramp": 3.0, "finish_pass": 0.3, "spring_pass": true}),
        json!({"clear_rest": true, "xy_passes": 2, "link": "stay_down"}),
        json!({"clear_rest": true, "xy_stepover": 50.0, "corners": "round"}),
    ];
    for e in extras {
        for mesh in [None, Some(&m)] {
            let r = run(e.clone(), mesh);
            assert!(r.warnings.is_empty(), "{e}: {:?}", r.warnings);
            check(&r, |x, y| {
                let o = out_of(BOX, x, y);
                if o == 0.0 {
                    Some(0.0)
                } else {
                    (o > 0.15).then_some(-6.0)
                }
            });
        }
    }
}

#[test]
fn at_each_level_from_outside_in_the_contour_last_in_from_the_air() {
    let r = run(json!({"clear_rest": true}), None);
    // a level at a time, never back up
    let pts = cut_moves(&r);
    for z in [-2.0, -4.0, -6.0] {
        let at: Vec<f64> = pts
            .iter()
            .filter(|p| (p[2] - z).abs() < 1e-6)
            .map(|p| out_of(BOX, p[0], p[1]))
            .collect();
        // the first cut at the level is the farthest out (the corners), the contour's lap last
        assert!(at[0] > 20.0, "Z{z} starts {} out", at[0]);
        for &o in &at[at.len() - 4..] {
            assert!(
                (D / 2.0 - 1e-6..=D / 2.0 * 1.5).contains(&o),
                "Z{z} ends {o} out"
            );
        }
        // down in the air, but for the contour's own way in
        let mut prev: Option<[f64; 3]> = None;
        let mut in_stock = 0;
        for m in &r.tps[0].moves {
            let to = match m {
                Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
                Move::Rapid3 { x, y, z } => {
                    let p = prev.unwrap_or([0.0; 3]);
                    Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])])
                }
                _ => None,
            };
            if let (Some(p), Some(q), true) = (prev, to, matches!(m, Move::Line3 { .. })) {
                let down = p[0] == q[0] && p[1] == q[1] && q[2] < p[2] && (q[2] - z).abs() < 1e-6;
                if down && out_of([0.0, 0.0, W, H], q[0], q[1]) < D / 2.0 - 0.01 {
                    in_stock += 1;
                }
            }
            prev = to.or(prev);
        }
        assert!(in_stock <= 1, "Z{z}: {in_stock} ways down in the stock");
    }
}

#[test]
fn a_clear_width_is_that_wide() {
    let m = boxes(&part());
    for width in [8.0, 10.0, 16.5] {
        for e in [
            json!({"clear_width": width}),
            json!({"clear_width": width, "spiral": true}),
        ] {
            let r = run(e, Some(&m));
            assert!(r.warnings.is_empty(), "{:?}", r.warnings);
            check(&r, |x, y| {
                let o = out_of(BOX, x, y);
                match o {
                    0.0 => Some(0.0),
                    _ if o > 0.15 && o < width - 0.15 => Some(-6.0),
                    // (a sharp contour's corner reaches further than the width round it at most
                    // where the width is under 1.5 times the tool)
                    _ if o > width + 0.15 => Some(0.0),
                    _ => None,
                }
            });
        }
    }
    // no more than the slot: said, and the contour as it was
    let r = run(json!({"clear_width": 5.0}), Some(&m));
    assert!(
        r.warnings.iter().any(|w| w.contains("Clear width of 5 mm")),
        "{:?}",
        r.warnings
    );
    assert_eq!(cut_moves(&r), cut_moves(&run(json!({}), Some(&m))));
}

#[test]
fn stock_to_leave_and_a_boundary_offset_are_kept() {
    let r = run(
        json!({"clear_rest": true, "leave_xy": 0.5, "leave_z": 0.4, "boundary_offset": 1.0}),
        None,
    );
    let wide = [BOX[0] - 1.5, BOX[1] - 1.5, BOX[2] + 1.5, BOX[3] + 1.5];
    check(&r, |x, y| {
        let o = out_of(wide, x, y);
        // (a wall's corners: sharp or round, not looked at)
        let corner =
            (x < wide[0] + 1.6 || x > wide[2] - 1.6) && (y < wide[1] + 1.6 || y > wide[3] - 1.6);
        if o == 0.0 && !corner {
            Some(0.0)
        } else {
            (o > 0.15).then_some(-5.6)
        }
    });
}

#[test]
fn inside_the_whole_hole_or_a_width_in_from_its_wall() {
    let hole = [10.0, 10.0, 70.0, 50.0];
    let e = |x: Value| {
        let mut o = op(x);
        o["path"] = rect(hole);
        o["side"] = json!("inside");
        o
    };
    // (the tool's round in the hole's corners not looked at)
    let corner = |x: f64, y: f64| (x < 13.2 || x > 66.8) && (y < 13.2 || y > 46.8);
    let r = run_ops(&[e(json!({"clear_rest": true, "ramp": 3.0}))], None, 0.0);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    check(&r, |x, y| {
        let o = out_of(hole, x, y);
        if o > 0.15 {
            Some(0.0)
        } else {
            (o == 0.0 && !corner(x, y) && x > 10.2 && x < 69.8 && y > 10.2 && y < 49.8)
                .then_some(-6.0)
        }
    });
    let r = run_ops(&[e(json!({"clear_width": 10.0}))], None, 0.0);
    check(&r, |x, y| {
        let into = (x - 10.0).min(70.0 - x).min(y - 10.0).min(50.0 - y);
        if into > 10.2 || into < -0.15 {
            Some(0.0)
        } else {
            (into > 0.2 && into < 9.8 && !corner(x, y)).then_some(-6.0)
        }
    });
    // an island of the part in it stands
    let isle = [35.0, 25.0, 45.0, 35.0];
    let m = boxes(&[
        [0.0, 0.0, W, H, -12.0, -6.0],
        [0.0, 0.0, W, 10.0, -6.0, 0.0],
        [0.0, 50.0, W, H, -6.0, 0.0],
        [0.0, 10.0, 10.0, 50.0, -6.0, 0.0],
        [70.0, 10.0, W, 50.0, -6.0, 0.0],
        [isle[0], isle[1], isle[2], isle[3], -6.0, 0.0],
    ]);
    let r = run_ops(&[e(json!({"clear_rest": true}))], Some(&m), 0.0);
    check(&r, |x, y| {
        let i = out_of(isle, x, y);
        if i == 0.0 {
            Some(0.0)
        } else {
            (i > 0.25
                && out_of(hole, x, y) == 0.0
                && !corner(x, y)
                && x > 10.2
                && x < 69.8
                && y > 10.2
                && y < 49.8)
                .then_some(-6.0)
        }
    });
}

#[test]
fn a_boss_beside_it_stands_and_is_cleared_round() {
    // a boss 9 from the box and a rib (its top under the stock's) the other side, the tool passing
    // between; a low pad
    let boss = [64.0, 24.0, 72.0, 34.0];
    let rib = [8.0, 10.0, 16.0, 50.0];
    let pad = [30.0, 48.0, 50.0, 56.0];
    let mut p = part();
    p.push([boss[0], boss[1], boss[2], boss[3], -6.0, 0.0]);
    p.push([rib[0], rib[1], rib[2], rib[3], -6.0, -1.0]);
    p.push([pad[0], pad[1], pad[2], pad[3], -6.0, -3.0]);
    let m = boxes(&p);
    for e in [
        json!({"clear_rest": true}),
        json!({"clear_width": 14.0}),
        json!({"clear_rest": true, "spiral": true, "direction": "conventional"}),
    ] {
        let width = e["clear_width"].as_f64().unwrap_or(1e3);
        let r = run_ops(&[op(e)], Some(&m), 0.0);
        check(&r, |x, y| {
            let (b, bo, ri, pa) = (
                out_of(BOX, x, y),
                out_of(boss, x, y),
                out_of(rib, x, y),
                out_of(pad, x, y),
            );
            if b == 0.0 || bo == 0.0 {
                Some(0.0)
            } else if ri == 0.0 {
                // (its top a level and the stock over it: no lower than the part)
                None
            } else {
                (b > 0.15 && b < width - 0.2 && bo > 0.25 && ri > 0.25 && pa > 0.25
                    // (where the tool's round does not reach: between two walls, and beside one at the
// width's edge)
                    && (bo > 3.2 || b > 3.2)
 && (b < width - 3.0 || (bo > 3.2 && ri > 3.2 && pa > 3.2)))
                    .then_some(-6.0)
            }
        });
    }
}

#[test]
fn several_outlines_picked_each_stand() {
    let a = [15.0, 20.0, 30.0, 40.0];
    let c = [45.0, 15.0, 65.0, 35.0];
    for order in ["region", "level"] {
        for e in [json!({"clear_rest": true}), json!({"clear_width": 12.0})] {
            let width = e["clear_width"].as_f64().unwrap_or(1e3);
            let mut o = op(e);
            o["order"] = json!(order);
            o["regions"] = json!([
                {"path": rect(a), "side": "outside", "depth": 6.0},
                {"path": rect(c), "side": "outside", "depth": 6.0},
            ]);
            let r = run_ops(&[o], None, 0.0);
            assert!(r.warnings.is_empty(), "{:?}", r.warnings);
            check(&r, |x, y| {
                let (p, q) = (out_of(a, x, y), out_of(c, x, y));
                if p == 0.0 || q == 0.0 {
                    Some(0.0)
                } else {
                    let n = p.min(q);
                    if n > width + 0.2 {
                        Some(0.0)
                    } else {
                        (n > 0.15 && n < width - 0.2).then_some(-6.0)
                    }
                }
            });
        }
    }
    // what the first cleared is not cleared again for the second
    let one = |regions: Value| {
        let mut o = op(json!({"clear_rest": true}));
        o["regions"] = regions;
        let r = run_ops(&[o], None, 0.0);
        let p = cut_moves(&r);
        p.windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum::<f64>()
    };
    let two = one(
        json!([{"path": rect(a), "side": "outside", "depth": 6.0}, {"path": rect(c), "side": "outside", "depth": 6.0}]),
    );
    let single = one(json!([{"path": rect(a), "side": "outside", "depth": 6.0}]));
    assert!(two < 1.35 * single, "{two} against {single} for one");
}

#[test]
fn a_tube_picked_outside_and_its_bore() {
    // the bore's outline in the tube's: neither keeps the other from clearing its own side
    let outer = [20.0, 10.0, 60.0, 50.0];
    let bore = [28.0, 18.0, 52.0, 42.0];
    let mut o = op(json!({"clear_rest": true}));
    o["regions"] = json!([
        {"path": rect(outer), "side": "outside", "depth": 6.0},
        {"path": rect(bore), "side": "inside", "depth": 6.0},
    ]);
    let r = run_ops(&[o], None, 0.0);
    check(&r, |x, y| {
        let (p, q) = (out_of(outer, x, y), out_of(bore, x, y));
        if p == 0.0 && q > 0.15 {
            Some(0.0)
        } else if p > 0.15 {
            Some(-6.0)
        } else {
            let into = (x - bore[0])
                .min(bore[2] - x)
                .min(y - bore[1])
                .min(bore[3] - y);
            let corner = (x - 40.0).abs() > 8.8 && (y - 30.0).abs() > 8.8;
            (into > 0.2 && !corner).then_some(-6.0)
        }
    });
}

#[test]
fn with_tabs_the_stock_they_hold_to_is_left() {
    let r = run(
        json!({"clear_rest": true, "tabs": 2, "tab_width": 6.0, "tab_height": 1.5}),
        None,
    );
    check(&r, |x, y| {
        let o = out_of(BOX, x, y);
        if o == 0.0 {
            Some(0.0)
        } else {
            // beyond the slot down to the tabs' top, no deeper (a sharp corner's a little further)
            (o > D * 1.5).then_some(-4.5)
        }
    });
    // the tabs themselves, across the slot
    let mid = (0..r.hm.nx * r.hm.ny)
        .filter(|&k| {
            let (x, y) = r.hm.centre(k % r.hm.nx, k / r.hm.nx);
            let o = out_of(BOX, x, y);
            o > 1.0 && o < 2.0 && (r.hm.z[k] + 4.5).abs() < 0.011
        })
        .count();
    let area = mid as f64 * 0.04;
    assert!(
        (8.0..20.0).contains(&area),
        "{area} mm2 of tab in the slot's inner millimetre"
    );
}

#[test]
fn the_jaws_are_kept_off() {
    // gripped 8 of 12: the jaws' top at Z-4, the last level (Z-6) and the clearance under it
    let r = run_ops(&[op(json!({"clear_rest": true}))], None, 8.0);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("beside the vise jaws is not cleared")),
        "{:?}",
        r.warnings
    );
    assert!(
        !jaw_check(&r.job, &r.tps)
            .iter()
            .any(|(_, w)| w.contains("cuts into the vise jaws")),
        "{:?}",
        jaw_check(&r.job, &r.tps)
    );
    check(&r, |x, y| {
        let along = if r.job.jaw_orient().clamp_axis() == 1 {
            y.min(H - y)
        } else {
            x.min(W - x)
        };
        if out_of(BOX, x, y) == 0.0 {
            Some(0.0)
        } else if along < 0.15 {
            Some(-2.0)
        } else {
            (along > 0.5 && out_of(BOX, x, y) > 0.15).then_some(-6.0)
        }
    });
    // gripped lower: no word of it
    let r = run_ops(&[op(json!({"clear_rest": true}))], None, 3.0);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn only_what_the_operations_before_left() {
    // the same clearing twice: the second has only its contour
    let mut again = op(json!({"clear_rest": true}));
    again["id"] = json!("op2");
    let r = run_ops(&[op(json!({"clear_rest": true})), again], None, 0.0);
    let mut n = 0;
    let mut far = 0;
    for m in &r.tps[0].moves {
        match m {
            Move::Operation { .. } => n += 1,
            Move::Line3 { x, y, .. } if n == 2 && out_of(BOX, *x, *y) > 5.0 => far += 1,
            _ => {}
        }
    }
    assert_eq!((n, far), (2, 0));
}

#[test]
fn outlines_of_any_shape() {
    // round, an L (an inside corner), a deep notch narrower than two tools, a thin rib; and one
    // reaching past the stock's edge
    let circle: Vec<[f64; 2]> = (0..72)
        .map(|k| (k as f64 * 5.0).to_radians())
        .map(|a| [40.0 + 14.0 * a.cos(), 30.0 + 14.0 * a.sin()])
        .collect();
    let shapes: Vec<Vec<[f64; 2]>> = vec![
        circle,
        vec![
            [20.0, 15.0],
            [60.0, 15.0],
            [60.0, 28.0],
            [36.0, 28.0],
            [36.0, 48.0],
            [20.0, 48.0],
        ],
        vec![
            [20.0, 15.0],
            [60.0, 15.0],
            [60.0, 45.0],
            [44.0, 45.0],
            [44.0, 25.0],
            [35.0, 25.0],
            [35.0, 45.0],
            [20.0, 45.0],
        ],
        vec![[15.0, 29.0], [65.0, 29.0], [65.0, 31.0], [15.0, 31.0]],
        vec![[-10.0, 20.0], [30.0, 20.0], [30.0, 40.0], [-10.0, 40.0]],
    ];
    for path in shapes {
        for e in [
            json!({"clear_rest": true}),
            json!({"clear_width": 13.0, "ramp": 2.0}),
        ] {
            let width = e["clear_width"].as_f64().unwrap_or(1e3);
            let mut o = op(e);
            o["path"] = json!(path);
            let r = run_ops(&[o], None, 0.0);
            // the exact distance outside the outline
            let n = path.len();
            let dist = |x: f64, y: f64| {
                let mut odd = false;
                let mut d = f64::INFINITY;
                for i in 0..n {
                    let (a, b) = (path[i], path[(i + 1) % n]);
                    if (a[1] > y) != (b[1] > y)
                        && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]
                    {
                        odd = !odd;
                    }
                    let (u, v) = (b[0] - a[0], b[1] - a[1]);
                    let t = (((x - a[0]) * u + (y - a[1]) * v) / (u * u + v * v)).clamp(0.0, 1.0);
                    d = d.min((x - a[0] - t * u).hypot(y - a[1] - t * v));
                }
                if odd {
                    -d
                } else {
                    d
                }
            };
            // (reached: a tool's centre a radius off the outline within a radius of it)
            let reached = |x: f64, y: f64| {
                (0..400).any(|k| {
                    let (a, q) = (
                        (k % 40) as f64 / 40.0 * std::f64::consts::TAU,
                        (k / 40) as f64 * 0.32,
                    );
                    dist(x + q * a.cos(), y + q * a.sin()) >= 3.02
                })
            };
            check(&r, |x, y| {
                let o = dist(x, y);
                if o < -0.02 {
                    Some(0.0)
                } else if o > 0.15 && o < width - 0.2 {
                    (o > 3.1 || reached(x, y)).then_some(-6.0)
                } else {
                    // (a sharp corner's contour reaches a little further)
                    (o > width + 0.2).then_some(0.0)
                }
            });
        }
    }
}

#[test]
fn whatever_stands_beside_it_is_not_cut() {
    // (seeded: the same cases every time) features of any height anywhere, some outside the
    // width, some touching each other or the stock's edge; everything further from them than the
    // tool can be kept out of is cleared
    let mut seed = 20261230u64;
    let mut any = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let v = lo + (hi - lo) * ((seed >> 33) as f64 / (1u64 << 31) as f64);
        (v * 10.0).round() / 10.0
    };
    for case in 0..40 {
        let mut p = part();
        let mut stand: Vec<([f64; 4], f64)> = Vec::new();
        for _ in 0..(1 + case % 4) {
            let (x, y, w, h) = (
                any(0.0, 70.0),
                any(0.0, 52.0),
                any(1.0, 20.0),
                any(1.0, 14.0),
            );
            let r = [x, y, (x + w).min(W), (y + h).min(H)];
            let top = any(-5.9, 0.0);
            // (clear of the box's own contour: that would cut it as asked)
            let near = (r[0] - BOX[2])
                .max(BOX[0] - r[2])
                .max((r[1] - BOX[3]).max(BOX[1] - r[3]));
            if near > 1.25 * D {
                p.push([r[0], r[1], r[2], r[3], -6.0, top]);
                stand.push((r, top));
            }
        }
        let m = boxes(&p);
        let mut e = json!({"direction": if case % 3 == 0 { "conventional" } else { "climb" }, "spiral": case % 5 == 0,
            "ramp": if case % 4 == 1 { 3.0 } else { 0.0 }, "xy_stepover": any(0.5, 5.0)});
        let width = if case % 2 == 0 {
            e["clear_rest"] = json!(true);
            1e3
        } else {
            let v = any(7.0, 30.0);
            e["clear_width"] = json!(v);
            v
        };
        let r = run_ops(&[op(e)], Some(&m), 0.0);
        for j in 0..r.hm.ny {
            for i in 0..r.hm.nx {
                let (x, y) = r.hm.centre(i, j);
                let z = r.hm.z[j * r.hm.nx + i];
                let b = out_of(BOX, x, y);
                let floor = stand
                    .iter()
                    .filter(|(q, _)| out_of(*q, x, y) == 0.0)
                    .map(|q| q.1)
                    .fold(if b == 0.0 { 0.0 } else { -6.0 }, f64::max);
                assert!(
                    z > floor - 0.011,
                    "case {case}: into the part at {x} {y}: {z} under {floor}"
                );
                let clear = stand.iter().all(|(q, _)| out_of(*q, x, y) > D);
                if clear && b > 0.15 && b < width - 0.2 {
                    // (or shut in by what stands round it: not in these, but at the stock's edge)
                    assert!(
                        z < -5.98,
                        "case {case}: left at {x} {y}: {z}; width {width}, {stand:?}"
                    );
                }
                if b > width + 0.2 && b > 1.25 * D {
                    assert!(
                        z > -0.011,
                        "case {case}: cut past the width at {x} {y}: {z}"
                    );
                }
            }
        }
    }
}

#[test]
fn down_only_where_the_tool_stood_at_the_level_above() {
    // (found by 5000 of the cases above) low pads change the passes between two levels: a rapid
    // down to the level above went into a sliver it had left; and a run starting with a very
    // short move was ramped down along that move alone, too fast for the plunge feed
    let pads: [&[[f64; 5]]; 3] = [
        &[
            [65.4, 42.4, 80.0, 50.8, -2.9],
            [63.6, 47.3, 69.0, 57.0, -2.6],
            [65.0, 46.7, 80.0, 50.0, -3.5],
        ],
        &[
            [44.1, 47.9, 50.2, 57.7, -2.3],
            [66.5, 9.9, 75.8, 20.4, -5.7],
        ],
        &[
            [21.3, 50.2, 37.1, 51.5, -1.3],
            [4.6, 50.9, 16.1, 60.0, -4.7],
        ],
    ];
    let ops = [
        json!({"clear_width": 15.7, "direction": "conventional", "xy_stepover": 4.3}),
        json!({"clear_width": 16.2, "spiral": true, "xy_stepover": 0.8}),
        json!({"clear_width": 27.0, "ramp": 3.0, "xy_stepover": 2.0}),
    ];
    for (pads, e) in pads.iter().zip(ops) {
        let mut p = part();
        p.extend(pads.iter().map(|q| [q[0], q[1], q[2], q[3], -6.0, q[4]]));
        run(e, Some(&boxes(&p)));
    }
}

#[test]
fn on_the_line_there_is_no_side_to_clear() {
    for e in [
        json!({"clear_rest": true, "side": "on"}),
        json!({"clear_width": 10.0, "side": "on", "open": true}),
    ] {
        let r = run(e.clone(), None);
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("no side is the waste")),
            "{e}: {:?}",
            r.warnings
        );
    }
}
