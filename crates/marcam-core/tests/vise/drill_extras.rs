//! (Kiri:Moto set, K7) Drilling's extras on the op test part `kiri_set`'s two 4 mm
//! through-holes (in the pocket's floor), from the uncut block's top: mark only (a spot to a set
//! depth, no pecks) and a dwell at the bottom (G4 in the moves, G82 in a canned cycle).

use crate::op_parts;

use marcam::toolpath::Move;
use serde_json::{json, Value};

const HOLES: [[f64; 2]; 2] = [[27.0, 21.0], [45.0, 21.0]];
const TOP: f64 = 0.0;
const DEPTH: f64 = 18.0;

fn project(machine: &str, drill: Value) -> Value {
    json!({
        "schema_version": "0.2",
        "name": "kiri_set",
        "models": [{"id": "part", "kind": "mesh", "file": "kiri_set.stl", "name": "kiri_set.stl",
                     "axis": "x", "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "drill-3"}],
        "setups": [{
            "id": "setup1", "kind": "vise", "name": "vise", "machine": machine,
            "holding": {"kind": "vise", "tailstock": false}, "part": ["part"],
            "post": {"zero": {"at": ["min", "min", "max"], "on": "stock"}},
            "spindle_rpm": 12000, "clearance": 3.0,
            "stock": {"shape": "box", "min": [0.0, 0.0, -22.0], "max": [72.0, 60.0, 0.0]},
            "operations": [drill],
            "outputs": [{"name": "test", "title": "test", "operations": ["op1"]}],
        }],
        "test_setup": "setup1",
    })
}

fn drill(extra: Value) -> Value {
    let mut o = json!({"id": "op1", "type": "drill", "tool": 1, "points": HOLES,
        "top": TOP, "depth": DEPTH, "peck": 5.0, "retract": 1.0, "feed": 120.0});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}

fn lowest(r: &op_parts::Run) -> f64 {
    r.tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter_map(|m| match m {
            Move::Line3 { z, .. } => Some(*z),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min)
}

fn feeds_down(r: &op_parts::Run) -> usize {
    r.tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter(|m| matches!(m, Move::Line3 { .. }))
        .count()
}

#[test]
fn mark_only_spots_each_hole_in_one_pass() {
    let full = op_parts::run(&project("makera-z1-4axis", drill(json!({}))));
    op_parts::assert_clean(&full, "the holes", 0.02);
    assert!((lowest(&full) - (TOP - DEPTH)).abs() < 1e-6);
    // pecked: four feeds down each hole
    assert_eq!(feeds_down(&full), 8);
    let mark = op_parts::run(&project("makera-z1-4axis", drill(json!({"mark": 0.8}))));
    op_parts::assert_clean(&mark, "mark only", 0.02);
    assert!(
        (lowest(&mark) - (TOP - 0.8)).abs() < 1e-6,
        "{}",
        lowest(&mark)
    );
    // one feed down each, the peck set or not
    assert_eq!(feeds_down(&mark), 2);
    println!(
        "holes: {:.1} s, {} lines; marked: {:.1} s, {} lines",
        full.secs, full.lines, mark.secs, mark.lines
    );
    assert!(mark.secs < full.secs);
}

#[test]
fn a_dwell_at_the_bottom_as_g4_or_g82() {
    let plain = op_parts::run(&project("makera-z1-4axis", drill(json!({"peck": 0.0}))));
    // the moves: a dwell after each bottom, G4 P1.5 in the program, the time 3 s more
    let d = op_parts::run(&project(
        "makera-z1-4axis",
        drill(json!({"peck": 0.0, "dwell": 1.5})),
    ));
    op_parts::assert_clean(&d, "dwell", 0.02);
    let dwells: Vec<f64> = d
        .tps
        .iter()
        .flat_map(|t| t.moves.windows(2))
        .filter_map(|w| match (&w[0], &w[1]) {
            (Move::Line3 { z, .. }, Move::Dwell { s }) => {
                assert!((z - (TOP - DEPTH)).abs() < 1e-6, "a dwell at {z}");
                Some(*s)
            }
            (_, Move::Dwell { .. }) => panic!("a dwell not after a feed down"),
            _ => None,
        })
        .collect();
    assert_eq!(dwells, vec![1.5, 1.5]);
    assert_eq!(d.nc[0].matches("G4 P1.5").count(), 2, "{}", d.nc[0]);
    assert!(
        (d.secs - plain.secs - 3.0).abs() < 0.2,
        "{} vs {}",
        d.secs,
        plain.secs
    );
    // a canned cycle: G82 with P, no G4; the verifier reads it, the estimate counts it
    let c = op_parts::run(&project(
        "linuxcnc-4axis",
        drill(json!({"peck": 0.0, "dwell": 1.5, "canned": true})),
    ));
    // (a short program: the cycle is two lines)
    assert!(
        c.issues.is_empty() && c.gouge <= 0.02,
        "{:?} {}",
        c.issues,
        c.gouge
    );
    let g82: Vec<&str> = c.nc[0].lines().filter(|l| l.contains("G82")).collect();
    assert_eq!(g82.len(), 2, "{}", c.nc[0]);
    assert!(g82.iter().all(|l| l.contains(" P1.5")), "{g82:?}");
    assert!(!c.nc[0].contains("G4 P1.5"));
    let cp = op_parts::run(&project(
        "linuxcnc-4axis",
        drill(json!({"peck": 0.0, "canned": true})),
    ));
    assert!(cp.nc[0].contains("G81"));
    assert!(
        (c.secs - cp.secs - 3.0).abs() < 0.2,
        "{} vs {}",
        c.secs,
        cp.secs
    );
    // pecks and a dwell: G83 has none, so the moves
    let pd = op_parts::run(&project(
        "linuxcnc-4axis",
        drill(json!({"dwell": 1.5, "canned": true})),
    ));
    op_parts::assert_clean(&pd, "pecks and a dwell", 0.02);
    assert!(!pd.nc[0].contains("G83") && !pd.nc[0].contains("G82"));
    assert_eq!(pd.nc[0].matches("G4 P1.5").count(), 2);
}

#[test]
fn mark_and_dwell_refuse_negatives() {
    for bad in [json!({"mark": -1.0}), json!({"dwell": -0.5})] {
        let p = project("makera-z1-4axis", drill(bad.clone()));
        let text = serde_json::to_string(&p).unwrap();
        let libs = marcam::profiles::builtin_libraries();
        let d = op_parts::dir();
        let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
        let mut q = p.clone();
        q.as_object_mut().unwrap().remove("test_setup");
        let text2 = serde_json::to_string(&q).unwrap();
        let _ = text;
        let jobs = marcam::project::jobs_from_any_with(&text2, &libs, &meshes);
        let planned = jobs.ok().and_then(|jobs| {
            let job = &jobs[0].1;
            let mesh = marcam::load_mesh(job, &op_parts::dir()).ok()?;
            marcam::plan_with_mesh(job, mesh.as_ref()).ok()
        });
        assert!(planned.is_none(), "{bad} planned");
    }
}
