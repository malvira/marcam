//! Rotary flowline's `cut_direction` (review item C3). `zigzag` (the default, as before) cuts
//! each pass the other way from the one before it, so a blade side's wall is on the tool's right
//! on every other pass and on its left on the rest. `one_way` cuts every pass the same way, the
//! wall on the tool's right on every pass, the tool up to the safe radius and back over the next
//! pass's start between them.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

const HUB: usize = 120;
/// The safe radius: the stock's 11 and the clearance 3.
const SAFE: f64 = 14.0;

/// A hub (radius 4) with four blades from X -18 to -8 to radius 10, 1.2 mm thick, leaning 8
/// degrees over the channel on one side.
fn bladed() -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, HUB).triangles;
    let off = 10.0 * 8f64.to_radians().tan();
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        // (its root inside the hub)
        let ring = |x: f64| {
            [
                p(x, -0.6, 0.0),
                p(x, 0.6, 0.0),
                p(x, 0.6 + off, 10.0),
                p(x, -0.6 + off, 10.0),
            ]
        };
        let (a, b) = (ring(-18.0), ring(-8.0));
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
    job_of(vec![op_with(extra)])
}

/// The flowline (the 2 mm ball's) with `extra` said.
fn op_with(extra: Value) -> Value {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.4, "sample_mm": 0.25, "wall_height": 1.0, "span": "floor",
        "sides": "both", "y_offset": 2.0, "fillet_pencil": false, "edge_wrap": false,
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    op
}

/// One program of `ops` on the bar as it comes (radius 11: nothing roughed), a 2 mm ball and
/// a 1 mm one.
fn job_of(ops: Vec<Value>) -> Job {
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0},
                {"number": 2, "description": "1 mm", "kind": "ball", "diameter": 1.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": ops}]})
        .to_string(),
    )
    .unwrap()
}

/// The plan, checked as `marcam run` checks a program: its G-code verified for the Z1's 4th
/// axis, nothing cut into the part (the gouge check and the simulated stock), and no rapid
/// through the stock or grazing it.
fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    plan_job(&job(extra), mesh)
}

/// [`plan`] of a whole job.
fn plan_job(j: &Job, mesh: &Mesh) -> Vec<Toolpath> {
    let tps = marcam::plan_with_mesh(j, Some(mesh)).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{} issues", issues.len());
    }
    for r in &marcam::gouge_check(j, &tps, Some(mesh)).unwrap() {
        assert!(r.moves_checked > 20, "{r:?}");
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{r:?}");
    }
    let s = marcam::simulate_job(j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let (_, st, d) = &s.programs[0];
    assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{d:?}");
    assert!(
        st.rapid_hits.is_empty() && st.rapid_grazes.is_empty(),
        "rapids through the stock {:?}, grazing {:?}",
        st.rapid_hits,
        st.rapid_grazes
    );
    tps
}

/// [`plan`] round the blades' ends, where the gouge check and the simulated stock take the
/// blade's height beside an end's face for a graze (as `flowline_sides.rs`'s `plan_ends`): the
/// G-code verified, the ball's centre (every 0.02 mm along the feed moves) never nearer the part
/// than its radius, and no rapid through the stock or grazing it.
fn plan_ends(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra);
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = marcam::verify_gcode(
        &marcam::post(&tps[0], &profile.post),
        &marcam::limits_for(&tps[0], &profile.post),
    );
    assert!(issues.is_empty(), "{} issues", issues.len());
    let mut prev: Option<V> = None;
    let mut worst = 0.0f64;
    for m in &tps[0].moves {
        let Move::Pose {
            tip,
            axis,
            feed: Some(_),
        } = m
        else {
            prev = None;
            continue;
        };
        let p = [0, 1, 2].map(|i| tip[i] + axis[i]);
        let q = prev.replace(p).unwrap_or(p);
        let v = sub(p, q);
        let n = ((dot(v, v).sqrt() / 0.02).ceil().min(200.0) as usize).max(1);
        for k in 1..=n {
            let c = [0, 1, 2].map(|i| q[i] + v[i] * k as f64 / n as f64);
            for t in &mesh.triangles {
                let w = sub(nearest(c, t), c);
                worst = worst.max(1.0 - dot(w, w).sqrt());
            }
        }
    }
    assert!(worst < 0.01, "the ball {worst} mm into the part");
    let s = marcam::simulate_job(&j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let st = &s.programs[0].1;
    assert!(
        st.rapid_hits.is_empty() && st.rapid_grazes.is_empty(),
        "rapids through the stock {:?}, grazing {:?}",
        st.rapid_hits,
        st.rapid_grazes
    );
    tps
}

