//! (Mar's impeller finish comparison, refinement 6) A finishing operation that leaves more than
//! 10% of its picked faces uncut says so in a warning (a check of its own, not planning's), and
//! never changes its toolpath. A groove
//! 10 mm wide with a floor at radius 6: a 3.175 ball cannot reach its roots, a 1 mm ball does.

use marcam::job::Job;
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn profile() -> Value {
    json!({"points": [[-34.0, 10.0], [-27.0, 10.0], [-27.0, 6.0], [-17.0, 6.0], [-17.0, 10.0], [-5.0, 10.0]],
        "beyond_front": 10.0})
}

/// The groove's floor (the cylinder at radius 6) on the revolved profile.
fn floor_id() -> String {
    floor_id_of(profile())
}

fn floor_id_of(profile: Value) -> String {
    let m = marcam::Mesh::revolve(&serde_json::from_value(profile).unwrap(), 720);
    let (regions, _) = marcam::geometry::face_regions(&m, 30.0);
    regions
        .iter()
        .find(|r| r.shape == "cylinder" && r.r[1] < 6.1)
        .expect("the floor")
        .id
        .clone()
}

/// A job with one program for each of `programs`: (tool diameter, operation as JSON) of tool 3, 4, ...
fn job(programs: &[(f64, Value)]) -> Job {
    job_with(programs, |_| {})
}

/// [`job`], with `edit` made to the job's JSON before it is read.
fn job_with(programs: &[(f64, Value)], edit: impl Fn(&mut Value)) -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["part"]["profile"] = profile();
    let mut progs = Vec::new();
    for (k, (d, op)) in programs.iter().enumerate() {
        let n = 3 + k as u32;
        v["tools"].as_array_mut().unwrap().push(json!({"number": n,
            "description": "ball", "kind": "ball", "diameter": d, "flute_length": 12.0}));
        let mut op = op.clone();
        op["tool"] = json!(n);
        progs.push(json!({"name": format!("p{k}"), "title": "p", "operations": [op]}));
    }
    v["programs"] = json!(progs);
    edit(&mut v);
    Job::from_json(&v.to_string()).unwrap()
}

fn one(d: f64, op: Value) -> Job {
    job(&[(d, op)])
}

fn parallel(faces: bool) -> Value {
    let mut o = json!({"type": "rotary_parallel", "tool": 3, "pattern": "spiral",
        "x_range": [-28.0, -16.0], "stepover_mm": 0.5, "stepover_deg": 10.0,
        "feed": 600.0, "plunge_feed": 100.0, "smoothing": 0.0});
    if faces {
        o["faces"] = json!([floor_id()]);
    }
    o
}

fn said(job: &Job) -> Vec<String> {
    let tps = marcam::plan(job).unwrap();
    marcam::rest_check::check(job, &tps, None)
        .iter()
        .map(|f| f.said())
        .collect()
}

#[test]
fn a_ball_too_big_for_the_root_warns() {
    let w = said(&one(3.175, parallel(true)));
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].starts_with("REST: rotary_parallel [op#0] leaves "),
        "{}",
        w[0]
    );
    assert!(w[0].contains("% of its picked faces uncut"), "{}", w[0]);
    assert_eq!(
        marcam::rest_check::plain(&w[0])
            .split(" leaves")
            .next()
            .unwrap(),
        "REST: rotary_parallel op 1"
    );
}

