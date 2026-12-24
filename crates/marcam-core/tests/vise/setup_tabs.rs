//! (Kiri:Moto set, K8) Tabs for the whole setup: every cut-out with none of its own leaves them
//! (an outside contour down to the part's bottom, an outline's outside walls; 3D roughing's
//! cut-out says it cannot), on the op test part `kiri_set` (a 47.7 mm square bin, its foot at Z-17).

use crate::op_parts;

use marcam::toolpath::Move;
use serde_json::{json, Value};

const BOTTOM: f64 = -17.0;

fn project(ops: &[Value], tabs: Option<Value>) -> Value {
    let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
    let mut p = json!({
        "schema_version": "0.2",
        "name": "kiri_set",
        "models": [{"id": "part", "kind": "mesh", "file": "kiri_set.stl", "name": "kiri_set.stl",
                     "axis": "x", "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "spiral-o-3.175x25",
                    "description": "Spiral O 3.175 x 25"}],
        "setups": [{
            "id": "setup1", "kind": "vise", "name": "vise", "machine": "makera-z1-4axis",
            "holding": {"kind": "vise", "tailstock": false}, "part": ["part"],
            "post": {"zero": {"at": ["min", "min", "max"], "on": "stock"}},
            "spindle_rpm": 12000, "clearance": 3.0,
            "stock": {"shape": "box", "min": [0.0, 0.0, -22.0], "max": [72.0, 60.0, 0.0]},
            "operations": ops,
            "outputs": [{"name": "test", "title": "test", "operations": ids}],
        }],
        "test_setup": "setup1",
    });
    if let Some(t) = tabs {
        p["setups"][0]["tabs"] = t;
    }
    p
}

fn outline(extra: Value) -> Value {
    let mut o = json!({"id": "op1", "type": "outline", "tool": 1, "side": "outside",
        "step_down": 2.0, "feed": 800.0, "plunge_feed": 200.0, "ramp": 3.0});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}

/// The part's outline at its bottom (the pickable "Part outline").
fn part_outline() -> Value {
    let mesh = marcam::mesh::Mesh::load(&op_parts::dir().join("kiri_set.stl")).unwrap();
    let list = marcam::pickables::pickables(
        &mesh,
        marcam::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    list.into_iter()
        .find(|p| p.kind == "outline")
        .expect("the part's outline")
        .data["path"]
        .clone()
}

/// Where the tool rose onto a tab (to `top`) from below it: one point per tab per level.
fn rises(r: &op_parts::Run, top: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut z0 = f64::INFINITY;
    for m in r.tps.iter().flat_map(|t| t.moves.iter()) {
        if let Move::Line3 { x, y, z, .. } = m {
            if (z - top).abs() < 1e-6 && z0 < top - 1e-6 {
                out.push([*x, *y]);
            }
            z0 = *z;
        } else if let Move::Rapid3 { z: Some(z), .. } = m {
            z0 = *z;
        }
    }
    out
}

/// The places among `pts` (points within 8 mm of each other are one).
fn places(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for &p in pts {
        if !out.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 8.0) {
            out.push(p);
        }
    }
    out
}

fn tabs4() -> Value {
    json!({"count": 4, "width": 5.0, "height": 1.5})
}

#[test]
fn an_outline_leaves_the_setups_tabs() {
    let plain = op_parts::run(&project(&[outline(json!({}))], None));
    op_parts::assert_clean(&plain, "no tabs", 0.02);
    assert!(rises(&plain, BOTTOM + 1.5).is_empty());
    let r = op_parts::run(&project(&[outline(json!({}))], Some(tabs4())));
    op_parts::assert_clean(&r, "setup tabs", 0.02);
    let at = places(&rises(&r, BOTTOM + 1.5));
    assert_eq!(at.len(), 4, "{at:?}");
    // (evenly round the part's outline: one on each side of the square)
    let side = |p: &[f64; 2]| {
        let d = [p[0] - 12.16, 59.84 - p[0], p[1] - 6.16, 53.84 - p[1]];
        (0..4)
            .min_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs()))
            .unwrap()
    };
    let mut sides: Vec<usize> = at.iter().map(side).collect();
    sides.sort();
    assert_eq!(sides, vec![0, 1, 2, 3], "{at:?}");
    // an outline with tabs of its own keeps them (two), not the setup's
    let own = op_parts::run(&project(&[outline(json!({"tabs": 2}))], Some(tabs4())));
    assert_eq!(places(&rises(&own, BOTTOM + 1.0)).len(), 2);
    // one not down to the part's bottom does not cut it free: none
    let high = op_parts::run(&project(
        &[outline(json!({"bottom": -10.0}))],
        Some(tabs4()),
    ));
    assert!(rises(&high, -10.0 + 1.5).is_empty());
}

