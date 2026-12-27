//! Rotary flowline's wrap round the blades' ends, the end faces (review item C4,
//! `wrap_end_faces`): a blade that ends less than two ball radii and a sample before the part
//! does (`2.0 * ball + op.sample_mm`, `ball` the radius; Mar's impeller: its leading edges, 1.5
//! to 2 mm behind the hub's front) is taken for the part's own end and not wrapped. With `wrap_end_faces` such an end is wrapped, each level only where the
//! tip is in the X range and over the part, and the tool stays upright over the axis.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4, X -26 to 0) with four upright blades 1.2 mm thick to 10 mm off the axis,
/// from `x0` to `x1`, their ends square across the axis.
fn blades_over(x0: f64, x1: f64) -> Mesh {
    blades(|_| x0, |_| x1, 0.0)
}

/// The hub with four upright blades 1.2 mm thick from `r0` off the axis to 10, their ends at X
/// `x0(r)` and `x1(r)` at `r` off the axis (straight between `r0` and 10: an end face that leans).
fn blades(x0: impl Fn(f64) -> f64, x1: impl Fn(f64) -> f64, r0: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: &dyn Fn(f64) -> f64| {
            [
                p(x(r0), -0.6, r0),
                p(x(r0), 0.6, r0),
                p(x(10.0), 0.6, 10.0),
                p(x(10.0), -0.6, 10.0),
            ]
        };
        let (a, b) = (ring(&x0), ring(&x1));
        for i in 0..4 {
            let j = (i + 1) % 4;
            t.push([a[i], a[j], b[j]]);
            t.push([a[i], b[j], b[i]]);
        }
        t.push([a[0], a[2], a[1]]);
        t.push([a[0], a[3], a[2]]);
        t.push([b[0], b[1], b[2]]);
        t.push([b[0], b[2], b[3]]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn job(extra: Value) -> Job {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-15.0, 0.0],
        "stepover_mm": 0.25, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "sides": "both", "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

fn distance(p: [f64; 3], t: &[[f64; 3]; 3]) -> f64 {
    // (sampled finely: the closest of the triangle's points)
    let mut best = f64::INFINITY;
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
    let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let (u, v, w) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0]));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let det = uu * vv - uv * uv;
    if det > 1e-12 {
        let (s, r) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
        if s >= 0.0 && r >= 0.0 && s + r <= 1.0 {
            let q = [0, 1, 2].map(|k| t[0][k] + s * u[k] + r * v[k]);
            best = dot(sub(p, q), sub(p, q)).sqrt();
        }
    }
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let e = sub(b, a);
        let s = (dot(sub(p, a), e) / dot(e, e).max(1e-12)).clamp(0.0, 1.0);
        let q = [0, 1, 2].map(|i| a[i] + s * e[i]);
        best = best.min(dot(sub(p, q), sub(p, q)).sqrt());
    }
    best
}

/// The posed moves' ball centres (radius 1), every 0.02 mm along the feed moves.
fn swept_centres(tps: &[Toolpath]) -> Vec<[f64; 3]> {
    let mut centres: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
        let p = match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => [0, 1, 2].map(|i| tip[i] + axis[i]),
            _ => {
                prev = None;
                continue;
            }
        };
        if let Some(q) = prev {
            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            let n = (d / 0.02).ceil().min(200.0) as usize;
            for k in 1..n {
                let t = k as f64 / n as f64;
                centres.push([0, 1, 2].map(|i| q[i] + (p[i] - q[i]) * t));
            }
        }
        centres.push(p);
        prev = Some(p);
    }
    centres
}