type V = [f64; 3];
fn sub(a: V, b: V) -> V {
    [0, 1, 2].map(|k| a[k] - b[k])
}
fn dot(a: V, b: V) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The point of triangle `t` nearest `p`.
fn nearest(p: V, t: &[V; 3]) -> V {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let along = |o: V, d: V, t: f64| [0, 1, 2].map(|k| o[k] + d[k] * t);
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return along(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let den = 1.0 / (va + vb + vc);
    let q = along(a, ab, vb * den);
    along(q, ac, vc * den)
}

/// One stretch of feed moves between two rapids (the tool down from the one to the other).
#[derive(Debug, Default)]
struct Stretch {
    /// How far it goes towards +X and towards -X (mm, the moves' own X).
    x: [f64; 2],
    /// The length cut with the ball on a blade's side (its centre within 1.05 mm of the part, the
    /// nearest point of it on a blade's side face, not at its ends or its top, and to one side of the way
    /// the tool goes, seen down the tool): the blade on the tool's right as it goes, and on
    /// its left.
    wall: [f64; 2],
    /// How far its way turns in all (radians; the ball's centre, seen down the tool with +X to
    /// the right: anticlockwise positive), and the way its last move went.
    turn: f64,
    went: Option<[f64; 2]>,
    /// The area its way and the line back to its start close (the ball's centre unrolled as for
    /// `turn`; mm2, anticlockwise positive), and where it has got to from its start.
    area: f64,
    pos: [f64; 2],
}

/// What a plan on blade sides (poses) shows: its stretches, how many of its rapids move along X
/// or Y or turn A, and the lowest of those (the ball's tip, its Z on the machine).
struct Seen {
    stretches: Vec<Stretch>,
    links: usize,
    lowest_link: f64,
}

fn seen(tps: &[Toolpath], mesh: &Mesh) -> Seen {
    // (a blade's 12 triangles: the 3rd, 4th, 7th and 8th its sides; below its top's edges, which
    // a pass over the top touches from either side, and within its ends)
    seen_by(tps, mesh, &|i, q| {
        i >= 2 * HUB
            && [2, 3, 6, 7].contains(&((i - 2 * HUB) % 12))
            && q[1].hypot(q[2]) < 9.9
            && (q[0] + 13.0).abs() < 4.9
    })
}

/// [`seen`], `wall(i, q)` saying whether `q`, the nearest point to the ball of the part's
/// triangle `i`, is on a blade's side.
fn seen_by(tps: &[Toolpath], mesh: &Mesh, wall_at: &dyn Fn(usize, V) -> bool) -> Seen {
    let mut out = Seen {
        stretches: Vec::new(),
        links: 0,
        lowest_link: f64::INFINITY,
    };
    let mut cur: Option<Stretch> = None;
    let mut prev: Option<(V, V)> = None;
    // (as the machine has it: X, Y, Z and A)
    let (mut at, mut a) = ([0.0; 3], 0.0);
    for m in &tps[0].moves {
        let Move::Pose { tip, axis, feed } = m else {
            continue;
        };
        let na = marcam::kinematics::solve_a(*axis, a).unwrap();
        let q = marcam::kinematics::to_machine(*tip, na);
        let was = std::mem::replace(&mut at, q);
        let turned = (na - std::mem::replace(&mut a, na)).abs();
        if let Some((p, _)) = prev {
            let v = sub(*tip, p);
            let len = dot(v, v).sqrt();
            match feed {
                None => {
                    out.stretches.extend(cur.take());
                    // (a rapid straight up or down keeps its X, its Y and A)
                    if (q[0] - was[0]).abs() > 1e-6 || (q[1] - was[1]).abs() > 1e-6 || turned > 1e-6
                    {
                        out.links += 1;
                        out.lowest_link = out.lowest_link.min(q[2]).min(was[2]);
                    }
                }
                Some(_) => {
                    let s = cur.get_or_insert_with(Stretch::default);
                    s.x[usize::from(v[0] < 0.0)] += v[0].abs();
                    if len > 1e-9 {
                        // (the ball's centre halfway along the move)
                        let c = [0, 1, 2].map(|k| p[k] + 0.5 * v[k] + axis[k]);
                        let (mut best, mut to, mut wall) = (f64::INFINITY, [0.0; 3], false);
                        for (i, t) in mesh.triangles.iter().enumerate() {
                            let w = sub(nearest(c, t), c);
                            let d = dot(w, w);
                            if d < best {
                                let q = [0, 1, 2].map(|k| c[k] + w[k]);
                                (best, to, wall) = (d, w, wall_at(i, q));
                            }
                        }
                        let d = best.sqrt();
                        // (seen down the tool, the right of the way it goes)
                        let right = cross(v, *axis);
                        let side = dot(right, to) / dot(right, right).sqrt().max(1e-12);
                        if wall && d < 1.05 && side.abs() > 0.2 * d {
                            s.wall[usize::from(side < 0.0)] += len;
                        }
                        // (the ball's centre unrolled: X, and round the axis, up towards +Y
                        // under the tool)
                        let ends = [p, *tip].map(|q| [0, 1, 2].map(|k| q[k] + axis[k]));
                        let [e0, e1] = ends;
                        let round = (e1[1] * e0[2] - e1[2] * e0[1])
                            .atan2(e1[1] * e0[1] + e1[2] * e0[2])
                            * e0[1].hypot(e0[2]);
                        let w = [e1[0] - e0[0], round];
                        let to = [s.pos[0] + w[0], s.pos[1] + w[1]];
                        s.area += 0.5 * (s.pos[0] * to[1] - to[0] * s.pos[1]);
                        s.pos = to;
                        if let Some(u) = s.went.replace(w) {
                            s.turn += (u[0] * w[1] - u[1] * w[0]).atan2(u[0] * w[0] + u[1] * w[1]);
                        }
                    }
                }
            }
        }
        prev = Some((*tip, *axis));
    }
    out.stretches.extend(cur);
    out
}

/// The share of the length cut beside a wall that has the wall on the tool's right.
fn on_right(s: &[Stretch]) -> f64 {
    let (c, v) = s
        .iter()
        .fold((0.0, 0.0), |(c, v), s| (c + s.wall[0], v + s.wall[1]));
    c / (c + v).max(1e-9)
}

/// The passes alone on both sides of every blade: zigzag has the wall on the tool's right for half of the walls' length and
/// stays down for a whole channel; one way every pass is its own stretch between two rapids at
/// the safe radius, each goes one way along X (the A+ side's towards -X, the A- side's towards
/// +X) with the wall on its right all along. Nothing is cut into the part and no rapid meets the stock.
#[test]
fn one_way_has_the_wall_on_the_right_and_links_at_the_safe_radius() {
    let mesh = bladed();
    let zig = seen(&plan(json!({}), &mesh), &mesh);
    let one = seen(&plan(json!({"cut_direction": "one_way"}), &mesh), &mesh);
    let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
    eprintln!(
        "zigzag: {} stretches, {} links, wall on the right {cz:.3}; one way: {} stretches, {} links (lowest {:.3}), wall on the right {co:.3}",
        zig.stretches.len(),
        zig.links,
        one.stretches.len(),
        one.links,
        one.lowest_link
    );
    // zigzag: one stretch a channel and side (4 channels, 2 sides), the wall on the right for about half of it
    assert_eq!(zig.stretches.len(), 8);
    assert!((0.4..0.6).contains(&cz), "{cz}");
    for s in &zig.stretches {
        assert!(s.x[0] > 50.0 && s.x[1] > 50.0, "{s:?}");
    }
    // one way: many stretches, each one pass
    assert!(one.stretches.len() > 10 * zig.stretches.len());
    assert!(co > 0.995, "{co}");
    let n = one.stretches.len() / 2;
    for (i, s) in one.stretches.iter().enumerate() {
        // (the A+ side's channels first: towards -X; then the A- side's: towards +X)
        let (with, against) = if i < n {
            (s.x[1], s.x[0])
        } else {
            (s.x[0], s.x[1])
        };
        // the whole X range, and nothing back (a turned pose's tip: a hair)
        assert!(with > 7.9 && with < 8.2 && against < 0.05, "{i}: {s:?}");
        assert!(s.wall[1] < 0.02 * (s.wall[0] + 0.5), "{i}: {s:?}");
    }
    // every rapid that goes anywhere is at the safe radius
    assert!(one.links >= one.stretches.len() - 1);
    assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
    assert!(zig.lowest_link > SAFE - 1e-6, "{}", zig.lowest_link);
}

/// With everything on (the walls faced, the fillet pencil pass, the passes round the blades'
/// ends), each side alone and both: one way the walls are still on the tool's right (the passes round
/// an end go clockwise round it seen down the tool, the blade on the right), with the checks
/// clean.
#[test]
fn one_way_with_everything_on() {
    let mesh = bladed();
    for (sides, find) in [
        ("plus", "foot"),
        ("minus", "rolling_ball"),
        ("both", "foot"),
    ] {
        let on = json!({"sides": sides, "fillet_pencil": true, "fillet_find": find,
            "edge_wrap": true, "follow_walls": true, "x_range": [-19.9, -6.1], "y_offset": 0.0});
        let with = |d: &str| {
            let mut v = on.clone();
            v["cut_direction"] = json!(d);
            seen(&plan_ends(v, &mesh), &mesh)
        };
        let (zig, one) = (with("zigzag"), with("one_way"));
        let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
        eprintln!(
            "{sides} {find}: zigzag {} stretches wall on the right {cz:.3}; one way {} stretches wall on the right {co:.3}",
            zig.stretches.len(),
            one.stretches.len()
        );
        assert!((0.3..0.7).contains(&cz), "{sides}: {cz}");
        assert!(co > 0.99, "{sides}: {co}");
        assert!(one.stretches.len() > 5 * zig.stretches.len());
        // the levels round a blade's end, one way each its own stretch (there and back along
        // X): every one clockwise seen down the tool, the blade on the right (a quarter turn
        // by the ball's centre unrolled; zigzag goes round each end in one stretch, every
        // other level anticlockwise)
        let ro: Vec<f64> = one
            .stretches
            .iter()
            .filter(|s| s.x[0] > 1.0 && s.x[1] > 1.0)
            .map(|s| s.turn)
            .collect();
        assert!(
            ro.len() > 20 && ro.iter().all(|t| (-2.0..-1.2).contains(t)),
            "{sides}: {ro:?}"
        );
        assert!(zig.stretches.iter().any(|s| s.turn > 1.2), "{sides}");
        assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
    }
}

/// One blade's two sides picked: one way the passes on them have the wall on the right too, each come onto from the
/// safe radius.
#[test]
fn one_way_on_picked_faces() {
    let mesh = bladed();
    // (the first blade's sides: the quads from its Y -0.6 and Y +0.6 edges up)
    let n = mesh.triangles.len() - 4 * 12;
    let on: Vec<bool> = (0..mesh.triangles.len())
        .map(|i| [n + 2, n + 3, n + 6, n + 7].contains(&i))
        .collect();
    let picks = json!([marcam::surface::painted_id(&on)]);
    let with = |d: &str| {
        seen(
            &plan(json!({"faces": picks, "cut_direction": d}), &mesh),
            &mesh,
        )
    };
    let (zig, one) = (with("zigzag"), with("one_way"));
    let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
    eprintln!(
        "picked: zigzag {} stretches wall on the right {cz:.3}; one way {} stretches wall on the right {co:.3}",
        zig.stretches.len(),
        one.stretches.len()
    );
    assert!((0.3..0.7).contains(&cz), "{cz}");
    assert!(co > 0.99, "{co}");
    assert!(one.stretches.len() > 5 * zig.stretches.len());
    for s in &one.stretches {
        assert!(s.x[0].min(s.x[1]) < 0.05, "{s:?}");
    }
    assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
}

/// Twisted blades, lower at one end (as `flowline_pass_spacing.rs`'s `tapered`): a hub (radius 4)
/// with four blades from X -18 to -8, 1.2 mm thick, their tops at radius 10 at the one end and
/// 6.5 at the other, that end turned 30 degrees round the axis, in 20 short stretches; with
/// `pass_spacing: on_surface` the passes that do not fit where the channel narrows stop there,
/// so a pass is cut in stretches.
fn twisted() -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, HUB).triangles;
    for k in 0..4 {
        let ring = |x: f64, top: f64, turn: f64| {
            let (s, c) = (k as f64 * 90.0 + turn).to_radians().sin_cos();
            let p = |y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
            [p(-0.6, 0.0), p(0.6, 0.0), p(0.6, top), p(-0.6, top)]
        };
        let at = |i: usize| {
            let u = i as f64 / TWIST_N as f64;
            ring(-18.0 + 10.0 * u, twisted_top(-18.0 + 10.0 * u), 30.0 * u)
        };
        for i in 0..TWIST_N {
            let (a, b) = (at(i), at(i + 1));
            for i in 0..4 {
                let j = (i + 1) % 4;
                t.push([a[i], a[j], b[j]]);
                t.push([a[i], b[j], b[i]]);
            }
        }
        let (a, b) = (at(0), at(TWIST_N));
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

/// [`twisted`]'s stretches along each blade.
const TWIST_N: usize = 20;

/// [`twisted`]'s blades' top (radius) at `x`.
fn twisted_top(x: f64) -> f64 {
    10.0 - 3.5 * (x + 18.0) / 10.0
}

/// [`seen`] on [`twisted`]: a blade's sides are the 3rd, 4th, 7th and 8th of each stretch's 8
/// triangles (then its two ends' 4).
fn seen_twisted(tps: &[Toolpath], mesh: &Mesh) -> Seen {
    seen_by(tps, mesh, &|i, q| {
        let j = (i >= 2 * HUB).then(|| (i - 2 * HUB) % (8 * TWIST_N + 4));
        j.is_some_and(|j| j < 8 * TWIST_N && [2, 3, 6, 7].contains(&(j % 8)))
            && q[1].hypot(q[2]) < twisted_top(q[0]) - 0.1
            && (q[0] + 13.0).abs() < 4.9
    })
}

/// One way with `pass_spacing: on_surface` (review item C2) on twisted blades, where the passes
/// stop where the channel narrows and a pass is cut in stretches: each stretch goes the pass's
/// way (the A+ side's towards -X, the A- side's towards +X), the wall on the tool's right; a
/// pass's first stretch is come into from the safe radius, the ones after it gone on to along the
/// surface where they start within four stepovers along X (ahead, the pass's way), else from the
/// safe radius again. The same passes as zigzag's on the surface, where the blades are high and
/// where they are low. Each side alone and both (the second side's passes up to the
/// first side's last); plans clean ([`plan`]).
#[test]
fn one_way_even_on_the_surface() {
    let mesh = twisted();
    for sides in ["plus", "minus", "both"] {
        let with = |d: &str| {
            let tps = plan(
                json!({"sides": sides, "pass_spacing": "on_surface", "cut_direction": d}),
                &mesh,
            );
            let at = [-16.5, -9.5].map(|x| pass_points(&tps, x));
            (seen_twisted(&tps, &mesh), at)
        };
        let ((zig, zat), (one, oat)) = (with("zigzag"), with("one_way"));
        let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
        let short = one
            .stretches
            .iter()
            .filter(|s| s.x[0].max(s.x[1]) < 6.0)
            .count();
        eprintln!(
            "{sides}: zigzag {} stretches, wall on the right {cz:.3}, passes at X -16.5 and -9.5 {:?}; one way {} stretches ({short} shorter than 6 mm), wall on the right {co:.3}, passes {:?}, lowest link {:.3}",
            zig.stretches.len(),
            zat.each_ref().map(|p| p.len()),
            one.stretches.len(),
            oat.each_ref().map(|p| p.len()),
            one.lowest_link
        );
        assert!((0.3..0.7).contains(&cz), "{sides}: {cz}");
        assert!(co > 0.99, "{sides}: {co}");
        assert!(one.stretches.len() > 5 * zig.stretches.len(), "{sides}");
        // (passes that stop where the channel narrows: stretches short of the whole X range)
        assert!(short > 0, "{sides}");
        for (i, s) in one.stretches.iter().enumerate() {
            assert!(s.x[0].min(s.x[1]) < 0.05, "{sides} {i}: {s:?}");
            match sides {
                "plus" => assert!(s.x[0] < 0.05, "{sides} {i}: {s:?}"),
                "minus" => assert!(s.x[1] < 0.05, "{sides} {i}: {s:?}"),
                _ => {}
            }
        }
        assert!(zat[0].len() > 10 && zat[1].len() > 5, "{sides}");
        // (every pass is at X -16.5, where the blades are high: one point of each there) one
        // stretch for each pass, its stretches joined along the surface: here a few passes are
        // cut in two stretches near the low end, within four stepovers of each other (lifted
        // between them, 4 more for each side)
        assert_eq!(
            one.stretches.len(),
            oat[0].len(),
            "{sides}: one stretch a pass"
        );
        // (the same passes: every point one way cuts there zigzag cuts too; zigzag's links along
        // the surface from one stretch to the next, which one way goes up for where they go
        // back along X, cross there now and then too: one point a channel at the most)
        for k in 0..2 {
            assert!(oat[k].is_subset(&zat[k]), "{sides}: {k}");
            assert!(zat[k].len() - oat[k].len() <= 4, "{sides}: {k}");
        }
        assert!(
            one.lowest_link > SAFE - 1e-6,
            "{sides}: {}",
            one.lowest_link
        );
    }
}

/// The points the feed moves end at with the ball's centre at `x` (a sample of the passes along
/// X, away from the channel's ends: the passes there), to a micron.
fn pass_points(tps: &[Toolpath], x: f64) -> std::collections::BTreeSet<[i64; 3]> {
    tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => {
                let c = [0, 1, 2].map(|i| tip[i] + axis[i]);
                ((c[0] - x).abs() < 1e-6).then(|| c.map(|v| (v * 1000.0).round() as i64))
            }
            _ => None,
        })
        .collect()
}