#[test]
fn a_tab_clicked_beside_the_part() {
    // one clicked beside the left wall, nothing counted
    let t = json!({"at": [[9.0, 20.0]], "width": 5.0, "height": 1.5});
    let r = op_parts::run(&project(&[outline(json!({}))], Some(t)));
    op_parts::assert_clean(&r, "a clicked tab", 0.02);
    let at = places(&rises(&r, BOTTOM + 1.5));
    assert_eq!(at.len(), 1, "{at:?}");
    assert!((at[0][1] - 20.0).abs() < 5.0 && at[0][0] < 14.0, "{at:?}");
    // (a click on the wall's top, 2 mm in from its outside, lands there too: moved onto the
    // outline; one far off the part is dropped)
    let t = json!({"at": [[14.2, 20.0], [-40.0, 20.0]], "width": 5.0, "height": 1.5});
    let r = op_parts::run(&project(&[outline(json!({}))], Some(t)));
    let at = places(&rises(&r, BOTTOM + 1.5));
    assert_eq!(at.len(), 1, "{at:?}");
    assert!((at[0][1] - 20.0).abs() < 5.0 && at[0][0] < 14.0, "{at:?}");
}

#[test]
fn a_contour_leaves_them_too_the_roughing_says_it_cannot() {
    let contour = json!({"id": "op1", "type": "contour", "tool": 1, "side": "outside",
        "path": part_outline(), "depth": 17.0, "step_down": 2.0,
        "feed": 800.0, "plunge_feed": 200.0});
    let c = op_parts::run(&project(std::slice::from_ref(&contour), Some(tabs4())));
    op_parts::assert_clean(&c, "contour", 0.05);
    let at = places(&rises(&c, BOTTOM + 1.5));
    assert_eq!(at.len(), 4, "contour {at:?}");
    // its own tabs win
    let mut own = contour.clone();
    own["tabs"] = json!(3);
    let o = op_parts::run(&project(&[own], Some(tabs4())));
    assert_eq!(places(&rises(&o, BOTTOM + 1.0)).len(), 3);
    // the roughing's cut-out cannot leave them (its passes clear beside the part to the floor):
    // it says so, and leaves none
    let rough = json!({"id": "op1", "type": "rough3d", "tool": 1, "cut_out": true,
        "x_range": [0.0, 72.0], "y_range": [0.0, 60.0], "stepover": 1.6, "step_down": 2.0,
        "floor": -17.0, "leave_xy": 0.3, "leave_z": 0.2, "sample": 0.3,
        "feed": 800.0, "plunge_feed": 200.0});
    let r = op_parts::run(&project(&[rough], Some(tabs4())));
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    assert!(rises(&r, BOTTOM + 0.2 + 1.5).is_empty());
    assert!(r
        .tps
        .iter()
        .flat_map(|t| t.notes.iter())
        .any(|n| n.contains("tabs are not left by 3D roughing")));
    println!("contour {:.0} s, {} lines", c.secs, c.lines);
}

#[test]
fn the_setups_tabs_saved_and_checked() {
    let p = project(&[outline(json!({}))], Some(tabs4()));
    let (proj, _) = marcam::project::Project::from_json_any(&p.to_string()).unwrap();
    let back = serde_json::to_value(&proj).unwrap();
    assert_eq!(back["setups"][0]["tabs"]["count"], 4);
    let bad = project(
        &[outline(json!({}))],
        Some(json!({"count": 2, "width": 0.0})),
    );
    let text = {
        let mut q = bad.clone();
        q.as_object_mut().unwrap().remove("test_setup");
        q.to_string()
    };
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let got = marcam::project::jobs_from_any_with(&text, &libs, &move |src| src.load(&d).ok());
    assert!(got.is_err(), "a zero width taken");
}

