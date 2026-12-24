//! (Kiri:Moto set, K3) 3D roughing's Kiri options on the op test part `kiri_set` (a bin with a
//! drafted wall, a foot fillet, a filleted pocket and two through-holes): a closing cut-out
//! pass round the part, inside the part's outline only, through-holes left.

use crate::op_parts;

use marcam::toolpath::Move;
use serde_json::{json, Value};

const C: [f64; 2] = [36.0, 30.0];
const HOLES: [[f64; 2]; 2] = [[27.0, 21.0], [45.0, 21.0]];
const R: f64 = 3.175 / 2.0;
/// The part seen from above: the bin's foot, the draft and the fillet out from its 42 mm top.
const FOOT: f64 = 21.0 + 0.84 + 2.0;

/// The kiri_set part on a vise with one 3D roughing (the registry's own defaults, `extra` over).
fn project(extra: Value) -> Value {
    let mut o = json!({"id": "op1", "type": "rough3d", "tool": 1, "pattern": "zigzag",
        "x_range": [12.16, 59.84], "y_range": [6.16, 53.84], "stepover": 1.25,
        "step_down": 1.6, "floor": -17.0, "leave_z": 0.25, "sample": 0.32, "angle": 0.0,
        "direction": "climb", "tolerance": 0.005, "feed": 800.0, "plunge_feed": 200.0});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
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
            "operations": [o],
            "outputs": [{"name": "test", "title": "test", "operations": ["op1"]}],
        }],
        "test_setup": "setup1",
    })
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

/// The feed moves of the cut-out pass (after the outline's comment).
fn cut_out(r: &op_parts::Run) -> Vec<[f64; 3]> {
    let mut on = false;
    let mut out = Vec::new();
    for m in r.tps.iter().flat_map(|t| t.moves.iter()) {
        match m {
            Move::Comment { text } if text.contains("--- outline") => on = true,
            Move::Line3 { x, y, z, .. } if on => out.push([*x, *y, *z]),
            _ => {}
        }
    }
    out
}

fn in_hole(p: &[f64; 3]) -> bool {
    p[2] < -11.5 && HOLES.iter().any(|h| (p[0] - h[0]).hypot(p[1] - h[1]) < 0.8)
}

/// Out past the part seen from above (its foot), the tool's centre further than its radius.
fn outside(p: &[f64; 3]) -> bool {
    let (dx, dy) = ((p[0] - C[0]).abs() - FOOT, (p[1] - C[1]).abs() - FOOT);
    dx.max(dy) > R + 0.1
}

#[test]
fn rough_skips_through_holes_when_asked() {
    let all = op_parts::run(&project(json!({})));
    op_parts::assert_clean(&all, "rough3d", 0.02);
    assert!(cuts(&all).iter().any(in_hole), "the holes are roughed");
    for pattern in [
        json!({}),
        json!({"pattern": "adaptive", "stepover": 0.5, "step_down": 4.0}),
    ] {
        let mut e = pattern.clone();
        e["omit_through"] = json!(true);
        let skip = op_parts::run(&project(e));
        op_parts::assert_clean(&skip, "rough3d, through-holes skipped", 0.02);
        assert!(
            !cuts(&skip).iter().any(in_hole),
            "{pattern}: the holes left"
        );
    }
}

#[test]
fn rough_inside_the_outline_only() {
    let all = op_parts::run(&project(json!({})));
    assert!(
        cuts(&all).iter().any(|p| p[2] < -2.0 && outside(p)),
        "the whole block"
    );
    let inside = op_parts::run(&project(json!({"inside_only": true})));
    op_parts::assert_clean(&inside, "rough3d, inside only", 0.02);
    let pts = cuts(&inside);
    assert!(
        !pts.iter().any(|p| p[2] < -0.5 && outside(p)),
        "nothing outside the part"
    );
    // the pocket still roughed, down to its floor (-11, the stock to leave over it)
    assert!(pts
        .iter()
        .any(|p| p[2] < -9.0 && (p[0] - C[0]).abs() < 8.0 && (p[1] - C[1]).abs() < 8.0));
    assert!(
        inside.secs < 0.5 * all.secs,
        "{:.0} s vs {:.0} s",
        inside.secs,
        all.secs
    );
}

#[test]
fn rough_cut_out_pass_round_the_part() {
    let plain = op_parts::run(&project(json!({})));
    let cut = op_parts::run(&project(json!({"cut_out": true})));
    op_parts::assert_clean(&cut, "rough3d with its cut-out", 0.02);
    assert!(cut_out(&plain).is_empty());
    // its last level (the floor and the stock to leave over it) runs round the foot, the tool
    // against it (no stock to leave across)
    let pts = cut_out(&cut);
    assert!(!pts.is_empty(), "a cut-out pass");
    let at_foot = pts
        .iter()
        .filter(|p| (p[2] + 16.75).abs() < 1e-6)
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let want = C[0] + FOOT + R;
    assert!(
        (at_foot - want).abs() < 0.1,
        "round the foot {at_foot:.3}, want {want:.3}"
    );
    // no lower than the floor and the stock to leave, round the outside only
    assert!(pts.iter().all(|p| p[2] > -16.75 - 1e-6));
    assert!(!pts
        .iter()
        .any(|p| (p[0] - C[0]).abs() < 16.0 && (p[1] - C[1]).abs() < 16.0));
    // the adaptive's too, and with the others
    let ad = op_parts::run(&project(
        json!({"pattern": "adaptive", "stepover": 0.5, "step_down": 4.0,
        "cut_out": true, "inside_only": true, "omit_through": true}),
    ));
    op_parts::assert_clean(&ad, "adaptive with all three", 0.02);
    assert!(!cuts(&ad).iter().any(in_hole));
}