#[test]
fn a_small_enough_ball_does_not() {
    let w = said(&one(1.0, parallel(true)));
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn the_check_changes_no_move_and_no_note() {
    let j = one(3.175, parallel(true));
    let tps = marcam::plan(&j).unwrap();
    let before = serde_json::to_string(&tps).unwrap();
    let f = marcam::rest_check::check(&j, &tps, None);
    assert_eq!(f.len(), 1);
    assert_eq!(serde_json::to_string(&tps).unwrap(), before);
    // (planning does not run it: not in the toolpaths' notes, so not in the NC header)
    assert!(!before.contains("uncut"), "a note in the plan");
    let again = serde_json::to_string(&marcam::plan(&j).unwrap()).unwrap();
    assert_eq!(again, before);
}

#[test]
fn no_picks_and_roughing_do_not_warn() {
    assert!(said(&one(3.175, parallel(false))).is_empty());
    let rough = json!({"type": "rotary_rough", "tool": 3, "x_range": [-28.0, -16.0],
        "step_down": 1.0, "step_x": 1.0, "leave_radial": 0.5, "feed": 400.0, "plunge_feed": 100.0});
    assert!(said(&one(3.175, rough)).is_empty());
}

#[test]
fn stock_left_on_purpose_is_not_checked() {
    for (k, v) in [("leave_radial", 0.2), ("leave_axial", 0.2)] {
        let mut o = parallel(true);
        o[k] = json!(v);
        assert!(said(&one(3.175, o)).is_empty(), "{k}");
    }
    // (a hair of leave is still checked)
    let mut o = parallel(true);
    o["leave_radial"] = json!(0.01);
    assert_eq!(said(&one(3.175, o)).len(), 1);
}

#[test]
fn a_later_smaller_ball_in_another_output_clears_it() {
    let j = job(&[(3.175, parallel(true)), (1.0, parallel(true))]);
    let w = said(&j);
    assert!(w.is_empty(), "{w:?}");
    // (and the big ball alone, in either order of the outputs' names, still warns)
    assert_eq!(said(&job(&[(3.175, parallel(true))])).len(), 1);
}

#[test]
fn the_same_on_every_thread_count_and_kept_by_the_cache() {
    let j = one(3.175, parallel(true));
    let tps = marcam::plan(&j).unwrap();
    let all = marcam::rest_check::check(&j, &tps, None);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let single = pool.install(|| marcam::rest_check::check(&j, &tps, None));
    assert_eq!(all, single);
    assert_eq!(all, marcam::rest_check::check(&j, &tps, None));
    // (the cache: the same answer again, and another job's own)
    let mut cache = marcam::CheckCache::new();
    let first = marcam::rest_check::check_cached(&j, &tps, None, &mut cache, "s1");
    assert!(first.key.is_some());
    let a = first.said.clone().expect("measured");
    assert_eq!(a.len(), 1);
    assert_eq!(
        marcam::rest_check::cached(&j, &tps, None, &cache, "s1"),
        first
    );
    let small = one(1.0, parallel(true));
    let stps = marcam::plan(&small).unwrap();
    let l = marcam::rest_check::check_cached(&small, &stps, None, &mut cache, "s1");
    assert_eq!(l.said, Some(Vec::new()));
    assert_ne!(l.key, first.key);
}

#[test]
fn a_renamed_output_keeps_its_warning() {
    let j = one(3.175, parallel(true));
    let tps = marcam::plan(&j).unwrap();
    let mut cache = marcam::CheckCache::new();
    let a = marcam::rest_check::check_cached(&j, &tps, None, &mut cache, "s1");
    assert_eq!(a.said.as_ref().unwrap()[0].program, "p0");
    // (the same toolpaths under another name: the answer is kept, and names it as it is now)
    let r = job_with(&[(3.175, parallel(true))], |v| {
        v["programs"][0]["name"] = json!("renamed");
    });
    let rtps = marcam::plan(&r).unwrap();
    let b = marcam::rest_check::cached(&r, &rtps, None, &cache, "s1");
    assert_eq!(b.key, a.key);
    let said = b.said.expect("a hit");
    assert_eq!((said[0].index, said[0].program.as_str()), (0, "renamed"));
    assert_eq!(said[0].text, a.said.unwrap()[0].text);
}

fn rough() -> Value {
    json!({"type": "rotary_rough", "tool": 3, "x_range": [-28.0, -16.0],
        "step_down": 2.0, "step_x": 2.0, "sample_deg": 15.0, "feed": 400.0, "plunge_feed": 100.0})
}

fn found(job: &Job) -> Vec<marcam::rest_check::Found> {
    let tps = marcam::plan(job).unwrap();
    marcam::rest_check::check(job, &tps, None)
}

#[test]
fn the_leave_boundary_is_at_0_05() {
    let with = |v: f64| {
        let mut o = parallel(true);
        o["leave_radial"] = json!(v);
        said(&one(3.175, o)).len()
    };
    assert_eq!(with(0.04), 1);
    assert_eq!(with(0.05), 0);
}

#[test]
fn the_warning_is_on_the_right_program_and_operation() {
    // (a roughing in the first output, the finish in the second)
    let j = job(&[(3.175, rough()), (6.0, parallel(true))]);
    let f = found(&j);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!((f[0].program.as_str(), f[0].op), ("p1", 1));
    assert!(
        f[0].said().contains("rotary_parallel [op#1]"),
        "{}",
        f[0].said()
    );
    // (stock was cut there: the reach is the trouble, not nothing cutting)
    assert!(!f[0].said().contains("nothing cuts"), "{}", f[0].said());
}

#[test]
fn nothing_cut_round_it_says_so() {
    // (the ball runs over a fifth of the floor only: the rest is all stock)
    let mut o = parallel(true);
    o["x_range"] = json!([-28.0, -25.0]);
    let f = found(&one(3.175, o));
    assert_eq!(f.len(), 1);
    assert!(f[0].said().contains("nothing cuts here"), "{}", f[0].said());
}

#[test]
fn either_order_of_the_outputs_is_cleared() {
    for order in [[3.175, 1.0], [1.0, 3.175]] {
        let j = job(&[(order[0], parallel(true)), (order[1], parallel(true))]);
        assert!(found(&j).is_empty(), "{order:?}");
    }
}

#[test]
fn an_adaptive_finish_is_checked_too() {
    let o = json!({"type": "rotary_adaptive_finish", "tool": 3, "x_range": [-28.0, -16.0],
        "faces": [floor_id()], "feed": 600.0, "plunge_feed": 100.0});
    let f = found(&one(3.175, o));
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].kind, "rotary_adaptive_finish");
}

#[test]
fn the_key_is_geometry_only() {
    let key = |j: &Job| {
        let tps = marcam::plan(j).unwrap();
        marcam::rest_check::key(j, &tps, None)
    };
    let base = key(&one(3.175, parallel(true)));
    // a feed, a name: hit
    let mut o = parallel(true);
    o["feed"] = json!(900.0);
    o["name"] = json!("another name");
    assert_eq!(key(&one(3.175, o)), base);
    assert_eq!(
        key(&job_with(&[(3.175, parallel(true))], |v| v["programs"]
            [0]["title"] =
            json!("t"))),
        base
    );
    // the tool, the stock, the part, the picks, a leave: miss
    assert_ne!(key(&one(3.0, parallel(true))), base);
    assert_ne!(
        key(&job_with(&[(3.175, parallel(true))], |v| v["stock"]
            ["radius"] =
            json!(13.0))),
        base
    );
    let mut moved = profile();
    moved["points"][5][1] = json!(9.5);
    let mut o = parallel(true);
    o["faces"] = json!([floor_id_of(moved.clone())]);
    assert_ne!(
        key(&job_with(&[(3.175, o)], |v| v["part"]["profile"] = moved.clone())),
        base
    );
    let mut o = parallel(true);
    o["leave_radial"] = json!(0.01);
    assert_ne!(key(&one(3.175, o)), base);
}
