//! Pockets that are not closed all round or below: open at the part's side, their rim over a
//! step, through, or into another cavity. The parts are made here of upright columns on a grid.

use marcam::dropcutter::Cutter;
use marcam::pickables::{apply, pickables, ApplyContext, Frame, Pickable};
use marcam::sim3::Heightmap3;
use marcam::strategy::three_axis::DropCutter3;
use marcam::{cutter_for, limits_for, plan_with_mesh, post, verify_gcode, Job, Mesh};
use serde_json::{json, Value};

const D: f64 = 3.175;
const R: f64 = D / 2.0;
const FOOT: f64 = -12.0;

/// What a column's top is: a height at each point of it, or nothing (through).
type Top<'a> = &'a dyn Fn(f64, f64) -> Option<Box<dyn Fn(f64, f64) -> f64>>;

/// A part of columns between the lines `xs` and `ys`, each column's top asked of its middle.
/// Closed, every vertex shared (walls are split where others end on them).
fn columns(xs: &[f64], ys: &[f64], top: Top) -> Mesh {
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let cell = |i: isize, j: isize| -> Option<Box<dyn Fn(f64, f64) -> f64>> {
        if i < 0 || j < 0 || i >= nx as isize || j >= ny as isize {
            return None;
        }
        let (i, j) = (i as usize, j as usize);
        top(0.5 * (xs[i] + xs[i + 1]), 0.5 * (ys[j] + ys[j + 1]))
    };
    let z_at = |i: isize, j: isize, a: usize, b: usize| cell(i, j).map(|f| f(xs[a], ys[b]));
    // the heights met at each line crossing
    let node = |a: usize, b: usize| -> Vec<f64> {
        let mut v = vec![FOOT];
        for (di, dj) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            if let Some(z) = z_at(a as isize + di, b as isize + dj, a, b) {
                v.push(z);
            }
        }
        v.sort_by(f64::total_cmp);
        v.dedup_by(|p, q| (*p - *q).abs() < 1e-9);
        v
    };
    let mut t: Vec<[[f64; 3]; 3]> = Vec::new();
    let mut add = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        if a != b && b != c && c != a {
            t.push([a, b, c]);
        }
    };
    for i in 0..nx {
        for j in 0..ny {
            let Some(f) = cell(i as isize, j as isize) else {
                continue;
            };
            let p = |a: usize, b: usize| [xs[a], ys[b], f(xs[a], ys[b])];
            let q = |a: usize, b: usize| [xs[a], ys[b], FOOT];
            add(p(i, j), p(i + 1, j), p(i + 1, j + 1));
            add(p(i, j), p(i + 1, j + 1), p(i, j + 1));
            add(q(i, j), q(i + 1, j + 1), q(i + 1, j));
            add(q(i, j), q(i, j + 1), q(i + 1, j + 1));
            // its walls above its neighbours: a, b as seen from outside, left to right
            let (ii, jj) = (i as isize, j as isize);
            for (n, a, b) in [
                ((ii, jj - 1), (i, j), (i + 1, j)),
                ((ii + 1, jj), (i + 1, j), (i + 1, j + 1)),
                ((ii, jj + 1), (i + 1, j + 1), (i, j + 1)),
                ((ii - 1, jj), (i, j + 1), (i, j)),
            ] {
                let mine = |c: (usize, usize)| f(xs[c.0], ys[c.1]);
                let other = |c: (usize, usize)| z_at(n.0, n.1, c.0, c.1).unwrap_or(FOOT);
                if mine(a) <= other(a) + 1e-9 && mine(b) <= other(b) + 1e-9 {
                    continue;
                }
                let chain = |c: (usize, usize)| -> Vec<[f64; 3]> {
                    node(c.0, c.1)
                        .into_iter()
                        .filter(|&z| z >= other(c) - 1e-9 && z <= mine(c) + 1e-9)
                        .map(|z| [xs[c.0], ys[c.1], z])
                        .collect()
                };
                let (l, r) = (chain(a), chain(b));
                let (mut u, mut v) = (0, 0);
                while u + 1 < l.len() || v + 1 < r.len() {
                    if v + 1 < r.len() && (u + 1 >= l.len() || r[v + 1][2] <= l[u + 1][2]) {
                        add(l[u], r[v], r[v + 1]);
                        v += 1;
                    } else {
                        add(l[u], r[v], l[u + 1]);
                        u += 1;
                    }
                }
            }
        }
    }
    Mesh {
        triangles: t,
        faces: vec![],
    }
}

fn flat(z: f64) -> Option<Box<dyn Fn(f64, f64) -> f64>> {
    Some(Box::new(move |_, _| z))
}

fn list(m: &Mesh) -> Vec<Pickable> {
    pickables(
        m,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    )
}

fn pockets(m: &Mesh) -> Vec<Pickable> {
    list(m).into_iter().filter(|p| p.kind == "pocket").collect()
}

