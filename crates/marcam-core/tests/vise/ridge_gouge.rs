//! (The toolpath survey, 2026-12-10, item 38's ridge) a 45 degree ridge on a plate in a vise,
//! roughed adaptively and finished adaptively with a 3.175 ball: the block's gouge check read
//! "0.94 mm below the part" in 2 cells at 0.2 mm (0.57 at 0.1, 0.47 at 0.05), along Z beside a
//! wall; the gouge check of the toolpaths said 0.0004. Measured in 3D, nothing.

use marcam::{plan_with_mesh, simulate_block_job};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn the_ridge_finished_adaptively_is_no_gouge_on_the_block() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ridge");
    let project = json!({
        "schema_version": "0.2", "name": "ridge",
        "models": [{"id": "ridge", "name": "auto_angle.stl", "kind": "mesh", "file": "auto_angle.stl"}],
        "tools": [
            {"number": 1, "library": "makera-starter", "tool": "ball-metal-3.175x10"},
            {"number": 2, "library": "makera-starter", "tool": "spiral-o-metal-3.175x12"}
        ],
        "setups": [{
            "id": "s", "name": "vise", "machine": "makera-z1-4axis", "clearance": 5.0,
            "part": ["ridge"], "spindle_rpm": 12000,
            "stock": {"shape": "box", "min": [0.0, 0.0, -12.0], "max": [60.0, 60.0, 0.0]},
            "holding": {"kind": "vise", "tailstock": false},
            "operations": [
                {"id": "r", "type": "rough3d", "tool": 2, "x_range": [0.0, 60.0], "y_range": [0.0, 60.0],
                 "pattern": "adaptive", "stepover": 0.6, "sample": 0.2, "step_down": 1.0,
                 "floor": -8.5, "leave": 0.2, "feed": 1200.0, "plunge_feed": 100.0},
                {"id": "f", "type": "adaptive_finish", "tool": 1, "x_range": [5.0, 55.0],
                 "y_range": [5.0, 55.0], "floor": -8.5, "finish": 0.3, "feed": 1000.0, "plunge_feed": 60.0}
            ],
            "outputs": [{"name": "ridge", "title": "ridge", "operations": ["r", "f"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|src| {
        src.load(&dir).ok()
    })
    .unwrap()
    .remove(0)
    .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap().unwrap();
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    let sim = simulate_block_job(&job, &tps, Some(&mesh), 0.2, 0.02).unwrap();
    let d = &sim.programs.last().unwrap().deviation;
    assert!(
        d.gouge_cells == 0 && d.max_gouge < 0.02,
        "{} cells, {:.3} mm at {:?}",
        d.gouge_cells,
        d.max_gouge,
        d.gouge_at
    );
    // (along Z, as before: the cells beside the plate's wall read most of a millimetre)
    let along_z = marcam::sim3::deviation3(&sim.stock, &sim.part, 0.02);
    assert!(along_z.max_gouge > 0.3, "along Z {:.3}", along_z.max_gouge);
}