/// One way on the surface with one twisted blade's two sides picked: each stretch on the picks
/// the pass's way, the wall on the tool's right, come onto from the safe radius.
#[test]
fn one_way_even_on_the_surface_on_picked_faces() {
    let mesh = twisted();
    // (the first blade's side faces: of each of its stretches' 8 triangles the 3rd, 4th, 7th
    // and 8th)
    let n = mesh.triangles.len();
    let first = n - 4 * (8 * TWIST_N + 4);
    let on: Vec<bool> = (0..n)
        .map(|k| k >= first && k < first + 8 * TWIST_N && [1, 3].contains(&((k - first) % 8 / 2)))
        .collect();
    let picks = json!([marcam::surface::painted_id(&on)]);
    let with = |d: &str| {
        seen_twisted(
            &plan(
                json!({"faces": picks, "pass_spacing": "on_surface", "cut_direction": d}),
                &mesh,
            ),
            &mesh,
        )
    };
    let (zig, one) = (with("zigzag"), with("one_way"));
    let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
    eprintln!(
        "on the surface, picked: zigzag {} stretches wall on the right {cz:.3}; one way {} stretches wall on the right {co:.3}",
        zig.stretches.len(),
        one.stretches.len()
    );
    assert!(co > 0.99, "{co}");
    assert!(one.stretches.len() > 2 * zig.stretches.len());
    for s in &one.stretches {
        assert!(s.x[0].min(s.x[1]) < 0.05, "{s:?}");
    }
    assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
}