fn labels(v: &[Pickable]) -> Vec<&str> {
    v.iter().map(|p| p.label.as_str()).collect()
}

fn cx() -> ApplyContext {
    ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(D),
        model: "part".into(),
        op: None,
    }
}

/// An operation on the pick, the block `margin` larger than the part all round and above it by
/// `over`.
fn job(m: &Mesh, pick: &Pickable, extra: &Value, margin: f64, over: f64) -> Job {
    let (params, _) = apply("pocket", &[pick], &cx()).unwrap();
    let mut op = json!({"id": "op1", "type": "pocket", "tool": 1, "step_down": 1.0, "stepover": 0.5,
                        "feed": 300.0, "plunge_feed": 60.0, "ramp": 3.0});
    for (k, v) in params.iter().chain(extra.as_object().unwrap()) {
        op[k] = v.clone();
    }
    assert!(
        marcam::ops::check(&op, None).is_empty(),
        "{:?}",
        marcam::ops::check(&op, None)
    );
    let (lo, hi) = m.bounds().unwrap();
    let project = json!({
        "schema_version": "0.2", "name": "open", "models": [],
        "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": D, "flute_length": 15}],
        "setups": [{
            "id": "vise1", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [lo[0] - margin, lo[1] - margin, FOOT - 2.0], "max": [hi[0] + margin, hi[1] + margin, hi[2] + over]},
            "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": [op],
            "outputs": [{"name": "open", "title": "open", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// Planned, verified, simulated: nothing cut into the part, no rapid through the stock; wherever
/// in `paths` the tool can stand, the part's height reached to within the step-down (or `deep`,
/// where there is no part).
fn cleared(name: &str, m: &Mesh, pick: &Pickable, extra: Value) -> Heightmap3 {
    for margin in [0.0, 2.0] {
        let j = job(m, pick, &extra, margin, 0.0);
        cleared_job(&format!("{name}, margin {margin}"), m, &j);
    }
    let j = job(m, pick, &extra, 2.0, 0.5);
    cleared_job(&format!("{name}, stock above"), m, &j)
}

fn cleared_job(name: &str, mesh: &Mesh, job: &Job) -> Heightmap3 {
    let tps = plan_with_mesh(job, Some(mesh)).unwrap();
    let notes: Vec<&String> = tps[0]
        .notes
        .iter()
        .filter(|n| n.contains("GOUGE"))
        .collect();
    assert!(notes.is_empty(), "{name}: {notes:?}");
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(
        issues.is_empty(),
        "{name}: {:?}",
        &issues[..issues.len().min(3)]
    );
    let mut hm = Heightmap3::new(&job.stock_box.unwrap(), 0.1);
    let cutter = |n: u32| job.tool(n).and_then(|t| cutter_for(n, t.shape).ok());
    let st = marcam::sim3::simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(
        st.rapid_hits.is_empty(),
        "{name}: rapids through stock: {:?}",
        &st.rapid_hits[..3.min(st.rapid_hits.len())]
    );
    let marcam::job::Operation::Pocket(op) = &job.programs[0].operations[0] else {
        panic!()
    };
    let region = marcam::engrave::Region::new(&op.paths, 50.0);
    let dot = DropCutter3::new(mesh, Cutter::Flat { radius: 1e-4 });
    let wide = DropCutter3::new(mesh, Cutter::Flat { radius: R + 0.1 });
    let bottom = op.top.unwrap() - op.depth;
    let (mut worst, mut reached) = (0.0f64, 0);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let z = hm.z[j * hm.nx + i];
            let inside = region.spans(y).iter().any(|&(a, b)| x >= a && x < b);
            let s = if inside {
                region.distance([x, y], 50.0)
            } else {
                -1.0
            };
            let part = dot.z_at(x, y, -1e3);
            let flank = [[0.05, 0.0], [-0.05, 0.0], [0.0, 0.05], [0.0, -0.05]]
                .iter()
                .map(|o| (dot.z_at(x + o[0], y + o[1], -1e3) - part).abs())
                .fold(0.0, f64::max);
            if flank < 0.5 {
                worst = worst.max(part - z);
            }
            if s > R + 0.1 {
                let can = wide.z_at(x, y, -1e3).max(bottom);
                assert!(
                    z <= can + 1.02,
                    "{name}: left {:.2} at ({x:.2}, {y:.2}): Z{z:.2}",
                    z - can
                );
                reached += 1;
            } else if s < -0.1 {
                assert!(
                    z > hm.z0_top(job) - 1e-9,
                    "{name}: cut outside the outline at ({x:.2}, {y:.2}): Z{z:.2}"
                );
            }
        }
    }
    assert!(reached > 500, "{name}: {reached}");
    assert!(worst < 0.02, "{name}: cut {worst:.3} mm into the part");
    hm
}

/// The stock's top before anything is cut.
trait Top0 {
    fn z0_top(&self, job: &Job) -> f64;
}
impl Top0 for Heightmap3 {
    fn z0_top(&self, job: &Job) -> f64 {
        job.stock_box.unwrap().max[2]
    }
}

/// Lines from `a` to `b` every `step`, with `also` among them.
fn lines(a: f64, b: f64, step: f64, also: &[f64]) -> Vec<f64> {
    let n = ((b - a) / step).round() as usize;
    let mut v: Vec<f64> = (0..=n)
        .map(|k| a + (b - a) * k as f64 / n as f64)
        .chain(also.iter().copied())
        .collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|p, q| (*p - *q).abs() < 1e-6);
    v
}

/// A slot 12 wide along X, open at both ends, its floor `z` across it (Y from its middle).
fn slot(z: impl Fn(f64) -> f64 + Copy + 'static) -> Mesh {
    let ys = lines(-6.0, 6.0, 0.25, &[-20.0, 20.0]);
    columns(&[-25.0, 25.0], &ys, &|_, y| {
        if y.abs() < 6.0 {
            Some(Box::new(move |_, y| z(y)))
        } else {
            flat(0.0)
        }
    })
}

/// A notch 14 wide, 20 long from the +X side, 5 deep, its floor falling towards the side.
fn notch(slope: f64) -> Mesh {
    columns(&[-25.0, 5.0, 25.0], &[-20.0, -7.0, 7.0, 20.0], &|x, y| {
        if x > 5.0 && y.abs() < 7.0 {
            Some(Box::new(move |x, _| -5.0 - slope * (x - 5.0)))
        } else {
            flat(0.0)
        }
    })
}

#[test]
fn a_slot_open_at_both_ends_is_cleared_past_them() {
    for (name, m, kind) in [
        ("flat", slot(|_| -5.0), "flat"),
        // (a round bottom, its walls 1 mm upright)
        (
            "round",
            slot(|y| -1.0 - (36.0 - y * y).max(0.0).sqrt() * 0.7),
            "curved",
        ),
    ] {
        let p = pockets(&m);
        assert_eq!(p.len(), 1, "{name}: {:?}", labels(&p));
        let p = &p[0];
        assert!(p.label.contains("open at the side"), "{}", p.label);
        assert_eq!(p.data["floor_kind"], kind, "{}", p.label);
        assert!(
            p.label.starts_with("Pocket 50.00 x 12.00, 5."),
            "{}",
            p.label
        );
        let open: Vec<bool> = serde_json::from_value(p.data["open"].clone()).unwrap();
        assert_eq!(open.iter().filter(|&&o| o).count(), 2, "{name}: {open:?}");
        let (v, notes) = apply("pocket", &[p], &cx()).unwrap();
        assert_eq!(v["follow_floor"], true);
        assert!(
            notes.iter().any(|n| n.contains("open at the part's side")),
            "{notes:?}"
        );
        for adaptive in [false, true] {
            let hm = cleared(
                &format!("{name}, adaptive {adaptive}"),
                &m,
                p,
                json!({"adaptive": adaptive, "stepover": if adaptive { 0.25 } else { 0.5 }}),
            );
            // along the walls, right to the part's ends
            for x in [-24.9, 24.9, 0.0] {
                for y in [-5.9, 5.9] {
                    assert!(hm.at(x, y) < -0.8, "{name}: Z{} at {x} {y}", hm.at(x, y));
                }
            }
            if kind == "flat" {
                assert!((hm.at(24.9, 5.9) + 5.0).abs() < 2e-3);
            }
        }
        // found again on a replaced model
        let l = list(&m);
        assert_eq!(marcam::replace::find(&p.signature, &l).unwrap().id, p.id);
    }
}

#[test]
fn a_notch_from_one_side() {
    for (name, m, kind) in [
        ("flat", notch(0.0), "flat"),
        ("sloped", notch(0.1), "sloped"),
    ] {
        let p = pockets(&m);
        assert_eq!(p.len(), 1, "{name}: {:?}", labels(&p));
        assert_eq!(p[0].data["floor_kind"], kind);
        assert!(
            p[0].label.starts_with("Pocket 20.00 x 14.00"),
            "{}",
            p[0].label
        );
        let hm = cleared(name, &m, &p[0], json!({}));
        assert!(hm.at(24.9, 6.9) < -4.5, "{name}: {}", hm.at(24.9, 6.9));
    }
}

#[test]
fn a_chamfer_round_the_top_does_not_hide_a_slot() {
    // (along the two long sides: the slot's ends are on the others)
    let m = columns(
        &[-25.0, 25.0],
        &[-20.0, -19.0, -6.0, 6.0, 19.0, 20.0],
        &|_, y| {
            if y.abs() < 6.0 {
                flat(-5.0)
            } else if y.abs() > 19.0 {
                Some(Box::new(|_, y| 19.0 - y.abs()))
            } else {
                flat(0.0)
            }
        },
    );
    let p = pockets(&m);
    assert_eq!(p.len(), 1, "{:?}", labels(&p));
    assert!(
        p[0].label.starts_with("Pocket 50.00 x 12.00"),
        "{}",
        p[0].label
    );
}

#[test]
fn a_shoulder_a_corner_step_and_bosses_on_a_plate_are_no_pockets() {
    let shoulder = columns(&[-25.0, 10.0, 25.0], &[-20.0, 20.0], &|x, _| {
        flat(if x > 10.0 { -4.0 } else { 0.0 })
    });
    let corner = columns(&[-25.0, 5.0, 25.0], &[-20.0, 0.0, 20.0], &|x, y| {
        flat(if x > 5.0 && y > 0.0 { -4.0 } else { 0.0 })
    });
    let bosses = columns(
        &[-25.0, -15.0, -5.0, 5.0, 15.0, 25.0],
        &[-20.0, -8.0, 8.0, 20.0],
        &|x, y| {
            flat(if y.abs() < 8.0 && (x.abs() - 10.0).abs() < 5.0 {
                0.0
            } else {
                -4.0
            })
        },
    );
    for (name, m) in [
        ("shoulder", shoulder),
        ("corner", corner),
        ("bosses", bosses),
    ] {
        assert!(pockets(&m).is_empty(), "{name}: {:?}", labels(&pockets(&m)));
    }
}

/// A block stepped 3 down at X0, a pocket 24 x 20 over the step, its floor `z`.
fn over_a_step(z: impl Fn(f64) -> f64 + Copy + 'static) -> Mesh {
    columns(
        &[-25.0, -12.0, 0.0, 12.0, 25.0],
        &[-20.0, -10.0, 10.0, 20.0],
        &|x, y| {
            if x.abs() < 12.0 && y.abs() < 10.0 {
                Some(Box::new(move |x, _| z(x)))
            } else {
                flat(if x > 0.0 { -3.0 } else { 0.0 })
            }
        },
    )
}

#[test]
fn a_pocket_over_a_step_starts_at_the_highest_rim() {
    for (name, m, kind) in [
        ("flat", over_a_step(|_| -8.0), "flat"),
        ("sloped", over_a_step(|x| -7.0 - x / 12.0), "sloped"),
    ] {
        let all = pockets(&m);
        let v: Vec<&Pickable> = all
            .iter()
            .filter(|p| p.label.contains("rim over a step"))
            .collect();
        assert_eq!(v.len(), 1, "{name}: {:?}", labels(&all));
        let p = v[0];
        assert!(
            p.label.starts_with("Pocket 24.00 x 20.00, 8.00 deep"),
            "{}",
            p.label
        );
        assert_eq!(p.data["floor_kind"], kind);
        assert_eq!(p.data["top"], 0.0);
        assert_eq!(p.data["rim_low"], -3.0);
        // the first on its faces: what a click picks
        assert_eq!(all[0].id, p.id);
        // the flat one's own pick as it was, from the lower rim
        if kind == "flat" {
            assert!(all
                .iter()
                .any(|x| x.id.starts_with("pocket:") && x.data["top"] == -3.0));
        }
        let l = list(&m);
        assert_eq!(marcam::replace::find(&p.signature, &l).unwrap().id, p.id);
        for adaptive in [false, true] {
            let stepover = if adaptive { 0.25 } else { 0.5 };
            let hm = cleared(
                &format!("{name}, adaptive {adaptive}"),
                &m,
                p,
                json!({"adaptive": adaptive, "stepover": stepover}),
            );
            // both sides of the step
            assert!(hm.at(-9.0, 0.0) < -5.9 && hm.at(9.0, 0.0) < -6.9, "{name}");
        }
        // no pass takes the whole step at once: the first is a step-down under the high side
        let j = job(&m, p, &json!({}), 2.0, 0.0);
        let tps = plan_with_mesh(&j, Some(&m)).unwrap();
        let first = tps[0]
            .moves
            .iter()
            .find_map(|m| match m {
                marcam::Move::Line3 { z, .. } => Some(*z),
                _ => None,
            })
            .unwrap();
        assert!(first > -1.01, "{name}: first cut at Z{first}");
    }
}

#[test]
fn a_slot_through_a_step_is_one_pocket() {
    let m = columns(&[-25.0, 0.0, 25.0], &[-20.0, -6.0, 6.0, 20.0], &|x, y| {
        flat(if y.abs() < 6.0 {
            -8.0
        } else if x > 0.0 {
            -3.0
        } else {
            0.0
        })
    });
    let all = pockets(&m);
    assert_eq!(all.len(), 1, "{:?}", labels(&all));
    assert!(
        all[0]
            .label
            .starts_with("Pocket 50.00 x 12.00, 8.00 deep, open at the side"),
        "{}",
        all[0].label
    );
    cleared("slot through a step", &m, &all[0], json!({}));
}

#[test]
fn a_ledge_in_a_pocket_is_not_a_step_of_its_rim() {
    let m = columns(
        &[-25.0, -12.0, 0.0, 12.0, 25.0],
        &[-20.0, -10.0, 10.0, 20.0],
        &|x, y| {
            flat(if x.abs() < 12.0 && y.abs() < 10.0 {
                if x > 0.0 {
                    -3.0
                } else {
                    -5.0
                }
            } else {
                0.0
            })
        },
    );
    let all = pockets(&m);
    assert!(
        !all.iter().any(|p| p.label.contains("rim over a step")),
        "{:?}",
        labels(&all)
    );
}

#[test]
fn a_pocket_through_the_part_breaks_through() {
    let straight = columns(
        &[-25.0, -10.0, 10.0, 25.0],
        &[-20.0, -8.0, 8.0, 20.0],
        &|x, y| {
            if x.abs() < 10.0 && y.abs() < 8.0 {
                None
            } else {
                flat(0.0)
            }
        },
    );
    // (a ledge 4 down along one side of it)
    let ledge = columns(
        &[-25.0, -10.0, -4.0, 10.0, 25.0],
        &[-20.0, -8.0, 8.0, 20.0],
        &|x, y| {
            if x.abs() < 10.0 && y.abs() < 8.0 {
                if x < -4.0 {
                    flat(-4.0)
                } else {
                    None
                }
            } else {
                flat(0.0)
            }
        },
    );
    for (name, m) in [("straight", straight), ("ledge", ledge)] {
        let p = pockets(&m);
        assert_eq!(p.len(), 1, "{name}: {:?}", labels(&p));
        assert_eq!(
            p[0].label, "Pocket 20.00 x 16.00 through, 12.00 deep",
            "{name}"
        );
        let (v, notes) = apply("pocket", &[&p[0]], &cx()).unwrap();
        assert!((v["depth"].as_f64().unwrap() - 12.2).abs() < 1e-6);
        assert!(
            notes.iter().any(|n| n.contains("break through")),
            "{notes:?}"
        );
        for adaptive in [false, true] {
            let stepover = if adaptive { 0.25 } else { 0.5 };
            let hm = cleared(
                &format!("{name}, adaptive {adaptive}"),
                &m,
                &p[0],
                json!({"adaptive": adaptive, "stepover": stepover}),
            );
            assert!(
                (hm.at(5.0, 0.0) + 12.2).abs() < 2e-3,
                "{name}: {}",
                hm.at(5.0, 0.0)
            );
            if name == "ledge" {
                assert!(
                    (hm.at(-8.0, 0.0) + 4.0).abs() < 2e-3,
                    "{}",
                    hm.at(-8.0, 0.0)
                );
            }
        }
        let l = list(&m);
        assert_eq!(
            marcam::replace::find(&p[0].signature, &l).unwrap().id,
            p[0].id
        );
    }
}

#[test]
fn an_opening_in_a_sloped_floor_is_a_pocket_of_its_own_or_left() {
    // the outer pocket down to its own floor (falling 1 in 12, to -7), an 8 mm square opening
    // through it
    let m = columns(
        &[-25.0, -12.0, -4.0, 4.0, 12.0, 25.0],
        &[-20.0, -10.0, -4.0, 4.0, 10.0, 20.0],
        &|x, y| {
            if x.abs() < 4.0 && y.abs() < 4.0 {
                None
            } else if x.abs() < 12.0 && y.abs() < 10.0 {
                Some(Box::new(|x, _| -6.0 - x / 12.0))
            } else {
                flat(0.0)
            }
        },
    );
    let all = pockets(&m);
    let outer = all
        .iter()
        .find(|p| p.label.starts_with("Pocket 24.00 x 20.00"))
        .unwrap_or_else(|| panic!("{:?}", labels(&all)));
    assert_eq!(outer.label, "Pocket 24.00 x 20.00, 7.00 deep, sloped floor");
    let inner = all
        .iter()
        .find(|p| p.label.starts_with("Pocket 8.00 x 8.00 through"))
        .unwrap_or_else(|| panic!("{:?}", labels(&all)));
    let hm = cleared("outer", &m, outer, json!({}));
    assert!((hm.at(0.0, 0.0) + 7.0).abs() < 2e-3, "{}", hm.at(0.0, 0.0));
    cleared("inner", &m, inner, json!({}));
}

#[test]
fn a_window_in_the_wall_does_not_hide_a_pocket() {
    // two pockets with sloped floors, a slot 4 wide between them 5 down, under the top it is
    // open to: one opening (its walls have a window's sill in them)
    let m = columns(
        &[-25.0, -15.0, -5.0, 5.0, 15.0, 25.0],
        &[-20.0, -8.0, -2.0, 2.0, 8.0, 20.0],
        &|x, y| {
            if y.abs() < 8.0 && x.abs() > 5.0 && x.abs() < 15.0 {
                Some(Box::new(|x, _| -8.0 + x.abs() / 10.0))
            } else if y.abs() < 2.0 && x.abs() < 5.0 {
                flat(-5.0)
            } else {
                flat(0.0)
            }
        },
    );
    let all = pockets(&m);
    assert!(
        all.iter()
            .any(|p| p.label.starts_with("Pocket 30.00 x 16.00")),
        "{:?}",
        labels(&all)
    );
}

/// The G-code of a project of two operations, `picks` the pocket's.
fn gcode_with(ty: &str, picks: Option<Value>) -> (usize, String, Option<f64>) {
    let mut op = match ty {
        "pocket" => {
            json!({"rect": [-10.0, -10.0, 10.0, 10.0], "depth": 2.0, "step_down": 1.0, "stepover": 0.5})
        }
        "contour" => {
            json!({"path": [[-9.0, -9.0], [9.0, -9.0], [9.0, 9.0], [-9.0, 9.0]], "side": "outside", "depth": 2.0, "step_down": 1.0})
        }
        "drill" => json!({"points": [[0.0, 0.0]], "depth": 2.0, "peck": 1.0, "retract": 1.0}),
        _ => json!({"depth": 0.5, "step_down": 0.5, "stepover": 0.6}),
    };
    op["id"] = json!("op2");
    op["type"] = json!(ty);
    op["tool"] = json!(1);
    op["feed"] = json!(300.0);
    if ty != "drill" {
        op["plunge_feed"] = json!(60.0);
    }
    if let Some(p) = picks {
        op["picks"] = p;
    }
    let project = json!({
        "schema_version": "0.2", "name": "cleared", "models": [],
        "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": D, "flute_length": 15}],
        "setups": [{
            "id": "vise1", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-20.0, -20.0, -10.0], "max": [20.0, 20.0, 0.0]},
            "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": [{"id": "op1", "type": "face", "tool": 1, "depth": 0.5, "step_down": 0.5, "stepover": 0.6, "feed": 300.0, "plunge_feed": 60.0}, op],
            "outputs": [{"name": "out", "title": "out", "operations": ["op1", "op2"]}]
        }]
    });
    // (read and written as a project file is)
    let (p, _) = marcam::project::Project::from_json_any(&project.to_string()).unwrap();
    let text = serde_json::to_string(&p).unwrap();
    let ids = p.planned_op_ids(&p.setups[0]).len();
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, None).unwrap();
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let kept = serde_json::from_str::<Value>(&text).unwrap()["setups"][0]["operations"][1]["picks"]
        .clone();
    (
        ids,
        post(&tps[0], &m.post),
        kept.as_array().map(|a| a.len() as f64),
    )
}