/// Planned, its G-code verified for the Z1's 4th axis, the ball's centre (along its moves) never
/// nearer the part than its radius but for 0.01 mm (round a blade's end the drop checks take the
/// blade's height beside its end face for a gouge: the part's own triangles here, as
/// `flowline_sides.rs`'s `plan_ends`, and here with the wrap off too); then the simulated stock:
/// nothing cut into the part, and no rapid through the stock.
fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra);
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{} issues", issues.len());
    }
    let mut worst = (0.0f64, [0.0; 3]);
    for c in swept_centres(&tps) {
        let d = mesh
            .triangles
            .iter()
            .map(|t| distance(c, t))
            .fold(f64::INFINITY, f64::min);
        if 1.0 - d > worst.0 {
            worst = (1.0 - d, c);
        }
    }
    assert!(worst.0 < 0.01, "{worst:?}");
    let s = marcam::simulate_job(&j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let (stats, d) = (&s.programs[0].1, &s.programs[0].2);
    assert!(stats.rapid_hits.is_empty(), "{:?}", stats.rapid_hits);
    assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{d:?}");
    tps
}

/// What the ball leaves on the blades' end faces at `x` (they look along +X): the most, and the
/// share with more than 0.02 mm, over points 0.2 mm apart across each face and 0.25 mm up it,
/// from a ball's radius over the hub to half a millimetre under the tip.
fn left_on_end_faces(tps: &[Toolpath], x: f64) -> (f64, f64) {
    left_on(tps, |_| x, 0.0, 9.5)
}

/// What the ball leaves on the blades' end faces at X `x(r)` at `r` off the axis, leaning by
/// `lean` degrees (the face's normal turned from +X towards the blade's tip; past 90 degrees it
/// looks along -X): as [`left_on_end_faces`].
fn left_on(tps: &[Toolpath], x: impl Fn(f64) -> f64, lean: f64, top: f64) -> (f64, f64) {
    let (ls, lc) = lean.to_radians().sin_cos();
    let mid = x(7.5);
    let cs: Vec<[f64; 3]> = swept_centres(tps)
        .into_iter()
        .filter(|c| (c[0] - mid).abs() < 4.0)
        .collect();
    let (mut worst, mut over, mut all) = (0.0f64, 0usize, 0usize);
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let n = [lc, -ls * s, ls * c];
        let nz = ((top - 5.25) / 0.25).round() as usize + 1;
        for iz in 0..nz {
            for iy in 0..5 {
                let (y, z) = (-0.4 + 0.2 * iy as f64, (5.25 + 0.25 * iz as f64).min(top));
                let q = [x(z), y * c - z * s, y * s + z * c];
                let out = cs
                    .iter()
                    .filter_map(|p| {
                        let d = [0, 1, 2].map(|i| p[i] - q[i]);
                        let along: f64 = (0..3).map(|i| d[i] * n[i]).sum();
                        let off2 = (0..3).map(|i| d[i] * d[i]).sum::<f64>() - along * along;
                        (off2 < 1.0 && along > 0.0).then(|| (along - (1.0 - off2).sqrt()).max(0.0))
                    })
                    .fold(1.0f64, f64::min);
                worst = worst.max(out);
                all += 1;
                if out > 0.02 {
                    over += 1;
                }
            }
        }
    }
    (worst, over as f64 / all as f64)
}

/// Blades that end 1.5 mm behind the part's front (less than a tool's width of hub past them):
/// unset, their ends are not wrapped and the end faces keep what the side passes leave; on, the
/// faces are finished from the tip to a ball's radius over the hub. The offset worked out (here
/// over the axis) and typed, 2 mm, as Mar's impeller has.
#[test]
fn an_end_near_the_parts_end_is_wrapped() {
    let mesh = blades_over(-18.0, -1.5);
    for y in [0.0, 2.0] {
        let off = left_on_end_faces(&plan(json!({"y_offset": y}), &mesh), -1.5);
        let on = left_on_end_faces(
            &plan(json!({"y_offset": y, "wrap_end_faces": true}), &mesh),
            -1.5,
        );
        eprintln!("offset {y}: unset {off:?}, on {on:?}");
        assert!(off.0 > 0.3 && off.1 > 0.5, "offset {y}: {off:?}");
        assert!(on.0 < 0.02 && on.1 == 0.0, "offset {y}: {on:?}");
    }
}

