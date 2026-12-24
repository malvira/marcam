//! (Kiri:Moto set, K2) Trace: picked edges of the part followed, open or closed, at any heights,
//! on the op test part `kiri_set`: the sloped chamfer's edge found as an open edge chain and
//! followed along its own heights, the open slot's edges traced beside them, a through-hole's rim
//! (a closed edge) traced inside and cleared, and level passes from an edge's top.

use crate::op_parts;

use marcam::pickables::{self, Frame, Pickable};
use marcam::toolpath::Move;
use serde_json::{json, Value};

const R: f64 = 3.175 / 2.0;

fn project(ops: &[Value]) -> Value {
    let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
    json!({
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
    })
}

fn picks() -> Vec<Pickable> {
    let mesh = marcam::mesh::Mesh::load(&op_parts::dir().join("kiri_set.stl")).expect("the part");
    pickables::pickables(
        &mesh,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    )
}

fn zs(p: &Pickable) -> (f64, f64) {
    (
        p.data["z"][0].as_f64().unwrap(),
        p.data["z"][1].as_f64().unwrap(),
    )
}

/// A trace operation with what `chosen` set on it, then `extra`.
fn trace(chosen: &[&Pickable], extra: Value) -> Value {
    let cx = pickables::ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(3.175),
        model: "part".into(),
        op: None,
    };
    let (set, _notes) = pickables::apply("trace", chosen, &cx).expect("trace takes the picks");
    let mut o = json!({"id": "op1", "type": "trace", "tool": 1, "side": "on", "depth": 0.3,
        "step_down": 0.3, "feed": 600.0, "plunge_feed": 200.0});
    for (k, v) in set {
        o[k] = v;
    }
    for (k, v) in extra.as_object().unwrap() {
        o[k.as_str()] = v.clone();
    }
    o
}

fn cuts(r: &op_parts::Run) -> Vec<[f64; 3]> {
    r.tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter_map(|m| match m {
            Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
            _ => None,
        })
        .collect()
}

/// The chamfer's sloped edge: an open chain from the top (-1) down the +X wall to about -5.
fn chamfer_edge(list: &[Pickable]) -> &Pickable {
    list.iter()
        .filter(|p| p.kind == "edge_chain" && p.data["closed"] == false)
        .filter(|p| {
            let (lo, hi) = zs(p);
            hi - lo > 3.0
        })
        .max_by(|a, b| {
            let x = |p: &Pickable| {
                p.data["path3"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|q| q[0].as_f64().unwrap())
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            x(a).total_cmp(&x(b))
        })
        .expect("the chamfer's sloped edge")
}

#[test]
fn edge_chains_found_open_and_closed() {
    let list = picks();
    let chains: Vec<&Pickable> = list.iter().filter(|p| p.kind == "edge_chain").collect();
    assert!(chains.len() >= 6, "{} edge chains", chains.len());
    // the sloped edge goes down 4 mm or so, over about 6 mm along each wall
    let e = chamfer_edge(&list);
    let (lo, hi) = zs(e);
    assert!((hi + 1.0).abs() < 0.05 && lo < -4.0, "{lo} .. {hi}");
    // the through-holes' rims: closed, round, 4 mm across
    let rims = chains
        .iter()
        .filter(|p| p.data["closed"] == true)
        .filter(|p| (p.data["length"].as_f64().unwrap() - 4.0 * std::f64::consts::PI).abs() < 0.3)
        .count();
    assert!(rims >= 2, "{rims} hole rims");
}

#[test]
fn trace_follows_a_sloped_edge_along_its_heights() {
    let list = picks();
    let e = chamfer_edge(&list);
    let pts: Vec<[f64; 3]> = serde_json::from_value(e.data["path3"].clone()).unwrap();
    let op = trace(&[e], json!({}));
    assert_eq!(op["follow"], true, "a sloped edge is followed: {op}");
    let r = op_parts::run(&project(&[op]));
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    // every cut 0.3 under the edge where it is, along it
    let c = cuts(&r);
    let on: Vec<&[f64; 3]> = c
        .iter()
        .filter(|p| {
            pts.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let q = [a[0] + t * dx, a[1] + t * dy, a[2] + t * (b[2] - a[2])];
                (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3 && (p[2] - (q[2] - 0.3)).abs() < 1e-3
            })
        })
        .collect();
    assert!(
        on.len() + 1 >= pts.len(),
        "{} of {} on the edge",
        on.len(),
        pts.len()
    );
    let (lo, hi) = zs(e);
    let zmin = c.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let zmax = c.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
    assert!((zmin - (lo - 0.3)).abs() < 1e-3 && (zmax - (hi - 0.3)).abs() < 1e-3);
    // the same edge level from its top: every cut at hi - 0.3
    let r = op_parts::run(&project(&[trace(&[e], json!({"follow": false}))]));
    assert!(cuts(&r).iter().all(|p| (p[2] - (hi - 0.3)).abs() < 1e-3));
}