#[test]
fn an_operation_whose_picks_are_all_removed_is_not_planned() {
    for ty in ["pocket", "contour", "drill"] {
        // typed coordinates, never picked (or a project from before picks were kept): planned
        let (n, typed, kept) = gcode_with(ty, None);
        assert_eq!((n, kept), (2, None), "{ty}");
        // picked: the same
        let sig = json!([{"kind": "pocket", "label": "x", "data": {"floor": -2.0}}]);
        let (n, picked, _) = gcode_with(ty, Some(sig));
        assert_eq!(n, 2, "{ty}");
        assert_eq!(picked, typed, "{ty}");
        // every pick removed: not in the G-code, whatever its coordinates; kept so in the file
        let (n, none, kept) = gcode_with(ty, Some(json!([])));
        assert_eq!((n, kept), (1, Some(0.0)), "{ty}");
        assert!(none.len() < typed.len(), "{ty}");
        assert!(typed.contains(ty) || typed.len() > none.len() + 100, "{ty}");
    }
    // facing needs no pick: the whole top
    assert_eq!(gcode_with("face", Some(json!([]))).0, 2);
}

/// `m` with its outer sides (X25, Y20) drafted `deg`: wider below (narrower when negative).
fn drafted(m: &Mesh, deg: f64) -> Mesh {
    let k = deg.to_radians().tan();
    let move_to = |p: [f64; 3]| {
        let mut q = p;
        if (p[0].abs() - 25.0).abs() < 1e-9 {
            q[0] += p[0].signum() * -p[2] * k;
        }
        if (p[1].abs() - 20.0).abs() < 1e-9 {
            q[1] += p[1].signum() * -p[2] * k;
        }
        q
    };
    Mesh {
        triangles: m.triangles.iter().map(|t| t.map(move_to)).collect(),
        faces: vec![],
    }
}

