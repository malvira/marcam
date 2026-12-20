//! Planning on several threads (`marcam::prefetch`): the toolpaths, warnings, refusals and the
//! checks after them are the same, bit for bit, on 1, 3 and 7 threads, for every example and
//! for the operations that ask ahead (rotary flowline, rotary parallel in its patterns,
//! adaptive finish, the gouge check); and the answers asked ahead are the ones used.

use marcam::prefetch::on_threads;
use marcam::{Job, Mesh};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn jobs_of(text: &str, dir: &Path) -> Vec<(String, Job, Option<Mesh>)> {
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(dir).ok())
        .unwrap()
        .into_iter()
        .map(|(id, job)| {
            let mesh = marcam::load_mesh(&job, dir).unwrap();
            (id, job, mesh)
        })
        .collect()
}

/// Planned, gouge-checked and collision-checked as `plan_and_post` does, on `n` threads: the
/// plan as JSON (or the refusal), the reports as their debug text (every bit of each f64).
fn run(n: usize, job: &Job, mesh: Option<&Mesh>) -> (String, String, String) {
    on_threads(n, || run_here(job, mesh))
}

/// [`run`] on this thread (and the threads it is given).
fn run_here(job: &Job, mesh: Option<&Mesh>) -> (String, String, String) {
    let scope = marcam::index_cache::scope();
    let tps = match marcam::plan_with_mesh(job, mesh) {
        Ok(t) => t,
        Err(e) => return (format!("refused: {e}"), String::new(), String::new()),
    };
    let gouge = marcam::gouge_check(job, &tps, mesh).unwrap();
    drop(scope);
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let coll = marcam::collision_check(job, &tps, &m.post).unwrap();
    (
        serde_json::to_string(&tps).unwrap(),
        format!("{gouge:?}"),
        format!("{coll:?}"),
    )
}

fn same_on_1_3_7(name: &str, job: &Job, mesh: Option<&Mesh>) -> String {
    let one = run(1, job, mesh);
    for n in [3, 7] {
        let many = run(n, job, mesh);
        assert!(one.0 == many.0, "{name}: toolpaths differ on {n} threads");
        assert_eq!(one.1, many.1, "{name}: gouge check on {n} threads");
        assert_eq!(one.2, many.2, "{name}: collision check on {n} threads");
    }
    one.0
}

#[test]
fn every_example_plans_the_same_on_1_3_and_7_threads() {
    let mut n = 0;
    for dir in std::fs::read_dir(root().join("examples"))
        .unwrap()
        .flatten()
    {
        let d = dir.path();
        for f in std::fs::read_dir(&d).unwrap().flatten() {
            let p = f.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !(name.ends_with(".marcam.toml") || name.ends_with(".job.json")) {
                continue;
            }
            for (id, job, mesh) in jobs_of(&std::fs::read_to_string(&p).unwrap(), &d) {
                same_on_1_3_7(&format!("{name}/{id}"), &job, mesh.as_ref());
                n += 1;
            }
        }
    }
    assert!(n >= 7, "{n}");
}