/// An end face that leans back 20 degrees (1.5 mm behind the part's front at the hub, 3.7 at
/// the tip, looking along +X and up), measured up to 0.1 mm under the tip. With the offset worked
/// out (here over the axis) the side passes come down it and finish it, the option off or on.
/// With a 2 mm offset typed unset it is not wrapped and 38% of it keeps up to 1 mm (45% when this
/// test was written); on, it is
/// finished to the tip: the wrap's levels start at the blade's own top, on its middle plane round
/// the origin's A (from the origin itself, as the default wrap took them before the fix for
/// offsets of 4 mm and more, 15% kept up to 0.27 mm, the band under the tip unwrapped; off the
/// axis the default wrap now walks to the blade's top too).
#[test]
fn a_leaning_end_face_is_wrapped() {
    let tan = 20f64.to_radians().tan();
    let x1 = move |r: f64| -1.5 - (r - 4.0) * tan;
    let mesh = blades(|_| -18.0, x1, 0.0);
    for y in [0.0, 2.0] {
        let off = left_on(&plan(json!({"y_offset": y}), &mesh), x1, 20.0, 9.9);
        let on = left_on(
            &plan(json!({"y_offset": y, "wrap_end_faces": true}), &mesh),
            x1,
            20.0,
            9.9,
        );
        eprintln!("offset {y}: unset {off:?}, on {on:?}");
        if y == 0.0 {
            assert!(off.0 < 0.02 && off.1 == 0.0, "offset {y}: {off:?}");
        } else {
            assert!(off.0 > 0.3 && off.1 > 0.3, "offset {y}: {off:?}");
        }
        assert!(on.0 < 0.02 && on.1 == 0.0, "offset {y}: {on:?}");
    }
}