#[test]
fn drafted_outer_sides_are_open_too() {
    for deg in [5.0, 15.0, -5.0] {
        let k = f64::to_radians(deg).tan();
        for (name, m, kind, at_z) in [
            ("slot", slot(|_| -5.0), "flat", 5.0),
            ("notch", notch(0.0), "flat", 5.0),
            ("sloped notch", notch(0.1), "sloped", 7.0),
        ] {
            let name = format!("{name}, {deg} deg");
            let m = drafted(&m, deg);
            let p = pockets(&m);
            assert_eq!(p.len(), 1, "{name}: {:?}", labels(&p));
            let p = &p[0];
            assert!(p.label.contains("open at the side"), "{name}: {}", p.label);
            assert_eq!(p.data["floor_kind"], kind, "{name}");
            let o: Vec<[f64; 2]> = serde_json::from_value(p.data["outline"].clone()).unwrap();
            let right = o.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
            // (out to the floor's edge, or the rim's where the side leans in below)
            let edge = 25.0 + (at_z * k).max(0.0);
            assert!((right - edge).abs() < 0.3, "{name}: {right} for {edge}");
            let hm = cleared(&name, &m, p, json!({}));
            // along the walls, right to the side
            let y = if name.starts_with("slot") { 5.9 } else { 6.9 };
            assert!(hm.at(25.0 - 0.2, y) < -4.5, "{name}: {}", hm.at(24.8, y));
        }
    }
    // a shoulder, and bosses on a plate, with drafted sides: still no pockets
    let shoulder = columns(&[-25.0, 10.0, 25.0], &[-20.0, 20.0], &|x, _| {
        flat(if x > 10.0 { -4.0 } else { 0.0 })
    });
    let m = drafted(&shoulder, 5.0);
    assert!(pockets(&m).is_empty(), "{:?}", labels(&pockets(&m)));
}

