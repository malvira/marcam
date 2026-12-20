//! The gouge and collision checks taken up where the run before checked the same moves
//! (`marcam::CheckCache`): after every kind of edit, the reports are exactly those of a check
//! from the start, and the edits that leave operations as they were check only from the first
//! one changed.

use marcam::{CheckCache, Job, Mesh, Toolpath};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn jobs_of(text: &str, dir: &Path) -> Vec<(String, Job, Option<Mesh>)> {
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(dir).ok()).unwrap();
    let part = |j: &Job| marcam::load_mesh(j, dir).ok().flatten();
    marcam::carry::carry_stock(&mut jobs, &part, None).unwrap();
    jobs.into_iter()
        .map(|(id, job)| {
            let mesh = marcam::load_mesh(&job, dir).unwrap();
            (id, job, mesh)
        })
        .collect()
}

fn with(job: &Job, f: impl FnOnce(&mut Value)) -> Job {
    let carried = job.carried.clone();
    let mut v = serde_json::to_value(job).unwrap();
    f(&mut v);
    let mut j: Job = serde_json::from_value(v).unwrap();
    j.carried = carried;
    j.stock_x = job.stock_x;
    j
}

/// The operation `at` (0: the first, -1: the last enabled) with its first stepping field
/// 0.9 as large.
fn edit_op(job: &Job, last: bool) -> Option<Job> {
    let n: usize = job.programs.iter().map(|p| p.operations.len()).sum();
    let want = if last { n - 1 } else { 0 };
    let mut done = false;
    let j = with(job, |v| {
        let mut k = 0;
        for p in v["programs"].as_array_mut().unwrap() {
            for o in p["operations"].as_array_mut().unwrap() {
                if k == want {
                    for f in [
                        "stepover",
                        "step_x",
                        "stepover_mm",
                        "stepover_deg",
                        "step_down",
                        "finish",
                        "stepdown",
                        "depth",
                        "pitch",
                    ] {
                        if let Some(x) = o[f].as_f64().filter(|x| *x != 0.0) {
                            o[f] = json!(x * 0.9);
                            done = true;
                            break;
                        }
                    }
                }
                k += 1;
            }
        }
    });
    done.then_some(j)
}

fn plan(job: &Job, mesh: Option<&Mesh>) -> Option<Vec<Toolpath>> {
    marcam::plan_with_mesh(job, mesh).ok()
}

/// Checked fresh and with the cache: the same, every bit; (taken up, from the start).
fn check(
    name: &str,
    job: &Job,
    mesh: Option<&Mesh>,
    tps: &[Toolpath],
    cache: &mut CheckCache,
) -> ((usize, usize), usize) {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let fresh_g = marcam::gouge_check(job, tps, mesh).unwrap();
    let fresh_c = marcam::collision_check(job, tps, &m.post);
    cache.take_counts();
    let kept_g = marcam::gouge_check_cached(job, tps, mesh, cache).unwrap();
    let kept_c = marcam::collision_check_cached(job, tps, &m.post, cache);
    assert_eq!(
        format!("{fresh_g:?}"),
        format!("{kept_g:?}"),
        "{name}: gouge check"
    );
    assert_eq!(
        format!("{fresh_c:?}"),
        format!("{kept_c:?}"),
        "{name}: collision check"
    );
    let found = fresh_g.iter().filter(|g| g.max_depth > 0.0).count()
        + fresh_c
            .iter()
            .flatten()
            .map(|c| c.count + c.near)
            .sum::<usize>();
    (cache.take_counts(), found)
}

/// Every example's setups, an indexed knob, and the knob in a short holder (collisions).
fn cases() -> Vec<(String, Job, Option<Mesh>)> {
    let mut all = Vec::new();
    for dir in std::fs::read_dir(root().join("examples"))
        .unwrap()
        .flatten()
    {
        let d = dir.path();
        for f in std::fs::read_dir(&d).unwrap().flatten() {
            let p = f.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".marcam.toml") {
                continue;
            }
            for (id, job, mesh) in jobs_of(&std::fs::read_to_string(&p).unwrap(), &d) {
                all.push((format!("{name}/{id}"), job, mesh));
            }
        }
    }
    let dir = root().join("examples/knob");
    let v = json!({
        "schema_version": "0.2", "name": "indexed",
        "models": [{"id": "part", "name": "knob.stl", "kind": "mesh", "file": "knob.stl", "axis": "x"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 12.0},
            {"number": 3, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 6.0,
             "stickout": 8.0, "holder_diameter": 16.0}
        ],
        "setups": [{"id": "s1", "name": "4th", "kind": "rotary", "machine": "makera-z1-4axis", "clearance": 3.0,
            "part": ["part"], "spindle_rpm": 12000,
            "stock": {"shape": "cylinder", "radius": 12.5, "length": 60.0},
            "holding": {"kind": "rotary_chuck", "tailstock": false},
            "operations": [
                {"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-21.0, 0.0], "y_range": [-13.0, 13.0],
                 "stepover": 1.2, "sample": 0.5, "step_down": 3.0, "floor": 0.0, "leave_z": 0.2, "leave_xy": 0.0,
                 "pattern": "adaptive", "index_count": 3, "feed": 600.0, "plunge_feed": 60.0, "ramp_angle": 3.0},
                {"id": "op2", "type": "rotary_parallel", "tool": 3, "pattern": "line", "x_range": [-21.0, 0.6],
                 "a_range": [0.0, 360.0], "stepover_deg": 6.0, "sample_mm": 0.3, "sample_deg": 4.0, "leave": 0.0,
                 "tolerance": 0.01, "min_radius": 0.0, "clean_walls": true, "feed": 400.0, "plunge_feed": 60.0, "ramp_angle": 30.0},
                {"id": "op3", "type": "rotary_parallel", "tool": 3, "pattern": "spiral", "x_range": [0.5, -20.0],
                 "a_range": [0.0, 360.0], "stepover_mm": 0.8, "sample_mm": 0.3, "sample_deg": 6.0, "leave": 0.0,
                 "tolerance": 0.01, "min_radius": 0.0, "clean_walls": true, "feed": 300.0, "plunge_feed": 60.0, "ramp_angle": 30.0}
            ],
            "outputs": [{"name": "all", "title": "all", "operations": ["op1", "op2", "op3"]}]}]
    });
    let (_, job, mesh) = jobs_of(&v.to_string(), &dir).remove(0);
    all.push(("indexed knob, short holder".into(), job, mesh));
    all
}