/// The hub with four upright blades 1.2 mm thick from X -18 to -1.5, square ends, their tip
/// `back` off the axis at X -18 and down straight to 7 at the end (a mixed-flow impeller's
/// blades, whose tip rises away from the leading edge).
fn sloped_blades(back: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: f64, r: f64| [p(x, -0.6, 3.9), p(x, 0.6, 3.9), p(x, 0.6, r), p(x, -0.6, r)];
        let (a, b) = (ring(-18.0, back), ring(-1.5, 7.0));
        for i in 0..4 {
            let j = (i + 1) % 4;
            t.push([a[i], a[j], b[j]]);
            t.push([a[i], b[j], b[i]]);
        }
        t.push([a[0], a[2], a[1]]);
        t.push([a[0], a[3], a[2]]);
        t.push([b[0], b[1], b[2]]);
        t.push([b[0], b[2], b[3]]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// Blades whose tip rises away from their end (7 off the axis at the end, 1.5 mm behind the
/// part's front, to 10.3 or 8 at X -18), measured up to 0.1 mm under the end's tip. Unset they
/// are not wrapped and the end faces keep up to 0.45 mm; on, finished. The wrap's levels start at
/// the end's own top: taken from the blade's highest point further back (walking back
/// along X while the tip still rose) they were all over the end, none reached round it, and the
/// faces kept as much as unset. The offset worked out (over the axis) and typed, 2 mm.
#[test]
fn an_end_whose_tip_rises_behind_it_is_wrapped() {
    for back in [10.3, 8.0] {
        let mesh = sloped_blades(back);
        for y in [0.0, 2.0] {
            let off = left_on(&plan(json!({"y_offset": y}), &mesh), |_| -1.5, 0.0, 6.9);
            let on = left_on(
                &plan(json!({"y_offset": y, "wrap_end_faces": true}), &mesh),
                |_| -1.5,
                0.0,
                6.9,
            );
            eprintln!("tip {back} at the back, offset {y}: unset {off:?}, on {on:?}");
            assert!(off.0 > 0.1 && off.1 > 0.3, "{back}, offset {y}: {off:?}");
            assert!(on.0 < 0.02 && on.1 == 0.0, "{back}, offset {y}: {on:?}");
        }
    }
}

/// The chuck's end: blades that start 1.5 mm in front of the part's back end (X -26), their end
/// faces looking along -X. Unset not wrapped; on, finished, the tip never behind the part.
#[test]
fn an_end_near_the_chucks_end_is_wrapped() {
    let mesh = blades_over(-24.5, -8.0);
    for y in [0.0, 2.0] {
        let e = json!({"x_range": [-26.0, -12.0], "y_offset": y});
        let off = left_on(&plan(e.clone(), &mesh), |_| -24.5, 180.0, 9.5);
        let mut e = e;
        e["wrap_end_faces"] = json!(true);
        let tps = plan(e, &mesh);
        for m in &tps[0].moves {
            if let Move::Pose { tip, .. } = m {
                assert!(tip[0] >= -26.0 - 1e-6, "{tip:?}");
            }
        }
        let on = left_on(&tps, |_| -24.5, 180.0, 9.5);
        eprintln!("offset {y}: unset {off:?}, on {on:?}");
        assert!(off.0 > 0.3 && off.1 > 0.5, "offset {y}: {off:?}");
        assert!(on.0 < 0.02 && on.1 == 0.0, "offset {y}: {on:?}");
    }
}

/// Blades that run 1.5 mm past the hub's front, nothing under them there, one of them on to 3 mm
/// (so the part's X extent goes past the others' ends): round the others' ends the tool is in the
/// part's X extent, but beside each blade nothing is under it, and its levels there would go down
/// past the hub's front (the bar's stock past the part's end) to the hub's radius. A level with
/// nothing under any of its points is left out: the option adds levels there (the top ones, the
/// blade under them; 472 and 622 moves with the offset worked out and typed), and none of the
/// moves it adds is past the hub's front less than 6 mm off the axis (without that test: down to
/// 4 mm).
#[test]
fn no_level_where_nothing_is_under_the_tool() {
    let long = blades(|_| -18.0, |_| 3.0, 3.9);
    let mut mesh = blades(|_| -18.0, |_| 1.5, 3.9);
    let hub = mesh.triangles.len() - 4 * 12;
    mesh.triangles[hub..hub + 12].copy_from_slice(&long.triangles[hub..hub + 12]);
    let key = |t: &[f64; 3]| t.map(|v| (v * 1000.0).round() as i64);
    for y in [0.0, 2.0] {
        let tips = |on: bool| {
            let e = json!({"x_range": [-15.0, 4.0], "y_offset": y, "wrap_end_faces": on});
            marcam::plan_with_mesh(&job(e), Some(&mesh)).unwrap()[0]
                .moves
                .iter()
                .filter_map(|m| match m {
                    Move::Pose {
                        tip, feed: Some(_), ..
                    } => Some(*tip),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let off: std::collections::HashSet<_> = tips(false).iter().map(key).collect();
        let added: Vec<[f64; 3]> = tips(true)
            .into_iter()
            .filter(|t| !off.contains(&key(t)))
            .collect();
        let lowest = added
            .iter()
            .filter(|t| t[0] > 0.25)
            .map(|t| t[1].hypot(t[2]))
            .fold(f64::INFINITY, f64::min);
        eprintln!(
            "offset {y}: {} moves added, the lowest past the hub's front {lowest}",
            added.len()
        );
        assert!(off.len() > 100, "offset {y}");
        assert!(added.len() > 100, "offset {y}: {} added", added.len());
        assert!(lowest > 6.0, "offset {y}: {lowest}");
    }
}

/// Even on the surface (`pass_spacing: on_surface`, review item C2): the same.
#[test]
fn on_the_surface_too() {
    let mesh = blades_over(-18.0, -1.5);
    let e = json!({"y_offset": 2.0, "pass_spacing": "on_surface"});
    let off = left_on_end_faces(&plan(e.clone(), &mesh), -1.5);
    let mut e = e;
    e["wrap_end_faces"] = json!(true);
    let on = left_on_end_faces(&plan(e, &mesh), -1.5);
    eprintln!("unset {off:?}, on {on:?}");
    assert!(off.0 > 0.3 && off.1 > 0.5, "{off:?}");
    assert!(on.0 < 0.02 && on.1 == 0.0, "{on:?}");
}

/// One way (`cut_direction: one_way`, review item C3) with the end faces wrapped (blades ending
/// 1.5 mm behind the part's front, a 2 mm offset typed): every level round an end goes clockwise
/// seen down the tool, as `flowline_cut_direction.rs` measures it (the area the ball's centre,
/// unrolled, closes with the line back to its start is negative), the end faces finished, no
/// rapid through the stock ([`plan`]). Unset, nothing is wrapped there.
#[test]
fn one_way_wraps_the_end_faces_clockwise() {
    let mesh = blades_over(-18.0, -1.5);
    let e = json!({"y_offset": 2.0, "cut_direction": "one_way"});
    let off = plan(e.clone(), &mesh);
    let mut e = e;
    e["wrap_end_faces"] = json!(true);
    let on = plan(e, &mesh);
    let (lo, lf) = (levels(&off), levels(&on));
    let left = left_on_end_faces(&on, -1.5);
    eprintln!(
        "unset {} levels; on {} levels, areas {:?}, left {left:?}",
        lo.len(),
        lf.len(),
        &lf[..lf.len().min(6)]
    );
    assert!(lo.is_empty(), "{lo:?}");
    assert!(lf.len() > 10 && lf.iter().all(|&a| a < -0.1), "{lf:?}");
    assert!(left.0 < 0.02 && left.1 == 0.0, "{left:?}");
}

/// The levels round the blades' ends of a plan: its stretches (feed moves between rapids) that
/// go more than a millimetre along X each way, each the area its ball's centre (unrolled: X, and
/// round the axis, up towards +Y under the tool) closes with the line back to its start (mm2,
/// anticlockwise positive), as `flowline_cut_direction.rs`'s `Stretch::area`.
fn levels(tps: &[Toolpath]) -> Vec<f64> {
    let mut out = Vec::new();
    // (along X each way, the area, where it has got to)
    let mut cur: Option<([f64; 2], f64, [f64; 2])> = None;
    let mut prev: Option<[f64; 3]> = None;
    let mut close = |c: Option<([f64; 2], f64, [f64; 2])>| {
        if let Some((x, a, _)) = c {
            if x[0] > 1.0 && x[1] > 1.0 {
                out.push(a);
            }
        }
    };
    for m in &tps[0].moves {
        let Move::Pose { tip, axis, feed } = m else {
            continue;
        };
        let e1 = [0, 1, 2].map(|i| tip[i] + axis[i]);
        match (feed, prev) {
            (Some(_), Some(e0)) => {
                let s = cur.get_or_insert(([0.0; 2], 0.0, [0.0; 2]));
                let dx = e1[0] - e0[0];
                s.0[usize::from(dx < 0.0)] += dx.abs();
                let round = (e1[1] * e0[2] - e1[2] * e0[1]).atan2(e1[1] * e0[1] + e1[2] * e0[2])
                    * e0[1].hypot(e0[2]);
                let to = [s.2[0] + dx, s.2[1] + round];
                s.1 += 0.5 * (s.2[0] * to[1] - to[0] * s.2[1]);
                s.2 = to;
            }
            (None, _) => close(cur.take()),
            _ => {}
        }
        prev = Some(e1);
    }
    close(cur);
    out
}

/// Blades that end well before the part does, a typed offset of 2 mm and worked out: the ends
/// are wrapped either way (the wrap finds the blade under the tool over the axis since the fix
/// for a typed offset, `flowline_wrap_y_offset.rs`), and their end faces finished with the
/// option on as off.
#[test]
fn an_end_well_inside_is_finished_either_way() {
    let mesh = blades_over(-18.0, -8.0);
    for y in [json!(2.0), json!(null)] {
        for on in [false, true] {
            let mut e = json!({"x_range": [-15.0, -5.0], "wrap_end_faces": on});
            if !y.is_null() {
                e["y_offset"] = y.clone();
            }
            let l = left_on_end_faces(&plan(e, &mesh), -8.0);
            eprintln!("offset {y}, on {on}: {l:?}");
            assert!(l.0 < 0.02 && l.1 == 0.0, "offset {y}, on {on}: {l:?}");
        }
    }
}

/// The tip stays in the X range (a range that ends before the ball is round the end face: the
/// levels that would leave it are left out) and over the part's own length: blades that run to
/// the part's end, the range going on past it, plan the moves they do with the wrap off.
#[test]
fn not_past_the_x_range_or_the_part() {
    let n = |extra: Value, mesh: &Mesh| {
        marcam::plan_with_mesh(&job(extra), Some(mesh)).unwrap()[0]
            .moves
            .len()
    };
    let mesh = blades_over(-18.0, -1.5);
    let cut = json!({"x_range": [-15.0, -1.0], "y_offset": 2.0, "wrap_end_faces": true});
    let tps = marcam::plan_with_mesh(&job(cut.clone()), Some(&mesh)).unwrap();
    for m in &tps[0].moves {
        if let Move::Pose { tip, .. } = m {
            assert!(tip[0] <= -1.0 + 1e-6 && tip[0] >= -15.0 - 1e-6, "{tip:?}");
        }
    }
    // (fewer levels than with the range to the part's end: those that would leave it are left out)
    let whole = json!({"x_range": [-15.0, 0.0], "y_offset": 2.0, "wrap_end_faces": true});
    assert!(n(cut, &mesh) < n(whole, &mesh));
    let mesh = blades_over(-18.0, 0.0);
    let on = json!({"x_range": [-15.0, 2.3], "wrap_end_faces": true});
    let mut none = on.clone();
    none["edge_wrap"] = json!(false);
    assert_eq!(n(on, &mesh), n(none, &mesh));
}

/// Unset it is off: the same moves as with it false, not written in the project; with the wrap
/// off, or over the axis, it changes nothing; the registry offers it, off.
#[test]
fn unset_it_is_off() {
    let mesh = blades_over(-18.0, -8.0);
    let moves = |extra: Value| {
        let mut e = json!({"x_range": [-15.0, -5.0]});
        e.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        marcam::plan_with_mesh(&job(e), Some(&mesh))
            .unwrap()
            .remove(0)
            .moves
    };
    assert!(moves(json!({})) == moves(json!({"wrap_end_faces": false})));
    assert!(
        moves(json!({"edge_wrap": false}))
            == moves(json!({"edge_wrap": false, "wrap_end_faces": true}))
    );
    assert!(
        moves(json!({"sides": "over_axis"}))
            == moves(json!({"sides": "over_axis", "wrap_end_faces": true}))
    );
    let t = serde_json::to_string(&job(json!({}))).unwrap();
    assert!(!t.contains("wrap_end_faces"), "{t}");
    let t = serde_json::to_string(&job(json!({"wrap_end_faces": true}))).unwrap();
    assert!(t.contains("\"wrap_end_faces\":true"), "{t}");
    let flow = serde_json::to_value(marcam::ops::find("rotary_flowline").unwrap()).unwrap();
    let field = flow["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "wrap_end_faces")
        .expect("in the registry");
    assert_eq!(field["default"], json!(false), "{field}");
    assert_eq!(
        field["label"],
        json!("Wrap the blades' end faces"),
        "{field}"
    );
}