/// The kinds of rim pockets, each in a block 50 x 40.
fn rim_kinds() -> Vec<(&'static str, Mesh)> {
    let through = columns(
        &[-25.0, -10.0, 10.0, 25.0],
        &[-20.0, -8.0, 8.0, 20.0],
        &|x, y| {
            if x.abs() < 10.0 && y.abs() < 8.0 {
                None
            } else {
                flat(0.0)
            }
        },
    );
    vec![
        ("slot", slot(|_| -5.0)),
        (
            "round slot",
            slot(|y| -1.0 - (36.0 - y * y).max(0.0).sqrt() * 0.7),
        ),
        ("notch", notch(0.1)),
        ("over a step", over_a_step(|x| -7.0 - x / 12.0)),
        ("through", through),
    ]
}

#[test]
fn on_the_4th_axis_indexed_each_kind_is_the_same_pick_and_cut() {
    for (name, m) in rim_kinds() {
        let upright = pockets(&m);
        // the part's middle on the axis
        let lifted = Mesh {
            triangles: m
                .triangles
                .iter()
                .map(|t| t.map(|p| [p[0], p[1], p[2] + 6.0]))
                .collect(),
            faces: vec![],
        };
        for index in [0.0, 90.0, 215.0] {
            let turned = lifted.rotated_x(-index);
            let frame = Frame::Xyz {
                index_a: index,
                sides: true,
                more: false,
            };
            let here: Vec<Pickable> = pickables(&turned, frame)
                .into_iter()
                .filter(|p| p.kind == "pocket")
                .collect();
            assert_eq!(labels(&here), labels(&upright), "{name} at A{index}");
            let p = &here[0];
            let pcx = ApplyContext {
                stock_top: Some(30.0),
                ..cx()
            };
            for adaptive in [false, true] {
                let name = format!("{name} at A{index}, adaptive {adaptive}");
                let (params, _) = apply("pocket", &[p], &pcx).unwrap();
                let mut op = json!({"id": "op1", "type": "pocket", "tool": 1, "index_a": index, "step_down": 1.0,
                    "stepover": if adaptive { 0.25 } else { 0.5 }, "adaptive": adaptive, "feed": 300.0, "plunge_feed": 60.0, "ramp": 3.0});
                for (k, v) in params {
                    op[&k] = v;
                }
                let project = json!({
                    "schema_version": "0.2", "name": "indexed", "models": [],
                    "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": D, "flute_length": 40, "stickout": 45}],
                    "setups": [{
                        "id": "s1", "kind": "indexed", "machine": "makera-z1-4axis",
                        "stock": {"shape": "cylinder", "radius": 22.0, "length": 80.0},
                        "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
                        "part": [], "spindle_rpm": 12000,
                        "operations": [op],
                        "outputs": [{"name": "i", "title": "i", "operations": ["op1"]}]
                    }]
                });
                let libs = marcam::profiles::builtin_libraries();
                let job =
                    marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
                        .unwrap()
                        .remove(0)
                        .1;
                let tps = plan_with_mesh(&job, Some(&turned)).unwrap();
                let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
                let text = post(&tps[0], &z1.post);
                let issues = verify_gcode(&text, &limits_for(&tps[0], &z1.post));
                assert!(
                    issues.is_empty(),
                    "{name}: {:?}",
                    &issues[..issues.len().min(3)]
                );
                // each point of the path, turned up again, against the part there
                let up = turned.rotated_x(index);
                let dc = DropCutter3::new(&up, Cutter::Flat { radius: R - 0.03 });
                let (s, c) = index.to_radians().sin_cos();
                let (mut worst, mut n, mut low) = (0.0f64, 0, f64::MAX);
                for mv in &tps[0].moves {
                    if let marcam::Move::Pose { tip, .. } = mv {
                        let (x, y, z) = (tip[0], c * tip[1] - s * tip[2], s * tip[1] + c * tip[2]);
                        worst = worst.max(dc.z_at(x, y, -1e3) - z);
                        low = low.min(z);
                        n += 1;
                    }
                }
                assert!(n > 100, "{name}: {n}");
                assert!(worst < 0.02, "{name}: {worst:.3} mm into the part");
                let floor = p.data["floor"].as_f64().unwrap();
                assert!(
                    low < floor + 1.6,
                    "{name}: down to {low} for a floor at {floor}"
                );
            }
        }
    }
}

