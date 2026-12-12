//! Rotary adaptive finishing over a bar studded with square bosses (tests/fixtures/studded_bar.py,
//! the toolpath survey's item 7) with a 2 mm ball: off a boss's edge the ball rolls down and then
//! falls sheer to the bar, the edge a quarter of the way along a short move whose middle is
//! already down on the bar. Checked only in the middle, the straight move ran 0.15 mm under the
//! edge; now it goes up, across and down.

use marcam::{gouge_check, load_mesh, plan_with_mesh};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn falling_off_a_boss_edge_does_not_gouge() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let project = json!({
        "schema_version": "0.2", "name": "studded_bar",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "studded_bar.stl",
                    "axis": "x", "translate": [-40.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "description": "2 mm ball", "kind": "ball", "diameter": 2.0, "flute_length": 12.0}],
        "setups": [{
            "id": "rotary", "machine": "makera-z1-4axis",
            "stock": {"shape": "cylinder", "radius": 8.0, "length": 44.0},
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000,
            "operations": [{"id": "op1", "type": "rotary_adaptive_finish", "tool": 1,
                            "x_range": [-30.0, -24.0], "finish": 0.6, "feed": 600.0, "plunge_feed": 60.0}],
            "outputs": [{"name": "bar", "title": "bar", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&dir).ok())
            .unwrap();
    let job = jobs.remove(0).1;
    let mesh = load_mesh(&job, &dir).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let g = gouge_check(&job, &tps, mesh.as_ref()).unwrap();
    assert!(
        g[0].moves_checked > 1000,
        "{} moves checked",
        g[0].moves_checked
    );
    assert!(
        g[0].max_depth < 0.02,
        "{:.4} mm into the part at {:?}",
        g[0].max_depth,
        g[0].at
    );
}