/// One way on the surface with everything on (the walls faced, the pencil pass, the passes round
/// the blades' ends with a typed Y offset): the walls on the tool's right, each level round an
/// end clockwise seen down the tool, the ball's centre never in the part, no rapid into the
/// stock ([`plan_ends`]).
#[test]
fn one_way_even_on_the_surface_with_everything_on() {
    let mesh = twisted();
    let on = json!({"sides": "both", "fillet_pencil": true, "edge_wrap": true,
        "follow_walls": true, "x_range": [-19.9, -6.1], "pass_spacing": "on_surface"});
    let with = |d: &str| {
        let mut v = on.clone();
        v["cut_direction"] = json!(d);
        seen_twisted(&plan_ends(v, &mesh), &mesh)
    };
    let (zig, one) = (with("zigzag"), with("one_way"));
    let (cz, co) = (on_right(&zig.stretches), on_right(&one.stretches));
    let ro: Vec<f64> = one
        .stretches
        .iter()
        .filter(|s| s.x[0] > 1.0 && s.x[1] > 1.0)
        .map(|s| s.area)
        .collect();
    eprintln!(
        "on the surface, everything on: zigzag {} stretches wall on the right {cz:.3}; one way {} stretches wall on the right {co:.3}, levels round the ends {}",
        zig.stretches.len(),
        one.stretches.len(),
        ro.len()
    );
    // (with the walls faced on twisted blades the tool leans, and where the ball is near the
    // floor's middle or the wall's foot the nearest blade side is now and then on the other hand
    // of the way it goes as the tool sees it: about 1%; by fraction 0.6%, without the walls
    // faced none)
    assert!(co > 0.98, "{co}");
    assert!(one.stretches.len() > 5 * zig.stretches.len());
    assert!(ro.len() > 10 && ro.iter().all(|&a| a < 0.0), "{ro:?}");
    assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
}

