//! Pockets that are not flat-floored boxes, on a STEP part (tests/fixtures/step/pockets.step: see
//! examples/pockets_step.rs): found by their rim from the B-rep's own faces, each planned down to
//! the part.

use marcam::dropcutter::Cutter;
use marcam::pickables::{apply, pickables, ApplyContext, Frame, Pickable};
use marcam::sim3::Heightmap3;
use marcam::strategy::three_axis::DropCutter3;
use marcam::{cutter_for, plan_with_mesh, Mesh};
use serde_json::json;
use std::path::PathBuf;

const D: f64 = 2.0;

fn part() -> Mesh {
    let f =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/step/pockets.step");
    marcam_step::import(&std::fs::read(f).unwrap(), 0.01)
        .unwrap()
        .mesh
}

const WANT: [(&str, &str); 5] = [
    (
        "pocket_rim",
        "Pocket 24.00 x 20.00, 6.00 deep, curved floor",
    ),
    (
        "pocket_open",
        "Pocket 12.00 x 50.00, 5.00 deep, open at the side, curved floor",
    ),
    ("pocket_rim", "Pocket 14.00 x 14.00 through, 14.00 deep"),
    (
        "pocket_step",
        "Pocket 20.00 x 16.00, 8.00 deep, rim over a step, curved floor",
    ),
    (
        "pocket_rim",
        "Pocket 18.00 x 16.00, 5.00 deep, curved floor",
    ),
];

#[test]
fn every_kind_is_found_and_planned() {
    let m = part();
    let list = pickables(
        &m,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let found: Vec<&Pickable> = list
        .iter()
        .filter(|p| p.kind == "pocket" && !p.data["floor_kind"].is_null())
        .collect();
    assert_eq!(
        found.len(),
        WANT.len(),
        "{:?}",
        found.iter().map(|p| &p.label).collect::<Vec<_>>()
    );
    for (id, label) in WANT {
        let p = found
            .iter()
            .find(|p| p.label == label)
            .unwrap_or_else(|| panic!("no {label}"));
        assert!(p.id.starts_with(id), "{}", p.id);
        // whole faces of the B-rep: all of each lights
        assert!(p.data["lit"].is_null(), "{label}");
        assert_eq!(marcam::replace::find(&p.signature, &list).unwrap().id, p.id);
        for adaptive in [false, true] {
            planned(&m, p, adaptive);
        }
    }
}

fn planned(m: &Mesh, p: &Pickable, adaptive: bool) {
    let cx = ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(D),
        model: "part".into(),
        op: None,
    };
    let (params, _) = apply("pocket", &[p], &cx).unwrap();
    let mut op = json!({"id": "op1", "type": "pocket", "tool": 1, "step_down": 1.0, "ramp": 3.0,
        "stepover": if adaptive { 0.25 } else { 0.5 }, "adaptive": adaptive, "feed": 300.0, "plunge_feed": 60.0});
    for (k, v) in params {
        op[k] = v;
    }
    let project = json!({
        "schema_version": "0.2", "name": "step", "models": [],
        "tools": [{"number": 1, "description": "2 flat", "kind": "flat", "diameter": D, "flute_length": 16}],
        "setups": [{
            "id": "vise1", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-62.0, -27.0, -16.0], "max": [62.0, 27.0, 0.0]},
            "clearance": 3.0, "holding": {"kind": "vise", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": [op],
            "outputs": [{"name": "s", "title": "s", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, Some(m)).unwrap();
    let notes: Vec<&String> = tps[0]
        .notes
        .iter()
        .filter(|n| n.contains("GOUGE"))
        .collect();
    assert!(notes.is_empty(), "{}: {notes:?}", p.label);
    let mut hm = Heightmap3::new(&job.stock_box.unwrap(), 0.1);
    let cutter = |n: u32| job.tool(n).and_then(|t| cutter_for(n, t.shape).ok());
    let st = marcam::sim3::simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(
        st.rapid_hits.is_empty(),
        "{} (adaptive {adaptive}): {} rapids through stock",
        p.label,
        st.rapid_hits.len()
    );

    let dot = DropCutter3::new(m, Cutter::Flat { radius: 1e-4 });
    let wide = DropCutter3::new(
        m,
        Cutter::Flat {
            radius: D / 2.0 + 0.1,
        },
    );
    let marcam::job::Operation::Pocket(o) = &job.programs[0].operations[0] else {
        panic!()
    };
    let bottom = o.top.unwrap() - o.depth;
    let region = marcam::engrave::Region::new(&o.paths, 50.0);
    let (mut worst, mut reached) = (0.0f64, 0);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let z = hm.z[j * hm.nx + i];
            let part = dot.z_at(x, y, -1e3);
            let flank = [[0.06, 0.0], [-0.06, 0.0], [0.0, 0.06], [0.0, -0.06]]
                .iter()
                .map(|q| (dot.z_at(x + q[0], y + q[1], -1e3) - part).abs())
                .fold(0.0, f64::max);
            if flank < 0.3 {
                worst = worst.max(part - z);
            }
            let inside = region.spans(y).iter().any(|&(a, b)| x >= a && x < b);
            if inside && region.distance([x, y], 50.0) > D / 2.0 + 0.1 {
                let can = wide.z_at(x, y, -1e3).max(bottom);
                assert!(
                    z <= can + 1.02,
                    "{}: left {:.2} at ({x:.2}, {y:.2})",
                    p.label,
                    z - can
                );
                reached += 1;
            }
        }
    }
    assert!(reached > 1000, "{}: {reached}", p.label);
    assert!(
        worst < 0.03,
        "{} (adaptive {adaptive}): cut {worst:.3} into the part",
        p.label
    );
}