#[test]
fn the_setups_tabs_changed_plan_the_cut_outs_again() {
    // (the app's plan cache: the outline planned, then the setup's tabs set; its plan not reused)
    let job_of = |p: &Value| {
        let mut p = p.clone();
        p.as_object_mut().unwrap().remove("test_setup");
        let libs = marcam::profiles::builtin_libraries();
        let d = op_parts::dir();
        let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &move |src| {
            src.load(&d).ok()
        })
        .unwrap();
        jobs.into_iter().find(|(n, _)| n == "setup1").unwrap().1
    };
    let plain = job_of(&project(&[outline(json!({}))], None));
    let tabbed = job_of(&project(&[outline(json!({}))], Some(tabs4())));
    let mesh = marcam::load_mesh(&plain, &op_parts::dir()).unwrap();
    let mut cache = marcam::PlanCache::default();
    let a = marcam::plan_with_mesh_cached(&plain, mesh.as_ref(), &mut cache).unwrap();
    let b = marcam::plan_with_mesh_cached(&tabbed, mesh.as_ref(), &mut cache).unwrap();
    let lifts = |tps: &[marcam::toolpath::Toolpath]| {
        tps.iter()
            .flat_map(|t| t.moves.iter())
            .filter(|m| matches!(m, Move::Line3 { z, .. } if (z - (BOTTOM + 1.5)).abs() < 1e-6))
            .count()
    };
    assert_eq!(lifts(&a), 0);
    assert!(lifts(&b) > 0, "the cached plan came back without the tabs");
}

/// Notes of a run, every program.
fn notes(r: &op_parts::Run) -> Vec<String> {
    r.tps.iter().flat_map(|t| t.notes.iter().cloned()).collect()
}

#[test]
fn an_outline_stopped_at_the_jaws_says_the_tabs_are_not_left() {
    // (Mar: "yes", a note) a block fitted tight (2 mm under the part's foot): its jaws grip 3 mm,
    // their top 1.5 mm above the foot; the new outline stops there (see ops.rs) and leaves no tab
    let mut p = project(&[outline(json!({"bottom": -16.5}))], Some(tabs4()));
    p["setups"][0]["stock"] =
        json!({"shape": "box", "min": [0.0, 0.0, -19.5], "max": [72.0, 60.0, 0.0]});
    let r = op_parts::run(&p);
    assert!(rises(&r, -16.5 + 1.5).is_empty());
    let n = notes(&r);
    assert!(
        n.iter()
            .any(|n| n.contains("stops at the vise jaws' top (Z-16.500)")
                && n.contains("the setup's tabs are not left")
                && n.contains("set Bottom down to the part's bottom (Z-17.000)")),
        "{n:?}"
    );
    // stopped higher up, not at the jaws: said too
    let high = op_parts::run(&project(
        &[outline(json!({"bottom": -10.0}))],
        Some(tabs4()),
    ));
    let n = notes(&high);
    assert!(
        n.iter().any(
            |n| n.contains("stops at Z-10.000, above the part's bottom (Z-17.000)")
                && n.contains("the setup's tabs are not left")
        ),
        "{n:?}"
    );
    // no tabs asked for, or the outline's own, or one that cuts the part free: nothing said
    for (ops, tabs) in [
        (vec![outline(json!({"bottom": -10.0}))], None),
        (
            vec![outline(json!({"bottom": -10.0, "tabs": 2}))],
            Some(tabs4()),
        ),
        (vec![outline(json!({}))], Some(tabs4())),
    ] {
        let r = op_parts::run(&project(&ops, tabs));
        let n = notes(&r);
        assert!(!n.iter().any(|n| n.contains("tabs are not left")), "{n:?}");
    }
}