/// The passes round the blades' ends with a typed Y offset (the wrap looks for the blade where
/// the side's ball had its centre): one way every level clockwise round the end seen down the
/// tool, each its own stretch from the safe radius, as many levels as zigzag cuts.
#[test]
fn one_way_wraps_the_ends_with_a_typed_y_offset() {
    let mesh = bladed();
    let with = |d: &str| {
        seen(
            &plan_ends(
                json!({"sides": "both", "edge_wrap": true, "y_offset": 2.0,
                    "x_range": [-15.0, -5.0], "cut_direction": d}),
                &mesh,
            ),
            &mesh,
        )
    };
    let (zig, one) = (with("zigzag"), with("one_way"));
    let levels = |s: &Seen| -> Vec<f64> {
        s.stretches
            .iter()
            .filter(|s| s.x[0] > 1.0 && s.x[1] > 1.0)
            .map(|s| s.area)
            .collect()
    };
    let (rz, ro) = (levels(&zig), levels(&one));
    eprintln!(
        "typed Y offset: zigzag {} stretches, {} round the ends; one way {} stretches, {} levels round the ends, wall on the right {:.3}",
        zig.stretches.len(),
        rz.len(),
        one.stretches.len(),
        ro.len(),
        on_right(&one.stretches)
    );
    assert!(!rz.is_empty(), "zigzag wraps the ends");
    // (clockwise: the area the level's way and the line back to its start close, unrolled, is
    // negative; the ball turning to face the end, A and Y together, goes back and forth round
    // the axis on the spot, which a sum of turns takes for whole turns)
    assert!(ro.len() > 10 && ro.iter().all(|&a| a < -0.1), "{ro:?}");
    assert!(on_right(&one.stretches) > 0.99);
    assert!(one.lowest_link > SAFE - 1e-6, "{}", one.lowest_link);
}

