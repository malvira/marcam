//! (survey item 9: rotary deburr along the edge's bisector, `tool_axis: bisector`) on the op test
//! part `op_impeller`: its rotary deburr (op5, the blades' edges) after the roughing (op1: on the
//! whole bar the holder check leaves every edge), over the axis (the default) and along the
//! bisector. Both plan clean; the chamfer's two legs (where a 90 degree cone meets each face,
//! across the edge, as `tests/deburr_bisector.rs` measures them) alike either way (the blades
//! stand on the radius); along the bisector the bit reaches twice as much of the edges.

mod op_parts;

use marcam::{Mesh, Move, Toolpath};
use serde_json::json;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    a.map(|c| c / l)
}

/// The cut points measured and the legs' ratio there (mean, worst).
fn legs(tps: &[Toolpath], m: &Mesh) -> (usize, f64, f64) {
    let normals: Vec<([[f64; 3]; 3], [f64; 3])> = m
        .triangles
        .iter()
        .map(|t| (*t, unit(cross(sub(t[1], t[0]), sub(t[2], t[0])))))
        .collect();
    let near = |p: [f64; 3], t: &[[f64; 3]; 3]| {
        // (distance to the triangle's edges, enough here: the edge point is on one)
        (0..3)
            .map(|e| {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                let u = sub(b, a);
                let s = (dot(sub(p, a), u) / dot(u, u).max(1e-12)).clamp(0.0, 1.0);
                let q = [0, 1, 2].map(|i| a[i] + s * u[i]);
                dot(sub(p, q), sub(p, q)).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    };
    let depth = 0.3;
    let (mut sum, mut worst, mut n) = (0.0, 1.0f64, 0usize);
    // (the deburring's moves alone: after its comment)
    let mut on = false;
    for mv in tps.iter().flat_map(|t| &t.moves) {
        if let Move::Comment { text } = mv {
            on = text.contains("rotary deburr");
        }
        if !on {
            continue;
        }
        let (tip, axis) = match *mv {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => (tip, axis),
            Move::Cut { x, r, a, .. } => (
                marcam::kinematics::to_part([x, 0.0, r], a),
                marcam::kinematics::to_part([0.0, 0.0, 1.0], a),
            ),
            _ => continue,
        };
        let e = [0, 1, 2].map(|i| tip[i] + depth * axis[i]);
        let ns: Vec<[f64; 3]> = normals
            .iter()
            .filter(|(t, _)| near(e, t) < 0.02)
            .map(|(_, n)| *n)
            .collect();
        if ns.len() < 2 {
            continue;
        }
        let (mut n1, mut n2, mut lo) = (ns[0], ns[0], 2.0);
        for &a in &ns {
            for &b in &ns {
                if dot(a, b) < lo {
                    (n1, n2, lo) = (a, b, dot(a, b));
                }
            }
        }
        if lo > 0.7 {
            continue;
        }
        let te = unit(cross(n1, n2));
        let leg = |ni: [f64; 3], nj: [f64; 3]| {
            let mut u = unit(cross(te, ni));
            if dot(u, nj) > 0.0 {
                u = u.map(|c| -c);
            }
            let ud = dot(u, axis);
            let perp = dot(sub(u, axis.map(|c| c * ud)), sub(u, axis.map(|c| c * ud))).sqrt();
            let den = perp - ud;
            if den <= 1e-9 {
                f64::INFINITY
            } else {
                depth / den
            }
        };
        let (s1, s2) = (leg(n1, n2), leg(n2, n1));
        let ratio = s1.max(s2) / s1.min(s2);
        if !ratio.is_finite() {
            continue;
        }
        sum += ratio;
        worst = worst.max(ratio);
        n += 1;
    }
    (n, sum / n.max(1) as f64, worst)
}

#[test]
fn op_impeller_deburr_along_the_bisector() {
    let mesh = Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let p = op_parts::project("op_impeller");
    let deburr = |axis: &str| {
        let mut d = op_parts::op(&p, "setup1", "op5");
        d["id"] = json!(format!("survey9_{axis}"));
        d["tool_axis"] = json!(axis);
        let r = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[d]));
        let (n, mean, worst) = legs(&r.tps, &mesh);
        eprintln!(
            "{axis}: {} lines, {:.0} s, {n} points measured, legs' ratio mean {mean:.3} worst {worst:.3}, gouge {:.4}",
            r.lines, r.secs, r.gouge
        );
        (r, n, mean, worst)
    };
    let (over, on, om, ow) = deburr("over_axis");
    let (bis, bn, bm, bw) = deburr("bisector");
    op_parts::assert_clean(&over, "over the axis", 0.01);
    op_parts::assert_clean(&bis, "along the bisector", 0.01);
    // (12-12: 318 points over the axis, legs 1.017 mean and 1.179 worst, 8,113 lines, 2,162 s;
    // 681 along the bisector, 1.026 and 1.219, 9,077 lines, 3,622 s: the impeller's blades stand
    // on the radius, so over the axis already cuts them evenly where it reaches; the bisector
    // reaches over twice as much of the edges)
    assert!(2 * bn > 3 * on, "{bn} points against {on}");
    assert!(bm < 1.06 && om < 1.06, "legs {bm} {om}");
    assert!(bw < 1.5 && ow < 1.5, "worst legs {bw} {ow}");
    assert!((545..820).contains(&bn), "{bn} points");
}
