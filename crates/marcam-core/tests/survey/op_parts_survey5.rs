//! (survey item 5: field passes on picked faces, `passes: morph`) on the op test part
//! `op_impeller`: one blade's side picked (its painted triangles), the flowline (op3) on both
//! sides kept to the pick, its passes by angle (the default) against the morph's passes on the
//! pick with item 3's smooth lean. Both plan clean; the morph leaves less of the pick uncut (in
//! more lines: on this short, straight-sided blade the passes by angle are few).

use crate::op_parts;

use marcam::{Mesh, Move, Toolpath};
use serde_json::json;

fn wrap(d: f64) -> f64 {
    (d + 540.0).rem_euclid(360.0) - 180.0
}

/// Distance from the centre of the ball (radius `r`) to the picked triangles' points, sampled
/// every 0.2 mm within `x`: the worst left and the share left over 0.05 mm.
fn centres(tps: &[Toolpath], r: f64, step: f64) -> Vec<[f64; 3]> {
    let mut c: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in tps.iter().flat_map(|t| &t.moves) {
        let p = match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => [0, 1, 2].map(|i| tip[i] + r * axis[i]),
            Move::Cut { x, r: rr, a, .. } => {
                let (s, co) = (-a).to_radians().sin_cos();
                [*x, -(rr + r) * s, (rr + r) * co]
            }
            _ => {
                prev = None;
                continue;
            }
        };
        if let Some(q) = prev {
            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            let n = (d / step).ceil().min(400.0) as usize;
            for k in 1..n {
                let t = k as f64 / n as f64;
                c.push([0, 1, 2].map(|i| q[i] + (p[i] - q[i]) * t));
            }
        }
        c.push(p);
        prev = Some(p);
    }
    c
}

/// What is left on the picked triangles (points over them about 0.2 mm apart, X -18 to -8), the
/// nearest ball (radius `r`) from each: the worst (mm, at most 1) and the share of the points
/// with over 0.05 left.
fn left_on(mesh: &Mesh, ids: &[usize], tps: &[Toolpath], r: f64, x: [f64; 2]) -> (f64, f64) {
    let cs = centres(tps, r, 0.05);
    let cell = 0.5;
    let key = |p: [f64; 3]| [0, 1, 2].map(|i| (p[i] / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (i, &c) in cs.iter().enumerate() {
        grid.entry(key(c)).or_default().push(i);
    }
    let (mut worst, mut over) = (0.0f64, 0usize);
    // (points over each picked triangle about 0.2 mm apart, in X from -18 to -8)
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for &k in ids {
        let t = mesh.triangles[k];
        let l = (0..3)
            .map(|e| {
                let (p, q) = (t[e], t[(e + 1) % 3]);
                (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt()
            })
            .fold(0.0f64, f64::max);
        let n = (l / 0.2).ceil().max(1.0) as usize;
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let p =
                    [0, 1, 2].map(|d| t[0][d] + u * (t[1][d] - t[0][d]) + v * (t[2][d] - t[0][d]));
                if (x[0]..=x[1]).contains(&p[0]) {
                    pts.push(p);
                }
            }
        }
    }
    for &m in &pts {
        let g = key(m);
        let mut best = 1.0f64;
        let reach = ((r + 1.0) / cell).ceil() as i64;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    if let Some(v) = grid.get(&[g[0] + dx, g[1] + dy, g[2] + dz]) {
                        for &i in v {
                            let c = cs[i];
                            let d = (0..3).map(|j| (c[j] - m[j]).powi(2)).sum::<f64>().sqrt();
                            best = best.min(d - r);
                        }
                    }
                }
            }
        }
        let left = best.clamp(0.0, 1.0);
        worst = worst.max(left);
        if left > 0.05 {
            over += 1;
        }
    }
    (worst, over as f64 / pts.len().max(1) as f64)
}