/// What a plan over the axis (the rotary axes' own moves) shows.
#[derive(Debug, Default)]
struct OverAxis {
    /// How far the cuts go towards +X and towards -X (mm).
    along: [f64; 2],
    /// The rapids that go along X or round A below the safe radius.
    low_links: usize,
    /// The ways in (plunges), the highest radius one starts from, and how far they are fed in
    /// all (mm).
    plunges: usize,
    highest_plunge: f64,
    plunged: f64,
    /// How far the rapids go down in all (mm).
    rapid_down: f64,
    /// From one way in to the next within 10 degrees of A (the next pass of a channel): how
    /// often it is up in A and how often down.
    steps: [usize; 2],
}

fn over_axis(tps: &[Toolpath]) -> OverAxis {
    let mut o = OverAxis::default();
    let (mut x, mut r, mut a) = (None::<f64>, SAFE, 0.0);
    let mut last_in: Option<f64> = None;
    for m in &tps[0].moves {
        match *m {
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                let moved = nx.is_some_and(|v| x.is_some_and(|x| (v - x).abs() > 1e-9))
                    || na.is_some_and(|v| (v - a).abs() > 1e-9);
                // (below the safe radius at either end of a rapid that goes somewhere)
                if moved && r.min(nr.unwrap_or(r)) < SAFE - 1e-6 {
                    o.low_links += 1;
                }
                if let Some(nr) = nr {
                    o.rapid_down += (r - nr).max(0.0);
                    r = nr;
                }
                x = nx.or(x);
                a = na.unwrap_or(a);
            }
            Move::Plunge { r: nr, .. } => {
                if let Some(p) = last_in.replace(a) {
                    if (a - p).abs() > 1e-9 && (a - p).abs() < 10.0 {
                        o.steps[usize::from(a < p)] += 1;
                    }
                }
                o.plunges += 1;
                o.highest_plunge = o.highest_plunge.max(r);
                o.plunged += (r - nr).max(0.0);
                r = nr;
            }
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                ..
            } => {
                if let Some(x) = x {
                    o.along[usize::from(nx < x)] += (nx - x).abs();
                }
                (x, r, a) = (Some(nx), nr, na);
            }
            _ => {}
        }
    }
    o
}

