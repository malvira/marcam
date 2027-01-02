//! An operation planned on the stock the ones before it left is planned again when one of them
//! changes, also where that one ends as before (2027-01-02, machine safety): a rotary pocket with
//! Rest, 3D roughing on a block carried over from the setup before, a thread milled round a boss and
//! a rotary deburr kept the toolpath of the stock as it was, from the plan cache. Each here is
//! planned, the operation before it edited, and planned with the same cache: as from nothing.

use crate::common::root;
use marcam::{Job, Mesh, Move, PlanCache};
use serde_json::{json, Value};

const SETUP: &str = r#"
schema_version = "0.2"
name = "hub"

[[models]]
id = "part"
name = "finned_hub.stl"
kind = "mesh"
file = "finned_hub.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-3.175x12"

[[tools]]
number = 2
description = "V-bit 90"
kind = "vbit"
angle = 90.0
diameter = 4.0
flute_length = 2.0
stickout = 12.0

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000

[setups.stock]
shape = "cylinder"
radius = 14.0
length = 40.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
chuck = 8.0
"#;

fn jobs(text: &str, dir: &str) -> Vec<(String, Job)> {
    let dir = root().join(dir);
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(&dir).ok()).unwrap()
}

/// The moves of the last operation of the plan.
fn last(tps: &[marcam::Toolpath]) -> Vec<Move> {
    let m = &tps.last().unwrap().moves;
    let from = m
        .iter()
        .rposition(|m| matches!(m, Move::Operation { .. }))
        .unwrap();
    m[from..].to_vec()
}

/// `job` planned, then with `edit` made to its first operation, with the same cache: the plan must be
/// the one made from nothing; and the edit one the last operation's toolpath depends on.
fn same_as_fresh(what: &str, job: &Job, mesh: Option<&Mesh>, edit: impl Fn(&mut Value)) {
    let mut v = serde_json::to_value(job).unwrap();
    edit(&mut v["programs"][0]["operations"][0]);
    let mut edited: Job = serde_json::from_value(v).unwrap();
    edited.carried = job.carried.clone();
    let mut cache = PlanCache::new();
    let before = marcam::plan_with_mesh_cached(job, mesh, &mut cache).unwrap();
    let cached = marcam::plan_with_mesh_cached(&edited, mesh, &mut cache).unwrap();
    let fresh = marcam::plan_with_mesh(&edited, mesh).unwrap();
    assert!(
        last(&before) != last(&fresh),
        "{what}: the edit changes nothing of the last operation: the test says nothing"
    );
    assert!(
        last(&cached) == last(&fresh),
        "{what}: the toolpath of the stock before the edit ({} moves, {} planned from nothing)",
        last(&cached).len(),
        last(&fresh).len()
    );
    assert!(cached == fresh, "{what}: the whole plan");
}

fn rotary(ops: &str, ids: &str) -> (Job, Option<Mesh>) {
    let text = format!(
        "{SETUP}\n{ops}\n[[setups.outputs]]\nname = \"hub\"\ntitle = \"hub\"\nreset_a = false\noperations = {ids}\n"
    );
    let job = jobs(&text, "tests/fixtures").remove(0).1;
    let mesh = marcam::load_mesh(&job, &root().join("tests/fixtures")).unwrap();
    (job, mesh)
}

const ROUGH: &str = r#"
[[setups.operations]]
id = "op1"
type = "rotary_pocket"
tool = 1
x_range = [-28.0, -2.0]
a_range = [0.0, 360.0]
step_down = 1.0
stepover = 0.4
rest = false
feed = 500.0
plunge_feed = 150.0
"#;

/// A short pocket between the two: it ends where it did whatever the first one cuts.
const BETWEEN: &str = r#"
[[setups.operations]]
id = "between"
type = "rotary_pocket"
tool = 1
x_range = [-14.0, -3.0]
a_range = [0.0, 90.0]
step_down = 1.0
stepover = 0.4
min_radius = 12.5
rest = false
feed = 500.0
plunge_feed = 150.0
"#;

/// The first operation stops higher: it leaves material the last one has to take.
fn shallower(o: &mut Value) {
    o["min_radius"] = json!(12.0);
}

#[test]
fn a_rotary_pocket_with_rest_follows_the_stock() {
    let rest = ROUGH
        .replace("op1", "op2")
        .replace("rest = false", "rest = true");
    let (job, mesh) = rotary(
        &format!("{ROUGH}{BETWEEN}{rest}"),
        r#"["op1", "between", "op2"]"#,
    );
    same_as_fresh("rotary pocket, rest", &job, mesh.as_ref(), shallower);
}

