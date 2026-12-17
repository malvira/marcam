//! (Kiri:Moto set, K4) Area picks for a pocket: features picked at one top and depth are one area
//! (their outlines' union), an edge loop is an area down to its height, and the area can be grown,
//! shrunk and smoothed, cleared by its walls' lap only, or with a finish cut.

use marcam::job::{Pocket, StockBox};
use marcam::pickables::{apply, ApplyContext, Pickable};
use marcam::strategy::three_axis::pocket;
use marcam::toolpath::{Builder, Move};
use serde_json::{json, Value};

const D: f64 = 3.175;

fn face(id: &str, x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> Pickable {
    Pickable {
        id: id.into(),
        kind: "flat_face".into(),
        label: format!("Flat face at Z{z}"),
        faces: vec![id.into()],
        similar: id.into(),
        data: json!({"z": z, "loops": 1.0,
            "outline": [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]}),
        signature: Value::Null,
    }
}

fn cx() -> ApplyContext {
    ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(D),
        model: "part".into(),
        op: None,
    }
}

fn pocket_op(set: serde_json::Map<String, Value>, extra: Value) -> Pocket {
    let mut o = json!({"tool": 1, "depth": 1.0, "step_down": 1.0, "stepover": 0.4,
        "feed": 600.0, "plunge_feed": 200.0});
    for (k, v) in set {
        o[k] = v;
    }
    for (k, v) in extra.as_object().unwrap() {
        o[k.as_str()] = v.clone();
    }
    serde_json::from_value(o).expect("a pocket")
}

fn plan(op: &Pocket) -> Result<Vec<[f64; 3]>, String> {
    let stock = StockBox {
        min: [-10.0, -10.0, -10.0],
        max: [40.0, 30.0, 0.0],
    };
    let mut b = Builder::new();
    let op = op.shaped();
    pocket(&mut b, D, &stock, 10.0, &op, None)?;
    Ok(b.moves
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
            _ => None,
        })
        .collect())
}

fn bounds(c: &[[f64; 3]], z: f64) -> [f64; 4] {
    c.iter().filter(|p| (p[2] - z).abs() < 1e-6).fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].max(p[0]),
                b[2].min(p[1]),
                b[3].max(p[1]),
            ]
        },
    )
}

#[test]
fn faces_side_by_side_are_one_area() {
    // two strips each narrower than the tool: alone, neither takes it
    let (a, b) = (
        face("a", 0.0, 3.0, 0.0, 10.0, -3.0),
        face("b", 3.0, 6.0, 0.0, 10.0, -3.0),
    );
    let (alone, _) = apply("pocket", &[&a], &cx()).unwrap();
    assert!(
        plan(&pocket_op(alone, json!({}))).is_err(),
        "a 3 mm strip took the tool"
    );
    let (v, notes) = apply("pocket", &[&a, &b], &cx()).unwrap();
    assert_eq!(v["regions"], json!([]), "{v:?}");
    assert!(notes.iter().any(|n| n.contains("one area")), "{notes:?}");
    assert_eq!(v["depth"], 3.0);
    let c = plan(&pocket_op(v, json!({}))).expect("one area 6 mm wide takes it");
    let bb = bounds(&c, -3.0);
    let r = D / 2.0;
    assert!(
        (bb[0] - r).abs() < 0.03 && (bb[1] - (6.0 - r)).abs() < 0.03,
        "{bb:?}"
    );
    // at another depth: two areas, each in turn
    let deep = face("c", 20.0, 30.0, 0.0, 10.0, -5.0);
    let (v, notes) = apply("pocket", &[&a, &b, &deep], &cx()).unwrap();
    assert_eq!(v["regions"].as_array().unwrap().len(), 2, "{v:?}");
    assert!(notes.iter().any(|n| n.contains("2 areas")), "{notes:?}");
}

#[test]
fn an_edge_loop_is_an_area_down_to_it() {
    let lp = Pickable {
        id: "e".into(),
        kind: "edge_loop".into(),
        label: "Edge loop at Z-4".into(),
        faces: vec!["e".into()],
        similar: "e".into(),
        data: json!({"z": -4.0, "path": [[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0], [0.0, 0.0]]}),
        signature: Value::Null,
    };
    let (v, _) = apply("pocket", &[&lp], &cx()).unwrap();
    assert_eq!(v["top"], 0.0);
    assert_eq!(v["depth"], 4.0);
    let c = plan(&pocket_op(v, json!({"step_down": 2.0}))).unwrap();
    let bb = bounds(&c, -4.0);
    assert!((bb[1] - (12.0 - D / 2.0)).abs() < 0.03, "{bb:?}");
}

#[test]
fn the_area_grown_shrunk_smoothed_walls_only_and_finish_cut() {
    let r = D / 2.0;
    // an L: 20 x 20 less its top right 10 x 10
    let l = json!([[
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 10.0],
        [10.0, 10.0],
        [10.0, 20.0],
        [0.0, 20.0],
        [0.0, 0.0]
    ]]);
    let mut set = serde_json::Map::new();
    set.insert("paths".into(), l);
    let base = plan(&pocket_op(set.clone(), json!({}))).unwrap();
    let bb = bounds(&base, -1.0);
    assert!((bb[1] - (20.0 - r)).abs() < 0.03, "{bb:?}");
    // shrunk 1 mm: the walls' lap 1 mm further in
    let c = plan(&pocket_op(set.clone(), json!({"area_offset": -1.0}))).unwrap();
    let b2 = bounds(&c, -1.0);
    assert!(
        (b2[1] - (19.0 - r)).abs() < 0.03 && (b2[0] - (1.0 + r)).abs() < 0.03,
        "{b2:?}"
    );
    // grown 1 mm
    let c = plan(&pocket_op(set.clone(), json!({"area_offset": 1.0}))).unwrap();
    let b3 = bounds(&c, -1.0);
    assert!((b3[1] - (21.0 - r)).abs() < 0.03, "{b3:?}");
    // smoothed 4 mm: the corner at (20, 0) rounded, the tool kept further from it (round an
    // arc 4 - r about (16, 4): 4√2 - (4 - r) from the corner)
    let far = |c: &[[f64; 3]]| {
        c.iter()
            .map(|p| (p[0] - 20.0).hypot(p[1]))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(
        (far(&base) - r * 2f64.sqrt()).abs() < 0.05,
        "{}",
        far(&base)
    );
    let c = plan(&pocket_op(set.clone(), json!({"area_smooth": 4.0}))).unwrap();
    let want = 4.0 * 2f64.sqrt() - (4.0 - r);
    assert!((far(&c) - want).abs() < 0.08, "{} (want {want})", far(&c));
    // walls only: one lap
    let c = plan(&pocket_op(set.clone(), json!({"walls_only": true}))).unwrap();
    assert!(c.len() < base.len() / 3, "{} vs {}", c.len(), base.len());
    assert_eq!(bounds(&c, -1.0), bb);
    // finish cut 0.3: the lap before the walls' 0.3 in from it
    let c = plan(&pocket_op(set, json!({"finish_cut": 0.3}))).unwrap();
    let xs: Vec<f64> = c
        .iter()
        .filter(|p| (p[1] - 5.0).abs() < 1e-6 || p[1] < 5.0)
        .map(|p| p[0])
        .collect();
    assert!(
        xs.iter().any(|&x| (x - (20.0 - r - 0.3)).abs() < 0.03),
        "no lap 0.3 in from the wall"
    );
}