/// Over the axis (no blade sides), on the bar as it comes (nothing roughed), between the walls
/// and from wall top to wall top, with and without the hub picked: one way every pass goes
/// towards -X, the side the passes step to (up in A) on the tool's right; between two passes the
/// tool is at the safe radius; and a way in is by rapid down to the lead-in over the stock, not
/// fed from the safe radius (zigzag's few ways in are, as before). No rapid goes into the stock
/// ([`plan`]'s simulation).
#[test]
fn one_way_over_the_axis() {
    let mesh = bladed();
    for (span, faces) in [("floor", false), ("floor", true), ("sector", false)] {
        // (the hub picked: every pass comes off it at the blades' feet)
        let extra = |d: &str| {
            let mut v =
                json!({"sides": "over_axis", "y_offset": 0.0, "span": span, "cut_direction": d});
            if faces {
                let on: Vec<bool> = (0..mesh.triangles.len()).map(|i| i < 2 * HUB).collect();
                v["faces"] = json!([marcam::surface::painted_id(&on)]);
            }
            v
        };
        let zig = over_axis(&plan(extra("zigzag"), &mesh));
        let one = over_axis(&plan(extra("one_way"), &mesh));
        eprintln!("over the axis, {span}, faces {faces}:\n  zigzag {zig:?}\n  one way {one:?}");
        // zigzag: as far the one way as the other; one way: all of it towards -X
        assert!(
            (zig.along[0] - zig.along[1]).abs() < 0.1 * zig.along[0],
            "{zig:?}"
        );
        assert!(
            one.along[0] < 1e-6 && one.along[1] > 0.9 * (zig.along[0] + zig.along[1]),
            "{one:?}"
        );
        assert_eq!((zig.low_links, one.low_links), (0, 0));
        // a way in for every pass, the next pass up in A from the one before (the side the
        // passes step to, on the tool's right as it goes towards -X)
        assert!(one.plunges > 5 * zig.plunges.max(1), "{zig:?} {one:?}");
        assert!(
            one.steps[0] > one.plunges / 2 && one.steps[1] == 0,
            "{one:?}"
        );
        // none of them fed from the safe radius: by rapid down to just over the bar's own
        // surface (radius 11) at the highest, lower where the passes before have cut
        assert!(one.highest_plunge < 11.0 + 1.5, "{one:?}");
        assert!(one.rapid_down > 2.0 * one.plunges as f64, "{one:?}");
        assert!((zig.highest_plunge - SAFE).abs() < 1e-6, "{zig:?}");
    }
}