#[test]
fn a_rotary_deburr_follows_the_stock() {
    let deburr = r#"
[[setups.operations]]
id = "op2"
type = "rotary_deburr"
tool = 2
x_range = [-30.0, -4.0]
depth = 0.3
min_angle = 45.0
sample_mm = 0.2
feed = 375.0
plunge_feed = 60.0
"#;
    let (job, mesh) = rotary(
        &format!("{ROUGH}{BETWEEN}{deburr}"),
        r#"["op1", "between", "op2"]"#,
    );
    // (the bar left standing over the edges, in the shank's way)
    same_as_fresh("rotary deburr", &job, mesh.as_ref(), |o| {
        o["min_radius"] = json!(13.5)
    });
}

#[test]
fn a_thread_round_a_boss_follows_the_block() {
    let dir = root().join("tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_block.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let job = jobs(&text, "tests/fixtures/op_tests").remove(0).1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    // the shoulder's pocket, the facing (which ends where it did), then the boss's thread
    let mut v = serde_json::to_value(&job).unwrap();
    let all = v["programs"][0]["operations"].as_array().unwrap().clone();
    let of = |k: &str| all.iter().find(|o| o["type"] == k).unwrap().clone();
    let mut thread = all
        .iter()
        .find(|o| o["type"] == "thread_mill" && o["internal"] == json!(false))
        .unwrap()
        .clone();
    thread["enabled"] = json!(true);
    let mut face = of("face");
    face["in_process"] = json!(false);
    v["programs"] = json!([v["programs"][0].clone()]);
    v["programs"][0]["operations"] = json!([of("pocket"), face, thread]);
    let job: Job = serde_json::from_value(v).unwrap();
    same_as_fresh("thread round a boss", &job, mesh.as_ref(), |o| {
        o["depth"] = json!(0.5);
        for r in o
            .get_mut("regions")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            r["depth"] = json!(0.5);
        }
    });
}

#[test]
fn roughing_on_a_carried_block_follows_the_stock() {
    let dir = root().join("tests/fixtures/rough_flats");
    let text = std::fs::read_to_string(dir.join("rough_flats.marcam.toml")).unwrap();
    for pattern in ["zigzag", "adaptive"] {
        let pocket = |id: &str, rect: &str, depth: f64| {
            format!("[[setups.operations]]\nid = \"{id}\"\ntype = \"pocket\"\ntool = 1\nrect = {rect}\ndepth = {depth}\nstep_down = 1.0\nstepover = 0.4\nin_process = false\nfeed = 600.0\nplunge_feed = 100.0\n\n")
        };
        let from = text.find("[[setups]]").unwrap();
        let one = &text[from..];
        let ops = one.find("[[setups.operations]]").unwrap();
        let first = format!(
            "{}{}[[setups.outputs]]\nname = \"a\"\ntitle = \"a\"\noperations = [\"p0\"]\n\n",
            &one[..ops],
            pocket("p0", "[1.0, 1.0, 6.0, 6.0]", 1.0)
        );
        let stock = one.find("[setups.stock]").unwrap();
        let holding = one.find("[setups.holding]").unwrap();
        let second = format!(
            "{}[setups.stock]\nshape = \"from_previous\"\n\n{}{}{}{}",
            one[..stock].replace("vise1", "vise2"),
            &one[holding..ops],
            pocket("p1", "[15.0, 10.0, 45.0, 30.0]", 4.0),
            pocket("p2", "[1.0, 1.0, 6.0, 6.0]", 2.0),
            one[ops..]
                .replace(
                    "pattern = \"adaptive\"",
                    &format!("pattern = \"{pattern}\"")
                )
                .replace(
                    "operations = [\"rough1\"]",
                    "operations = [\"p1\", \"p2\", \"rough1\"]"
                )
        );
        let mut js = jobs(
            &format!("{}{first}{second}", &text[..from]),
            "tests/fixtures/rough_flats",
        );
        let mesh = |j: &Job| marcam::load_mesh(j, &dir).ok().flatten();
        marcam::carry::carry_stock(&mut js, &mesh, None).unwrap();
        let job = &js[1].1;
        assert!(job.carried.is_some());
        same_as_fresh(
            &format!("roughing on a carried block, {pattern}"),
            job,
            mesh(job).as_ref(),
            |o| o["depth"] = json!(1.0),
        );
    }
}
