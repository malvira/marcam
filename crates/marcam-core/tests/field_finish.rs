//! Rotary flowline's field passes on picked faces (`passes: morph | geodesic`, the toolpath
//! survey's item 5) against its passes by angle (`angle`, as before), on the same picks: a twisted,
//! leaning blade's side and the hub floor of a channel, with fillets at the blades' roots. The
//! morph's passes stay on the picks and cover them, nothing gouged, the program clean.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) along X from -26 to 0 with `count` blades from X -18 to -8, out to radius
/// 10, twisting `twist` degrees a mm along X and leaning from `lean[0]` to `lean[1]` degrees,
/// each with a fillet of radius `fillet` at its root.
pub fn bladed(count: usize, twist: f64, lean: [f64; 2], fillet: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let (x0, x1, half): (f64, f64, f64) = (-18.0, -8.0, 0.6);
    // the blade's section (v across it, r out from the axis), one side up, the other down
    let mut sec: Vec<[f64; 2]> = Vec::new();
    let arc = 6;
    sec.push([half + fillet, 3.8]);
    for k in 0..=arc {
        let th = std::f64::consts::FRAC_PI_2 * k as f64 / arc as f64;
        sec.push([
            half + fillet - fillet * th.sin(),
            4.0 + fillet - fillet * th.cos(),
        ]);
    }
    sec.push([half, 10.0]);
    let right = sec.clone();
    sec.extend(right.iter().rev().map(|p| [-p[0], p[1]]));
    let n = sec.len();
    let slices = ((x1 - x0) / 0.5).round() as usize;
    for b in 0..count {
        let ring = |x: f64| -> Vec<[f64; 3]> {
            let ang = (b as f64 * 360.0 / count as f64 + twist * (x - x0)).to_radians();
            let (s, c) = ang.sin_cos();
            let shear = (lean[0] + (lean[1] - lean[0]) * (x - x0) / (x1 - x0))
                .to_radians()
                .tan();
            sec.iter()
                .map(|&[v, r]| {
                    let v = v + shear * r;
                    [x, r * c - v * s, r * s + v * c]
                })
                .collect()
        };
        for j in 0..slices {
            let xa = x0 + (x1 - x0) * j as f64 / slices as f64;
            let xb = x0 + (x1 - x0) * (j + 1) as f64 / slices as f64;
            let (a, bb) = (ring(xa), ring(xb));
            for i in 0..n {
                let k = (i + 1) % n;
                // (wound to face out)
                t.push([a[i], bb[k], a[k]]);
                t.push([a[i], bb[i], bb[k]]);
            }
            if j == 0 || j + 1 == slices {
                let r = if j == 0 { &a } else { &bb };
                let c = [r[0][0], 0.0, 0.0];
                let cen = r.iter().fold([0.0; 3], |m, p| {
                    [c[0], m[1] + p[1] / n as f64, m[2] + p[2] / n as f64]
                });
                for i in 0..n {
                    let k = (i + 1) % n;
                    if j == 0 {
                        t.push([cen, r[i], r[k]]);
                    } else {
                        t.push([cen, r[k], r[i]]);
                    }
                }
            }
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn job(op: Value) -> Job {
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

fn wrap(d: f64) -> f64 {
    (d + 540.0).rem_euclid(360.0) - 180.0
}

/// The picks: the triangles `on` says, as a painted face id.
fn picks(mesh: &Mesh, on: impl Fn([f64; 3], [f64; 3]) -> bool) -> (String, Vec<usize>) {
    let mut flags = vec![false; mesh.triangles.len()];
    let mut ids = Vec::new();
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
        if on(m, n.map(|c| c / l)) {
            flags[k] = true;
            ids.push(k);
        }
    }
    (marcam::surface::painted_id(&flags), ids)
}

/// The picks: the triangles `on` says (by their corners), as a painted face id.
fn picks_tri(mesh: &Mesh, on: impl Fn(&[[f64; 3]; 3]) -> bool) -> (String, Vec<usize>) {
    let flags: Vec<bool> = mesh.triangles.iter().map(&on).collect();
    let ids = (0..flags.len()).filter(|&k| flags[k]).collect();
    (marcam::surface::painted_id(&flags), ids)
}

/// Ball centres along the program's feed moves, every `step` mm.
fn centres(tps: &[Toolpath], r: f64, step: f64) -> Vec<[f64; 3]> {
    let mut c: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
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
fn left_on(mesh: &Mesh, ids: &[usize], tps: &[Toolpath], r: f64) -> (f64, f64) {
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
                if (-18.0..=-8.0).contains(&p[0]) {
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
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default)]
struct Numbers {
    moves: usize,
    /// Rapids (to and from the safe radius).
    rapids: usize,
    /// The worst left on the picks (mm) and the share of them with over 0.05 mm left.
    worst: f64,
    over: f64,
    gouge: f64,
    ms: u128,
}

/// The op planned on the picks, checked (no gouge, the posted program clean) and measured.
fn plan(op: Value, mesh: &Mesh, ids: &[usize]) -> Numbers {
    let j = job(op.clone());
    let t0 = std::time::Instant::now();
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let ms = t0.elapsed().as_millis();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = marcam::verify_gcode(
        &marcam::post(&tps[0], &profile.post),
        &marcam::limits_for(&tps[0], &profile.post),
    );
    assert!(issues.is_empty(), "{op}: {issues:?}");
    let g = marcam::gouge_check(&j, &tps, Some(mesh)).unwrap();
    assert!(
        g[0].max_depth < 0.01 && g[0].ops.is_empty(),
        "{op}: {:?}",
        g[0]
    );
    let (worst, over) = left_on(mesh, ids, &tps, 1.0);
    Numbers {
        moves: tps[0].moves.len(),
        rapids: tps[0]
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Pose { feed: None, .. } | Move::Rapid { .. }))
            .count(),
        worst,
        over,
        gouge: g[0].max_depth,
        ms,
    }
}

fn with(mut op: Value, extra: Value) -> Value {
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    op
}

/// A twisted, leaning blade's side picked: the morph's passes cover it at least as well as the
/// passes by angle (with the smooth lean in fewer moves, less left at worst); the geodesic rings
/// too; nothing gouged, the programs clean.
#[test]
fn morph_passes_cover_a_picked_blade_side() {
    let mesh = bladed(4, 2.0, [12.0, 12.0], 0.5);
    let (id, ids) = picks(&mesh, |m, n| {
        let (r, phi) = (m[1].hypot(m[2]), m[2].atan2(m[1]).to_degrees());
        let blade = 2.0 * (m[0] + 18.0);
        let t = [0.0, -phi.to_radians().sin(), phi.to_radians().cos()];
        (-18.0..=-8.0).contains(&m[0])
            && (4.6..=9.8).contains(&r)
            && wrap(phi - blade).abs() < 40.0
            && n[0] * t[0] + n[1] * t[1] + n[2] * t[2] > 0.6
    });
    assert!(ids.len() > 50, "{}", ids.len());
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-18.0, -8.0],
        "stepover_mm": 0.4, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "sides": "both", "fillet_pencil": false, "edge_wrap": false, "faces": [id],
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    let angle = plan(with(op.clone(), json!({"passes": "angle"})), &mesh, &ids);
    let morph = plan(with(op.clone(), json!({"passes": "morph"})), &mesh, &ids);
    let smooth = plan(
        with(op.clone(), json!({"passes": "morph", "lean": "smooth"})),
        &mesh,
        &ids,
    );
    let rings = plan(
        with(op, json!({"passes": "geodesic", "lean": "smooth"})),
        &mesh,
        &ids,
    );
    eprintln!("blade side: morph, smooth lean {smooth:?}");
    eprintln!(
        "blade side: angle {angle:?}\nblade side: morph {morph:?}\nblade side: geodesic {rings:?}"
    );
    assert!(morph.over <= angle.over + 0.01, "{morph:?} {angle:?}");
    assert!(
        smooth.over <= angle.over + 0.01 && smooth.worst <= angle.worst,
        "{smooth:?} {angle:?}"
    );
    assert!(smooth.moves < angle.moves, "{smooth:?} {angle:?}");
    assert!(rings.over <= angle.over + 0.01, "{rings:?} {angle:?}");
}

/// A channel's hub floor picked, between two blades: the morph's passes, from one blade's root to
/// the other's, cover it as well as the passes by angle over the axis.
#[test]
fn morph_passes_cover_a_picked_channel_floor() {
    let mesh = bladed(4, 2.0, [12.0, 12.0], 0.5);
    // (the hub's strips whose corners are all between the two blades' feet, whole)
    let (id, ids) = picks_tri(&mesh, |t| {
        t.iter().all(|p| {
            let (r, phi) = (p[1].hypot(p[2]), p[2].atan2(p[1]).to_degrees());
            (r - 4.0).abs() < 0.02 && (32.0..=82.0).contains(&phi)
        })
    });
    assert!(ids.len() > 20, "{}", ids.len());
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-18.0, -8.0],
        "stepover_mm": 0.4, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "faces": [id], "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    let angle = plan(with(op.clone(), json!({"passes": "angle"})), &mesh, &ids);
    let morph = plan(with(op, json!({"passes": "morph"})), &mesh, &ids);
    eprintln!("floor: angle {angle:?}\nfloor: morph {morph:?}");
    assert!(morph.over <= angle.over + 0.01, "{morph:?} {angle:?}");
}

/// `angle` is the passes as they were: the same moves as with no `passes` at all.
#[test]
fn angle_is_as_it_was() {
    let mesh = bladed(4, 2.0, [12.0, 12.0], 0.5);
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.5, "sample_mm": 0.3, "span": "sector", "sides": "plus",
        "fillet_pencil": false, "edge_wrap": false, "feed": 375.0, "plunge_feed": 60.0});
    let a = marcam::plan_with_mesh(&job(op.clone()), Some(&mesh)).unwrap();
    let b =
        marcam::plan_with_mesh(&job(with(op, json!({"passes": "angle"}))), Some(&mesh)).unwrap();
    assert_eq!(
        serde_json::to_string(&a[0].moves).unwrap(),
        serde_json::to_string(&b[0].moves).unwrap()
    );
}