/// A rest finish over the axis, one way, after a one-way flowline with the bigger ball, on the
/// bar as it comes: the 1 mm ball's passes only where it reaches deeper than the 2 mm one, every
/// one towards -X, its ways in by rapid down to the lead-in, no rapid into the stock.
#[test]
fn one_way_rest_finish_over_the_axis() {
    let mesh = bladed();
    let ops = |d: &str| {
        let first = op_with(json!({"sides": "over_axis", "y_offset": 0.0, "cut_direction": d}));
        let rest = op_with(
            json!({"sides": "over_axis", "y_offset": 0.0, "cut_direction": d,
            "tool": 2, "rest_tool": 1, "stepover_mm": 0.2}),
        );
        vec![first, rest]
    };
    let both = |d: &str| over_axis(&plan_job(&job_of(ops(d)), &mesh));
    let alone = |d: &str| over_axis(&plan_job(&job_of(vec![ops(d).remove(0)]), &mesh));
    let (zig, one, first) = (both("zigzag"), both("one_way"), alone("one_way"));
    eprintln!("rest finish:\n  zigzag {zig:?}\n  one way {one:?}\n  the first alone {first:?}");
    // the rest finish cuts something of its own, all of it towards -X
    assert!(one.along[1] > first.along[1] + 1.0, "{one:?} {first:?}");
    assert!(one.plunges > first.plunges, "{one:?} {first:?}");
    assert!(one.along[0] < 1e-6, "{one:?}");
    assert!(zig.along[0] > 1.0, "{zig:?}");
    assert_eq!((zig.low_links, one.low_links), (0, 0));
    assert!(one.highest_plunge < 11.0 + 1.5, "{one:?}");
    assert!(one.rapid_down > 2.0 * one.plunges as f64, "{one:?}");
}

/// A bar too long for the clearing's grid (70 m: more than 40 million cells of 0.3 mm by 2
/// degrees), where nothing keeps a rapid out of the stock: one way's ways in, over the axis and on
/// blade sides, stop the lead-in over the bar as it came (radius 11) and feed in from there.
/// Before, each rapid went down to the lead-in over the finished surface, into the bar.
#[test]
fn one_way_without_the_clearing_keeps_its_rapids_over_the_bar() {
    let mesh = bladed();
    for sides in ["over_axis", "plus"] {
        let y = if sides == "plus" { 2.0 } else { 0.0 };
        let op = op_with(
            json!({"sides": sides, "y_offset": y, "cut_direction": "one_way",
            "x_range": [-15.0, -11.0]}),
        );
        let mut j = job_of(vec![op]);
        j.stock.length = 70_000.0;
        let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        // (the lowest any rapid takes the ball, off the axis; and how many ways in there are)
        let (mut lowest, mut ways_in) = (f64::INFINITY, 0);
        let mut was_rapid = false;
        for m in &tps[0].moves {
            match *m {
                Move::Rapid { r: Some(nr), .. } => {
                    lowest = lowest.min(nr);
                    was_rapid = true;
                }
                Move::Pose {
                    tip, axis, feed, ..
                } => {
                    let c = [0, 1, 2].map(|k| tip[k] + axis[k]);
                    if feed.is_none() {
                        lowest = lowest.min(c[1].hypot(c[2]) - 1.0);
                    } else if was_rapid {
                        ways_in += 1;
                    }
                    was_rapid = feed.is_none();
                }
                Move::Plunge { .. } => {
                    ways_in += usize::from(was_rapid);
                    was_rapid = false;
                }
                Move::Cut { .. } => was_rapid = false,
                _ => {}
            }
        }
        eprintln!("{sides}: {ways_in} ways in, the lowest rapid {lowest:.3}");
        assert!(ways_in > 5, "{sides}: {ways_in}");
        assert!(
            lowest > 11.0 - 1e-6,
            "{sides}: a rapid {lowest} off the axis, in the bar"
        );
    }
}

/// Unset it is zigzag: the same moves as with it said, the same as before the field was there
/// (the first pass towards +X, the next towards -X, the tool down between them), not written in
/// the project; the registry offers both, zigzag the default.
#[test]
fn unset_it_is_zigzag() {
    let mesh = bladed();
    for sides in ["over_axis", "both"] {
        let y = if sides == "both" { 2.0 } else { 0.0 };
        let run = |extra: Value| {
            let mut v =
                json!({"sides": sides, "y_offset": y, "fillet_pencil": true, "edge_wrap": true});
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::to_string(&marcam::plan_with_mesh(&job(v), Some(&mesh)).unwrap()[0].moves)
                .unwrap()
        };
        let unset = run(json!({}));
        assert_eq!(unset, run(json!({"cut_direction": "zigzag"})), "{sides}");
        assert_ne!(unset, run(json!({"cut_direction": "one_way"})), "{sides}");
    }
    let t = serde_json::to_string(&job(json!({"cut_direction": "zigzag"}))).unwrap();
    assert!(!t.contains("cut_direction"), "{t}");
    let t = serde_json::to_string(&job(json!({"cut_direction": "one_way"}))).unwrap();
    assert!(t.contains(r#""cut_direction":"one_way""#), "{t}");
    assert!(Job::from_json(&t.replace("one_way", "sideways")).is_err());
    let flow = serde_json::to_value(marcam::ops::find("rotary_flowline").unwrap()).unwrap();
    let p = flow["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "cut_direction")
        .unwrap();
    assert_eq!(p["choices"], json!(["zigzag", "one_way"]), "{p}");
    assert_eq!(p["default"], json!("zigzag"), "{p}");
    assert_eq!(p["label"], json!("Cut direction"), "{p}");
}
