//! Rotary finishing limited to picked faces, as a helix: between the faces' strips the tool came
//! down again at the pattern's own angle, a turn on (the toolpath survey's contact pads: A rapided
//! on 333 degrees between strips 27 wide, the program ended at A 24 494, 12:44 of 15:23 rapids).
//! Linked the shortest way: no move turns A more than half a turn, A stays within a turn or two.

use marcam::project::Project;
use marcam::surface::{painted_id, Surface};
use marcam::{Mesh, Move};
use serde_json::json;

fn hub() -> Mesh {
    let m = Mesh::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/finned_hub.stl"
    )))
    .unwrap();
    let hi = m.bounds().unwrap().1;
    Mesh {
        triangles: m
            .triangles
            .iter()
            .map(|t| t.map(|q| [q[0] - hi[0], q[1], q[2]]))
            .collect(),
        faces: Vec::new(),
    }
}

/// The A of every move of a helix finishing of the faces `id`, in order, and the program's moves.
fn a_path(id: &str, pattern: &str) -> Vec<f64> {
    let op = json!({"id": "op1", "type": "rotary_parallel", "tool": 1, "pattern": pattern,
        "x_range": [-30.0, 0.0], "a_range": [0.0, 360.0], "stepover_mm": 0.8, "sample_mm": 0.25,
        "sample_deg": 2.0, "feed": 375.0, "plunge_feed": 60.0,
        "geometry": [{"kind": "faces", "model": "part", "ids": [id]}]});
    let text = json!({"schema_version": "0.2", "name": "t",
        "models": [{"id": "part", "name": "hub", "kind": "mesh", "file": "finned_hub.stl", "axis": "x"}],
        "tools": [{"number": 1, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
        "setups": [{"id": "setup1", "name": "s", "machine": "makera-z1-4axis", "kind": "rotary", "clearance": 3.0,
            "part": ["part"], "spindle_rpm": 12000, "stock": {"shape": "cylinder", "radius": 13.0, "length": 60.0},
            "operations": [op], "outputs": [{"name": "o", "title": "o", "operations": ["op1"]}]}]})
    .to_string();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let m = hub();
    let job = p
        .setup_job_with(&p.setups[0], &[], &|_| Some(m.clone()))
        .unwrap();
    let tps = marcam::plan_with_mesh(&job, Some(&m)).unwrap();
    tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Cut { a, .. } => Some(*a),
            Move::Rapid { a: Some(a), .. } => Some(*a),
            _ => None,
        })
        .collect()
}

#[test]
fn picked_faces_finished_round_are_linked_the_shortest_way_in_a() {
    let m = hub();
    let s = Surface::of(&m);
    let (of, n) = s.patches(&m, 15.0, 45.0);
    let mut size = vec![0usize; n];
    for &k in &of {
        size[k as usize] += 1;
    }
    let big = (0..n).max_by_key(|&k| size[k]).unwrap();
    let id = painted_id(&of.iter().map(|&q| q as usize == big).collect::<Vec<_>>());
    for pattern in ["around", "spiral"] {
        let a = a_path(&id, pattern);
        assert!(a.len() > 100, "{pattern}: {} moves", a.len());
        let most = a
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max);
        let (lo, hi) = a.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, &v| {
            (m.0.min(v), m.1.max(v))
        });
        eprintln!(
            "{pattern}: {} moves, most A in one move {most:.1}, A from {lo:.0} to {hi:.0}",
            a.len()
        );
        assert!(most <= 180.0, "{pattern}: a move turns A {most:.1} degrees");
        assert!(hi - lo <= 720.0, "{pattern}: A from {lo:.0} to {hi:.0}");
    }
}