/// A plan's numbers (printed).
/// One blade's side: the triangles of the blades' faces (normal across the radius) between the
/// hub and the tip, those facing A+ and of the blade nearest A 0 at X -6, untwisted along X.
fn blade_side(mesh: &Mesh) -> Vec<bool> {
    let mut cand = Vec::new();
    for (k, t) in mesh.triangles.iter().enumerate() {
        let m = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        let e1 = [0, 1, 2].map(|i| t[1][i] - t[0][i]);
        let e2 = [0, 1, 2].map(|i| t[2][i] - t[0][i]);
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
        let (r, phi) = (m[1].hypot(m[2]), m[2].atan2(m[1]));
        let tan = [0.0, -phi.sin(), phi.cos()];
        let across = (n[1] * tan[1] + n[2] * tan[2]) / l;
        if (-9.5..=-2.5).contains(&m[0]) && (4.3..=6.8).contains(&r) && across > 0.6 {
            cand.push((k, m[0], phi.to_degrees()));
        }
    }
    // (the twist's sense: the one that lines each blade up along X)
    let spread = |s: f64| {
        cand.iter()
            .map(|&(_, x, phi)| wrap(4.0 * (phi - s * 45.0 / 8.0 * (x + 6.0))).abs())
            .sum::<f64>()
    };
    let s = if spread(1.0) < spread(-1.0) {
        1.0
    } else {
        -1.0
    };
    let mut on = vec![false; mesh.triangles.len()];
    eprintln!("{} candidates, twist sense {s}", cand.len());
    let near = cand
        .iter()
        .map(|&(_, x, phi)| phi - s * 45.0 / 8.0 * (x + 6.0))
        .min_by(|a, b| wrap(*a).abs().total_cmp(&wrap(*b).abs()))
        .unwrap();
    for &(k, x, phi) in &cand {
        if wrap(phi - s * 45.0 / 8.0 * (x + 6.0) - near).abs() < 30.0 {
            on[k] = true;
        }
    }
    on
}

#[test]
fn op_impeller_morph_passes_on_a_picked_blade_side() {
    let mesh = Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let on = blade_side(&mesh);
    let ids: Vec<usize> = (0..on.len()).filter(|&k| on[k]).collect();
    eprintln!("{} triangles picked of {}", ids.len(), on.len());
    // (one blade's side, all along it)
    let xs = ids.iter().map(|&k| mesh.triangles[k][0][0]);
    let (lo, hi) = xs.fold((0.0f64, -20.0f64), |(l, h), x| (l.min(x), h.max(x)));
    assert!(lo < -9.0 && hi > -3.0, "{lo}..{hi}");
    assert!(ids.len() > 50, "{}", ids.len());
    let id = marcam::surface::painted_id(&on);
    let p = op_parts::project("op_impeller");
    let flow = |extra: serde_json::Value| {
        let mut w = op_parts::op(&p, "setup1", "op3");
        w["id"] = json!("survey5");
        w["x_range"] = json!([-10.0, -2.0]);
        w["sides"] = json!("both");
        w["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [id]}]);
        w.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[w]));
        let (worst, over) = left_on(&mesh, &ids, &r.tps, 1.0, [-9.5, -2.5]);
        eprintln!(
            "{extra}: {} lines, {:.0} s, worst left {worst:.3}, {:.1}% over 0.05, gouge {:.4}",
            r.lines,
            r.secs,
            100.0 * over,
            r.gouge
        );
        (r, worst, over)
    };
    let (angle, a_worst, a_over) = flow(json!({}));
    let (morph, m_worst, m_over) = flow(json!({"passes": "morph", "lean": "smooth"}));
    op_parts::assert_clean(&angle, "passes by angle", 0.01);
    op_parts::assert_clean(&morph, "morph passes", 0.01);
    // (12-12: 17.0% of the pick left over 0.05 mm by angle, 8.4% by the morph; worst 0.229 and
    // 0.164 mm; 493 and 905 lines: the morph's passes span the whole side, root to tip)
    assert!(m_over < a_over, "{m_over} against {a_over}");
    assert!(m_worst <= a_worst, "{m_worst} against {a_worst}");
    assert!((0.067..0.101).contains(&m_over), "{m_over}");
    assert!((720..1090).contains(&morph.lines), "{} lines", morph.lines);
}
