//! (Kiri:Moto set, K5) 3D parallel finishing in rings: offsets stepping in from the area's edge,
//! each dropped onto the surface; on the op test part `kiri_set`, the dome on the pocket's floor.

use crate::op_parts;

use marcam::strategy::three_axis::area_rings;
use marcam::toolpath::Move;
use serde_json::{json, Value};

/// The dome's centre (`kiri_set.scad`) and the square round it the rings finish.
const C: [f64; 2] = [36.0, 30.0];
const HALF: f64 = 10.0;

fn project(ops: &[Value]) -> Value {
    let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
    json!({
        "schema_version": "0.2",
        "name": "kiri_set",
        "models": [{"id": "part", "kind": "mesh", "file": "kiri_set.stl", "name": "kiri_set.stl",
                     "axis": "x", "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "ball-metal-3.175x10"}],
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

fn finish(pattern: &str) -> Value {
    json!({"id": "op1", "type": "raster3d", "tool": 1, "pattern": pattern,
        "x_range": [C[0] - HALF, C[0] + HALF], "y_range": [C[1] - HALF, C[1] + HALF],
        "stepover": 0.5, "sample": 0.2, "step_down": 30.0, "floor": -12.0, "tolerance": 0.01,
        "angle": 0.0, "direction": "climb", "feed": 1000.0, "plunge_feed": 300.0})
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

#[test]
fn rings_of_a_square_step_in_from_its_edge() {
    let rings = area_rings([0.0, 20.0], [0.0, 10.0], 0.1, 1.0, &|_| true);
    // 5 mm to the middle: rings 0, 1, .. 4 mm in, and one more round the middle
    assert!((5..=7).contains(&rings.len()), "{} rings", rings.len());
    let first = &rings[0];
    assert!(first.first() == first.last(), "closed");
    let xs = first.iter().map(|p| p[0]);
    let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
        (l.min(x), h.max(x))
    });
    assert!(lo.abs() < 0.06 && (hi - 20.0).abs() < 0.06, "{lo} {hi}");
    let second_lo = rings[1].iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    assert!((second_lo - 1.0).abs() < 0.06, "{second_lo}");
    // a disk: round rings
    let disk = area_rings([-5.0, 5.0], [-5.0, 5.0], 0.05, 1.0, &|p| {
        p[0].hypot(p[1]) <= 5.0
    });
    let r2: Vec<f64> = disk[1].iter().map(|p| p[0].hypot(p[1])).collect();
    assert!(r2.iter().all(|r| (r - 4.0).abs() < 0.06), "{r2:?}");
}

#[test]
fn rings_finish_the_dome_clean_inside_the_area() {
    let r = op_parts::run(&project(&[finish("rings")]));
    op_parts::assert_clean(&r, "rings", 0.02);
    let c = cuts(&r);
    // inside the square (tool centres), out to its edge and in to the middle
    assert!(c
        .iter()
        .all(|p| (p[0] - C[0]).abs() <= HALF + 1e-3 && (p[1] - C[1]).abs() <= HALF + 1e-3));
    let low = |p: &&[f64; 3]| p[2] < -2.0;
    let edge = c
        .iter()
        .filter(low)
        .map(|p| (p[0] - C[0]).abs())
        .fold(0.0, f64::max);
    assert!(edge > HALF - 0.06, "{edge}");
    let mid = c
        .iter()
        .filter(low)
        .map(|p| (p[0] - C[0]).hypot(p[1] - C[1]))
        .fold(f64::INFINITY, f64::min);
    assert!(mid < 1.0, "{mid}");
    // on the dome: the top of the cuts at the dome's top (-9.5) less nothing, the ball on it
    let top = c
        .iter()
        .filter(low)
        .map(|p| p[2])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((top - (-9.5)).abs() < 0.05, "{top}");
    // one way in: each ring reached from the last at depth
    let lifts = r
        .tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter(|m| {
            matches!(
                m,
                Move::Rapid3 {
                    z: Some(_),
                    x: None,
                    y: None
                }
            )
        })
        .count();
    assert!(lifts <= 4, "{lifts} lifts");
    // the same area in rows: more lifts or not, it plans too, the same top
    let z = op_parts::run(&project(&[finish("zigzag")]));
    op_parts::assert_clean(&z, "zigzag", 0.02);
}

/// With the pocket's surface picked (its floor, the dome and the filleted walls): rings that
/// follow the pocket's rounded outline, clean.
#[test]
fn rings_on_a_picked_surface_follow_its_outline() {
    let mesh = marcam::mesh::Mesh::load(&op_parts::dir().join("kiri_set.stl")).unwrap();
    let list = marcam::pickables::pickables(
        &mesh,
        marcam::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let pocket = list
        .iter()
        .find(|p| p.kind == "surface" && p.label.starts_with("Surface Z-11.00..-1.00"))
        .expect("the pocket's surface");
    let mut lines = None;
    for pat in ["rings", "zigzag"] {
        let mut o = finish(pat);
        o["x_range"] = json!([0.0, 72.0]);
        o["y_range"] = json!([0.0, 60.0]);
        o["faces"] = json!(pocket.faces);
        let r = op_parts::run(&project(&[o]));
        op_parts::assert_clean(&r, pat, 0.02);
        let lifts = r
            .tps
            .iter()
            .flat_map(|t| t.moves.iter())
            .filter(|m| {
                matches!(
                    m,
                    Move::Rapid3 {
                        z: Some(_),
                        x: None,
                        y: None
                    }
                )
            })
            .count();
        println!(
            "{pat} on the pocket: {:.0} s, {} lines, {lifts} lifts",
            r.secs, r.lines
        );
        if pat == "rings" {
            // inside the pocket (32 mm square, 4 mm corners), down on its floor
            let c = cuts(&r);
            assert!(c
                .iter()
                .filter(|p| p[2] < -2.0)
                .all(|p| (p[0] - C[0]).abs() < 16.0 && (p[1] - C[1]).abs() < 16.0));
            lines = Some(lifts);
        }
    }
    // (7 since the rings keep out of the floor's two through-holes: up and over where one crosses)
    assert!(lines.unwrap() <= 8, "{lines:?} lifts");
}

/// The pocket's surface picked, its two through-holes in it, and the floor at the block's bottom
/// (as the op test project has it): no ring, and no link between rings, goes down a hole. Each
/// once crossed one at depth and the ball fell through it to the level, past the part's bottom
/// (Z-20.6; the holder 9.5 mm into the stock), as rows, which test the faces along each row,
/// never did.
#[test]
fn rings_on_a_picked_surface_keep_out_of_its_holes() {
    let mesh = marcam::mesh::Mesh::load(&op_parts::dir().join("kiri_set.stl")).unwrap();
    let list = marcam::pickables::pickables(
        &mesh,
        marcam::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let pocket = list
        .iter()
        .find(|p| p.kind == "surface" && p.label.starts_with("Surface Z-11.00..-1.00"))
        .expect("the pocket's surface");
    for pat in ["rings", "zigzag"] {
        let mut o = finish(pat);
        o["x_range"] = json!([0.0, 72.0]);
        o["y_range"] = json!([0.0, 60.0]);
        o["faces"] = json!(pocket.faces);
        o["floor"] = json!(-22.0);
        o["step_down"] = json!(1.6);
        let r = op_parts::run(&project(&[o]));
        let low = cuts(&r)
            .into_iter()
            .map(|p| p[2])
            .fold(f64::INFINITY, f64::min);
        // the pocket's floor is at -11 (the ball's tip on it)
        // (the ball's tip rolls a little way over each hole's rim, rows as rings: -12.6, -12.4;
        // down a hole it was at the floor, -22)
        assert!(low > -13.0, "{pat}: down to {low:.3}");
        op_parts::assert_clean(&r, pat, 0.02);
    }
}
