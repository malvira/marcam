//! A parallel finish down near-vertical walls (survey item 21's mould core: walls 82 degrees
//! steep, 8 mm high, a shallow domed top with rounded corners). A straight move down a wall from
//! just past the top's edge was split only where the surface stood off it by a tenth of its drop
//! at its middle or quarters: a 7 mm descent passed up to 0.7 mm off unsplit and cut 0.012-0.020
//! mm into the top's rounded corners (read in 3D against the mesh, 0.025 mm cells). Now split
//! wherever the surface rises above it by more than the tolerance, looked at as finely up a
//! steep move as across it: 0.0050 mm, the path's own tolerance.

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::Move;
use serde_json::json;
use std::path::PathBuf;

fn mesh() -> marcam::mesh::Mesh {
    marcam::mesh::Mesh::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/steep/steep_core.stl"),
    )
    .unwrap()
}

/// The deepest gouge in 3D (0.025 mm cells) and the number of moves of the parallel finish at
/// `scallop`, from the whole stock.
fn finish(scallop: f64) -> (f64, usize) {
    let text = json!({"schema_version": "0.2", "name": "core",
        "models": [{"id": "part", "name": "core", "kind": "mesh", "file": "steep_core.stl"}],
        "tools": [{"number": 1, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 10.0}],
        "setups": [{"id": "s", "name": "s", "machine": "makera-z1-4axis", "clearance": 5.0, "part": ["part"],
            "spindle_rpm": 12000, "stock": {"shape": "box", "min": [0.0, 0.0, -12.0], "max": [50.0, 50.0, 0.5]},
            "holding": {"kind": "vise", "tailstock": false},
            "operations": [{"id": "f", "type": "raster3d", "tool": 1, "x_range": [4.0, 46.0], "y_range": [4.0, 46.0],
                "stepover": 0.3, "scallop": scallop, "sample": 0.2, "step_down": 20.0, "floor": -9.5,
                "feed": 1500.0, "plunge_feed": 100.0}],
            "outputs": [{"name": "o", "title": "o", "operations": ["f"]}]}]})
    .to_string();
    let m = mesh();
    let libs = marcam::profiles::builtin_libraries();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(m.clone())).unwrap();
    let job = &jobs[0].1;
    let tp = marcam::plan_with_mesh(job, Some(&m)).unwrap().remove(0);
    let n = tp
        .moves
        .iter()
        .filter(|q| matches!(q, Move::Cut { .. }))
        .count();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.025);
    simulate3(
        &mut hm,
        &tp,
        &|_| Some(Cutter::Ball { radius: 1.5875 }),
        0.02,
    );
    let part = part_top(&hm, &m);
    let d = marcam::sim3::deviation3_mesh(&hm, &part, 0.005, &|_| false, Some(&m));
    eprintln!(
        "scallop {scallop}: gouge {:.4} at {:?}, {n} cuts",
        d.max_gouge, d.gouge_at
    );
    (d.max_gouge, n)
}

#[test]
fn a_parallel_finish_down_steep_walls_keeps_off_the_tops_corners() {
    for s in [0.01, 0.0015] {
        let (g, _) = finish(s);
        // (0.005: the finish's own path tolerance, a straight move's sag under a rounded corner
        // between two points on it; the half cell over it is the 3D reading's)
        assert!(g < 0.0055, "scallop {s}: {g:.4} mm into the part");
    }
}