/// A hub with four fins twisting round it (as tests/rotary_flowline.rs): the blades of an
/// impeller, simplified.
fn finned() -> Mesh {
    let quad = |t: &mut Vec<[[f64; 3]; 3]>, p: [[f64; 3]; 4]| {
        t.push([p[0], p[1], p[2]]);
        t.push([p[0], p[2], p[3]]);
    };
    let mut t = Vec::new();
    let n = 72;
    let at = |x: f64, r: f64, th: f64| [x, r * th.cos(), r * th.sin()];
    for i in 0..n {
        let (a0, a1) = (
            i as f64 * std::f64::consts::TAU / n as f64,
            (i + 1) as f64 * std::f64::consts::TAU / n as f64,
        );
        quad(
            &mut t,
            [
                at(-30.0, 6.0, a0),
                at(-30.0, 6.0, a1),
                at(0.0, 6.0, a1),
                at(0.0, 6.0, a0),
            ],
        );
    }
    for k in 0..4 {
        for j in 0..60 {
            let (x0, x1) = (-30.0 + j as f64 * 0.5, -30.0 + (j + 1) as f64 * 0.5);
            let th = |x: f64| (90.0 * k as f64 + 2.0 * (x + 30.0)).to_radians();
            let c = |x: f64, r: f64, v: f64| {
                let a = th(x);
                [x, r * a.cos() - v * a.sin(), r * a.sin() + v * a.cos()]
            };
            for (r0, r1, v0, v1) in [(6.0, 12.0, -1.0, -1.0), (12.0, 12.0, -1.0, 1.0)] {
                quad(
                    &mut t,
                    [c(x0, r0, v0), c(x0, r1, v1), c(x1, r1, v1), c(x1, r0, v0)],
                );
            }
            quad(
                &mut t,
                [
                    c(x1, 6.0, 1.0),
                    c(x1, 12.0, 1.0),
                    c(x0, 12.0, 1.0),
                    c(x0, 6.0, 1.0),
                ],
            );
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// The knob's job with a ball, and `ops` (each with tool 3 unless it says).
fn rotary_job(ops: Vec<Value>) -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["stock"] = json!({"radius": 13.0, "length": 40.0});
    v["tools"].as_array_mut().unwrap().push(
        json!({"number": 3, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 12.0}),
    );
    v["programs"] = json!([{"name": "p", "title": "p", "operations": ops}]);
    Job::from_json(&v.to_string()).unwrap()
}

fn flowline(extra: Value) -> Value {
    let mut op = json!({"type": "rotary_flowline", "tool": 3, "x_range": [-28.0, -2.0],
        "stepover_mm": 0.5, "feed": 600.0, "plunge_feed": 100.0, "smoothing": 0.0});
    for (k, x) in extra.as_object().unwrap() {
        op[k] = x.clone();
    }
    op
}

fn parallel(pattern: &str, extra: Value) -> Value {
    let mut op = json!({"type": "rotary_parallel", "tool": 3, "pattern": pattern, "x_range": [-29.0, -1.0],
        "a_range": [0.0, 360.0], "stepover_deg": 5.0, "stepover_mm": 0.6, "sample_mm": 0.3, "sample_deg": 3.0,
        "tolerance": 0.01, "min_radius": 0.0, "feed": 500.0, "plunge_feed": 80.0});
    for (k, x) in extra.as_object().unwrap() {
        op[k] = x.clone();
    }
    op
}

#[test]
fn rotary_finishing_plans_the_same_on_1_3_and_7_threads() {
    let mesh = finned();
    let cases = [
        ("flowline", vec![flowline(json!({}))]),
        (
            "flowline, sector",
            vec![flowline(json!({"span": "sector"}))],
        ),
        (
            "flowline, both sides",
            vec![flowline(json!({"sides": "both"}))],
        ),
        ("parallel along", vec![parallel("along", json!({}))]),
        (
            "parallel along, lead in",
            vec![parallel("along", json!({"lead_in": 0.5}))],
        ),
        (
            "parallel around, clean walls",
            vec![parallel("around", json!({"clean_walls": true}))],
        ),
        ("parallel circular", vec![parallel("circular", json!({}))]),
        (
            "parallel circular, part way round",
            vec![parallel("circular", json!({"a_range": [20.0, 200.0]}))],
        ),
        (
            "along then flowline",
            vec![
                parallel("along", json!({"stepover_deg": 12.0})),
                flowline(json!({})),
            ],
        ),
    ];
    for (name, ops) in cases {
        let job = rotary_job(ops);
        let out = same_on_1_3_7(name, &job, Some(&mesh));
        assert!(!out.starts_with("refused"), "{name}: {out}");
    }
}

#[test]
fn a_refusal_as_too_fine_is_the_same_on_1_3_and_7_threads() {
    let mesh = finned();
    // (just past the budget: the work counted the same, however it is shared out)
    let job = rotary_job(vec![flowline(
        json!({"stepover_mm": 0.0004, "sample_mm": 0.02}),
    )]);
    let out = same_on_1_3_7("flowline far too fine", &job, Some(&mesh));
    assert!(
        out.starts_with("refused") && out.contains("too fine"),
        "{out}"
    );
}

/// The dome grid of tests/adaptive_finish.rs: roughed, then finished adaptively at `finish`.
fn domes(finish: f64) -> (Job, Option<Mesh>) {
    let d = root().join("tests/fixtures/dome_grid");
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
            "part": ["part"], "spindle_rpm": 12000,
            "operations": [
                {"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
                 "stepover": 1.2, "sample": 0.3, "step_down": 1.0, "floor": -6.0, "leave_z": 0.2, "leave_xy": 0.2,
                 "pattern": "zigzag", "direction": "climb", "feed": 600.0, "plunge_feed": 60.0},
                {"id": "op2", "type": "adaptive_finish", "tool": 2, "x_range": [-39.0, 39.0], "y_range": [-32.0, 32.0],
                 "finish": finish, "floor": -6.0, "feed": 600.0, "plunge_feed": 60.0},
            ],
            "outputs": [{"name": "dome", "title": "dome", "operations": ["op1", "op2"]}]
        }]
    });
    let (_, job, mesh) = jobs_of(&project.to_string(), &d).remove(0);
    (job, mesh)
}