/// The last case alone, its last operation edited: what the holder hits there is found from
/// the stock taken up (`MARCAM_CHECK_DEBUG` prints the counts).
#[test]
fn a_last_operation_edit_with_collisions_in_it() {
    let (name, job, mesh) = cases().pop().unwrap();
    let mesh = mesh.as_ref();
    let tps = plan(&job, mesh).unwrap();
    let mut cache = CheckCache::new();
    let (c0, f0) = check(&name, &job, mesh, &tps, &mut cache);
    let j = edit_op(&job, true).unwrap();
    let t = plan(&j, mesh).unwrap();
    let (c1, f1) = check(&format!("{name} last op"), &j, mesh, &t, &mut cache);
    if std::env::var("MARCAM_CHECK_DEBUG").is_ok() {
        eprintln!("cold {c0:?} found {f0}; last op {c1:?} found {f1}");
    }
    assert!(f1 > 0, "nothing found after the edit");
    assert!(c1.0 >= 3, "{c1:?}");
}

#[test]
fn checks_taken_up_are_the_same_as_fresh_after_every_kind_of_edit() {
    let all = cases();
    assert!(all.len() >= 8, "{}", all.len());
    let (mut found, mut taken) = (0, 0);
    for (name, job, mesh) in &all {
        let mesh = mesh.as_ref();
        let Some(tps) = plan(job, mesh) else {
            continue;
        };
        let mut cache = CheckCache::new();
        // cold: nothing to take up
        let (c, f) = check(&format!("{name} cold"), job, mesh, &tps, &mut cache);
        found += f;
        assert_eq!(c.0, 0, "{name} cold: {c:?}");
        // the same moves again: the end taken up
        let (c, _) = check(&format!("{name} again"), job, mesh, &tps, &mut cache);
        assert_eq!(c.1, 0, "{name} again: {c:?}");
        // the last operation edited: taken up before it
        if let Some(j) = edit_op(job, true) {
            if let Some(t) = plan(&j, mesh) {
                let (c, _) = check(&format!("{name} last op"), &j, mesh, &t, &mut cache);
                if t != tps
                    && job
                        .programs
                        .iter()
                        .map(|p| p.operations.len())
                        .sum::<usize>()
                        > 1
                {
                    taken += usize::from(c.0 > 0);
                }
            }
        }
        // the first operation edited
        if let Some(j) = edit_op(job, false) {
            if let Some(t) = plan(&j, mesh) {
                check(&format!("{name} first op"), &j, mesh, &t, &mut cache);
            }
        }
        // back to the original (the marks of the edit before, none of its own)
        check(&format!("{name} back"), job, mesh, &tps, &mut cache);
        // the tools' holders shorter and wider: the same moves, other bodies
        let j = with(job, |v| {
            for t in v["tools"].as_array_mut().unwrap() {
                let fl = t["flute_length"].as_f64().unwrap_or(10.0);
                t["stickout"] = json!(fl + 0.5);
                t["holder_diameter"] = json!(30.0);
            }
        });
        let (c, f) = check(&format!("{name} holders"), &j, mesh, &tps, &mut cache);
        found += f;
        assert_eq!(c.0, 0, "{name} holders: {c:?}");
        // a tool thinner: other moves
        let j = with(job, |v| {
            if let Some(t) = v["tools"].as_array_mut().unwrap().first_mut() {
                if let Some(d) = t["diameter"].as_f64() {
                    t["diameter"] = json!(d * 0.9);
                }
            }
        });
        if let Some(t) = plan(&j, mesh) {
            check(&format!("{name} tool"), &j, mesh, &t, &mut cache);
        }
        // the part moved a hair: the same moves checked against another part
        if let Some(m) = mesh {
            let mut moved = m.clone();
            for t in &mut moved.triangles {
                for p in t {
                    p[0] += 0.05;
                }
            }
            check(&format!("{name} part"), job, Some(&moved), &tps, &mut cache);
            if let Some(t) = plan(job, Some(&moved)) {
                check(
                    &format!("{name} part, planned"),
                    job,
                    Some(&moved),
                    &t,
                    &mut cache,
                );
            }
        }
    }
    // (the cases do find things to report, and last-operation edits are taken up)
    assert!(found > 0, "nothing found in any case");
    assert!(taken >= 2, "{taken}");
}