#[test]
fn on_a_bar_faced_down_to_the_rim_a_rim_pocket_starts_there() {
    const BAR: f64 = 22.0;
    const TOP: f64 = 6.0;
    for (name, m) in rim_kinds() {
        // in the bar, the part's middle on the axis
        let placed = Mesh {
            triangles: m
                .triangles
                .iter()
                .map(|t| t.map(|p| [p[0] - 40.0, p[1], p[2] + TOP]))
                .collect(),
            faces: vec![],
        };
        let index = 90.0;
        let turned = placed.rotated_x(-index);
        let frame = Frame::Xyz {
            index_a: index,
            sides: true,
            more: false,
        };
        let p = pickables(&turned, frame)
            .into_iter()
            .find(|p| p.kind == "pocket")
            .unwrap();
        for adaptive in [name == "over a step"] {
            for faced in [false, true] {
                let name = format!("{name}, adaptive {adaptive}, faced {faced}");
                let (params, _) = apply(
                    "pocket",
                    &[&p],
                    &ApplyContext {
                        stock_top: Some(BAR),
                        ..cx()
                    },
                )
                .unwrap();
                let mut op = json!({"id": "op2", "type": "pocket", "tool": 1, "index_a": index, "step_down": 1.0,
                    "stepover": if adaptive { 0.25 } else { 0.5 }, "adaptive": adaptive, "feed": 300.0, "plunge_feed": 60.0, "ramp": 3.0});
                for (k, v) in params {
                    op[&k] = v;
                }
                let top = op["top"]
                    .as_f64()
                    .unwrap_or_else(|| op["regions"][0]["top"].as_f64().expect("a top"));
                let face = json!({"id": "op1", "type": "pocket", "tool": 1, "index_a": index, "depth": BAR - top,
                    "rect": [-70.0, -26.0, -10.0, 26.0], "step_down": 4.0, "stepover": 0.5, "feed": 300.0, "plunge_feed": 60.0});
                let ops = if faced {
                    json!([face, op])
                } else {
                    json!([op])
                };
                let outs: Vec<Value> = ops
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| json!({"name": o["id"], "title": "i", "operations": [o["id"]]}))
                    .collect();
                let project = json!({
                    "schema_version": "0.2", "name": "indexed", "models": [],
                    "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": D, "flute_length": 40, "stickout": 45}],
                    "setups": [{
                        "id": "s1", "kind": "indexed", "machine": "makera-z1-4axis",
                        "stock": {"shape": "cylinder", "radius": BAR, "length": 80.0},
                        "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
                        "part": [], "spindle_rpm": 12000,
                        "operations": ops, "outputs": outs
                    }]
                });
                let libs = marcam::profiles::builtin_libraries();
                let job =
                    marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
                        .unwrap()
                        .remove(0)
                        .1;
                let tps = plan_with_mesh(&job, Some(&turned)).unwrap();
                // the highest it cuts at, level
                let (s, c) = index.to_radians().sin_cos();
                let z: Vec<f64> = tps
                    .last()
                    .unwrap()
                    .moves
                    .iter()
                    .filter_map(|m| match m {
                        marcam::Move::Pose {
                            tip, feed: Some(_), ..
                        } => Some(s * tip[1] + c * tip[2]),
                        _ => None,
                    })
                    .collect();
                let high = z
                    .windows(2)
                    .filter(|w| (w[0] - w[1]).abs() < 1e-6)
                    .map(|w| w[0])
                    .fold(f64::MIN, f64::max);
                if faced {
                    assert!(high < top, "{name}: {high} for a rim at {top}");
                } else {
                    assert!(high > BAR - 1.1, "{name}: {high}");
                }
                let segs = marcam::sim::segments(&tps);
                let mut dx = marcam::dexel::Dexel::bar(BAR, 80.0, 0.4);
                let solid = marcam::dexel::ToolSolid {
                    radius: R,
                    ball: false,
                    height: 40.0,
                    cone: 0.0,
                    tip: 0.0,
                };
                let r = marcam::dexel::replay(&mut dx, &segs, &|_| Some(solid), 0.5, 0.5);
                assert!(
                    r.rapid_hits.is_empty(),
                    "{name}: {} rapid(s) through the bar",
                    r.rapid_hits.len()
                );
            }
        }
    }
}