#[test]
fn adaptive_finishing_plans_the_same_on_1_3_and_7_threads() {
    let (job, mesh) = domes(0.6);
    let out = same_on_1_3_7("adaptive finish", &job, mesh.as_ref());
    assert!(!out.starts_with("refused"), "{out}");
}

#[test]
fn the_answers_asked_ahead_are_the_ones_used() {
    let mesh = finned();
    for (name, op) in [
        ("flowline", flowline(json!({}))),
        ("parallel along", parallel("along", json!({}))),
        ("parallel circular", parallel("circular", json!({}))),
    ] {
        let job = rotary_job(vec![op]);
        let (hit, missed) = on_threads(4, || {
            let _scope = marcam::index_cache::scope();
            marcam::prefetch::counts();
            marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
            marcam::prefetch::counts()
        });
        assert!(hit > 1000, "{name}: {hit} answered, {missed} asked");
        assert!(missed * 50 < hit, "{name}: {hit} answered, {missed} asked");
    }
}

/// Planned by `n` engines in step (marcam::prefetch::Pool, as the browser's workers plan), each
/// on its own thread with one thread for itself: what the first (the planner) made.
fn in_step(n: usize, job: &Job, mesh: Option<&Mesh>) -> (String, String, String) {
    use std::collections::HashMap;
    use std::sync::{Arc, Condvar, Mutex};
    type Hub = (Mutex<HashMap<u64, Vec<Vec<u8>>>>, Condvar);
    let hub: Arc<Hub> = Arc::new((Mutex::new(HashMap::new()), Condvar::new()));
    std::thread::scope(|s| {
        let all: Vec<_> = (0..n)
            .map(|i| {
                let hub = hub.clone();
                s.spawn(move || {
                    on_threads(1, || {
                        let sync = move |stage: u64, mine: &[u8]| {
                            let (m, cv) = &*hub;
                            let mut g = m.lock().unwrap();
                            g.entry(stage).or_default().push(mine.to_vec());
                            cv.notify_all();
                            while g[&stage].len() < n {
                                g = cv.wait(g).unwrap();
                            }
                            g[&stage].concat()
                        };
                        let pool = marcam::prefetch::Pool::new(i, n, Box::new(sync));
                        let (out, hits) = marcam::prefetch::with_pool(pool, || {
                            marcam::prefetch::counts();
                            let out = run_here(job, mesh);
                            (out, marcam::prefetch::counts().0)
                        });
                        // (the answers handed over used: not planned alone)
                        assert!(hits > 1000, "engine {i}: {hits} answered");
                        out
                    })
                })
            })
            .collect();
        all.into_iter().map(|h| h.join().unwrap()).next().unwrap()
    })
}

#[test]
fn engines_planning_in_step_plan_the_same_as_one() {
    let mesh = finned();
    for (name, ops) in [
        ("flowline", vec![flowline(json!({}))]),
        ("parallel circular", vec![parallel("circular", json!({}))]),
    ] {
        let job = rotary_job(ops);
        let one = run(1, &job, Some(&mesh));
        let step = in_step(3, &job, Some(&mesh));
        assert!(one.0 == step.0, "{name}: toolpaths differ in step");
        assert_eq!(one.1, step.1, "{name}: gouge check in step");
        assert_eq!(one.2, step.2, "{name}: collision check in step");
    }
    let (job, mesh) = domes(0.6);
    let one = run(1, &job, mesh.as_ref());
    let step = in_step(3, &job, mesh.as_ref());
    assert!(one.0 == step.0, "adaptive finish: toolpaths differ in step");
    assert_eq!(one.1, step.1, "adaptive finish: gouge check in step");
}