#[test]
fn trace_beside_open_edges_and_inside_a_closed_one() {
    let list = picks();
    let e = chamfer_edge(&list);
    let pts: Vec<[f64; 3]> = serde_json::from_value(e.data["path3"].clone()).unwrap();
    let dist = |p: &[f64; 3]| {
        pts.windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy))
                    .clamp(0.0, 1.0);
                (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
    };
    for (side, extra) in [("left", json!({})), ("right", json!({"offset": 2.5}))] {
        let mut x = extra.clone();
        x["side"] = json!(side);
        let r = op_parts::run(&project(&[trace(&[e], x)]));
        assert!(r.issues.is_empty(), "{side}: {:?}", r.issues);
        let want = extra["offset"].as_f64().unwrap_or(R);
        let c = cuts(&r);
        // the middle of the edge: away from its ends (where the tool turns square)
        let mid: Vec<f64> = c
            .iter()
            .filter(|p| p[2] < -2.0 && p[2] > -3.5)
            .map(&dist)
            .collect();
        assert!(!mid.is_empty(), "{side}: nothing along the middle");
        assert!(
            mid.iter().all(|d| (d - want).abs() < 0.02),
            "{side}: {mid:?}"
        );
    }
    // a through-hole's rim: inside it the tool's radius in, and cleared, down through it
    let rim = list
        .iter()
        .filter(|p| p.kind == "edge_chain" && p.data["closed"] == true)
        .filter(|p| (p.data["length"].as_f64().unwrap() - 4.0 * std::f64::consts::PI).abs() < 0.3)
        .max_by(|a, b| zs(a).1.total_cmp(&zs(b).1))
        .expect("a hole's rim");
    let pts: Vec<[f64; 3]> = serde_json::from_value(rim.data["path3"].clone()).unwrap();
    let n = pts.len() as f64;
    let c0 = [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let op = trace(
        &[rim],
        json!({"side": "inside", "depth": 2.0, "step_down": 1.0}),
    );
    assert_eq!(op["follow"], false, "{op}");
    let r = op_parts::run(&project(&[op]));
    op_parts::assert_clean(&r, "trace inside a hole", 0.02);
    let c = cuts(&r);
    let low: Vec<f64> = c
        .iter()
        .filter(|p| p[2] < zs(rim).1 - 1.5)
        .map(|p| (p[0] - c0[0]).hypot(p[1] - c0[1]))
        .collect();
    assert!(!low.is_empty());
    assert!(low.iter().all(|d| (d - (2.0 - R)).abs() < 0.03), "{low:?}");
    let r = op_parts::run(&project(&[trace(
        &[rim],
        json!({"side": "clear", "depth": 1.0}),
    )]));
    op_parts::assert_clean(&r, "trace clearing a hole", 0.02);
    // an open edge has no inside
    let p = project(&[trace(&[e], json!({"side": "inside"}))]);
    let text = serde_json::to_string(&{
        let mut p = p.clone();
        p.as_object_mut().unwrap().remove("test_setup");
        p
    })
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap();
    let err = marcam::plan_with_mesh(job, mesh.as_ref())
        .unwrap_err()
        .to_string();
    assert!(err.contains("open"), "{err}");
}
