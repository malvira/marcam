//! Rotary flowline's wrap round the blades' ends (`edge_wrap`, on by default) with a typed Y
//! offset: the levels are cut with the tool over the axis but were looked for at the channel's
//! edge as the side's tool, off the axis, saw it, beside the blade with an offset of a ball's
//! diameter or so, and no level was cut. The blade is now looked for where that side's ball had
//! its centre round the axis, under the wrap's own tool, and the levels start from the blade's
//! own top round there (with 4 mm and more the turned edge was still 10 degrees off the blade's
//! middle, and the levels started 2 mm under its tip).

use marcam::det::Det;
use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4, X -26 to 0) with four upright blades 1.2 mm thick to 10 mm off the axis,
/// from `x0` to `x1`, their ends square across the axis.
fn blades_over(x0: f64, x1: f64) -> Mesh {
    let four: Vec<(f64, f64, f64)> = (0..4).map(|k| (k as f64 * 90.0, x0, x1)).collect();
    blades_at(&four)
}

/// The same hub with a blade like [`blades_over`]'s at each (A in degrees, from X, to X).
fn blades_at(blades: &[(f64, f64, f64)]) -> Mesh {
    blades_thick(blades, 0.6)
}

/// As [`blades_at`], the blades `half` either side of their middle plane.
fn blades_thick(blades: &[(f64, f64, f64)], half: f64) -> Mesh {
    blades_off(blades, half, 0.0)
}

/// As [`blades_thick`], each blade's middle plane `e` off the axis (round it, the way A goes).
fn blades_off(blades: &[(f64, f64, f64)], half: f64, e: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for &(deg, x0, x1) in blades {
        let (s, c) = deg.to_radians().dsin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: f64| {
            [
                p(x, e - half, 0.0),
                p(x, e + half, 0.0),
                p(x, e + half, 10.0),
                p(x, e - half, 10.0),
            ]
        };
        let (a, b) = (ring(x0), ring(x1));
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
/// `flowline_sides.rs`'s `plan_ends`), and no rapid through the stock in the simulation.
fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let (tps, worst) = plan_gouge(extra, mesh);
    assert!(worst.0 < 0.01, "{worst:?}");
    tps
}

/// As [`plan`], with how much nearer the part than its radius the ball's centre came, and where.
fn plan_gouge(extra: Value, mesh: &Mesh) -> (Vec<Toolpath>, (f64, [f64; 3])) {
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
    (tps, worst)
}

/// What the ball leaves on the blades' end faces at `x`, looking along X the way `dir` says: the
/// most, and the share with more than 0.02 mm, over points 0.2 mm apart across each face and 0.25
/// mm up it, from a ball's radius over the hub to half a millimetre under the tip.
fn left_on_end_faces(tps: &[Toolpath], x: f64, dir: f64) -> (f64, f64) {
    left_on_ends_at(tps, x, dir, &[0.0, 90.0, 180.0, 270.0], 5.25)
}

/// As [`left_on_end_faces`], on the end faces of the blades at `angles` (degrees).
fn left_on_ends_at(tps: &[Toolpath], x: f64, dir: f64, angles: &[f64], from: f64) -> (f64, f64) {
    left_on_ends_off(tps, x, dir, angles, from, 0.0)
}

/// As [`left_on_ends_at`], the blades' middle planes `e` off the axis ([`blades_off`]).
fn left_on_ends_off(
    tps: &[Toolpath],
    x: f64,
    dir: f64,
    angles: &[f64],
    from: f64,
    e: f64,
) -> (f64, f64) {
    let cs: Vec<[f64; 3]> = swept_centres(tps)
        .into_iter()
        .filter(|c| (c[0] - x).abs() < 1.5)
        .collect();
    let (mut worst, mut over, mut all) = (0.0f64, 0usize, 0usize);
    for &deg in angles {
        let (s, c) = deg.to_radians().dsin_cos();
        for iz in 0..=((9.5 - from) / 0.25).round() as usize {
            for iy in 0..5 {
                let (y, z) = (e - 0.4 + 0.2 * iy as f64, from + 0.25 * iz as f64);
                let q = [x, y * c - z * s, y * s + z * c];
                let out = cs
                    .iter()
                    .filter_map(|p| {
                        let d = [0, 1, 2].map(|i| p[i] - q[i]);
                        let along = dir * d[0];
                        let off2 = d[1] * d[1] + d[2] * d[2];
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

/// Blades that end well inside the part (8 mm before it does, in the X range), a typed Y offset
/// of 2 and 3 mm: the ends are wrapped, their end faces finished (the most left, and the share
/// with more than 0.02 mm), no gouge, the G-code verified. Before: no wrap level at all, 1 mm left
/// on 91% of the end faces (offset 2).
#[test]
fn a_typed_y_offset_wraps_the_blade_ends() {
    let mesh = blades_over(-18.0, -8.0);
    for y in [2.0, 3.0] {
        let tps = plan(json!({"y_offset": y, "x_range": [-15.0, -5.0]}), &mesh);
        let left = left_on_end_faces(&tps, -8.0, 1.0);
        eprintln!("offset {y}: left on the end faces {left:?}");
        assert!(left.0 < 0.02 && left.1 == 0.0, "offset {y}: {left:?}");
    }
}

/// With the offset worked out (`y_offset` not set) the ends were wrapped already, and still are.
#[test]
fn the_offset_worked_out_as_before() {
    let mesh = blades_over(-18.0, -8.0);
    let tps = plan(json!({"x_range": [-15.0, -5.0]}), &mesh);
    let left = left_on_end_faces(&tps, -8.0, 1.0);
    assert!(left.0 < 0.02 && left.1 == 0.0, "{left:?}");
}

/// The posted G-code's FNV-1a hash (64 bits) and its line count.
fn gcode_hash(tps: &[Toolpath]) -> (u64, usize) {
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut lines = 0;
    for tp in tps {
        let g = marcam::post(tp, &profile.post);
        lines += g.lines().count();
        for b in g.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    (h, lines)
}

/// Offsets of 4 and 6 mm, each side (Y + and -), round the ends of the blades that look along +X
/// (and along -X at 4 mm): the levels from the blades' own tops, their end faces finished (the
/// most left under 0.02 mm, none of it over), no gouge, the G-code verified. Before (v13.2.1) the
/// turned edge was 10 degrees off the blade's middle and the levels started at a radius of 7.8
/// (offset 4) or 7.4 (offset 6) under a tip at 10: up to 0.085 and 0.092 mm left, on 7 to 13% of
/// the faces.
#[test]
fn large_offsets_wrap_from_the_blade_tops() {
    // (the ends that look along -X at 4 mm only: at 6 mm the minus side's own passes over the
    // bare hub in front of them come down faster than the plunge feed, and the G-code check
    // refuses them. Not the wrap: 8c3821c6, before this fix, writes the same two moves, `G1
    // X-13.000 Y-6.000 Z0.011 A356.093 F62` and `... Z0.008 A356.119 F84`, at Y -6, where the
    // wrap's tool stands over the axis at Y 0)
    for (x0, x1, x, dir, ys) in [
        (-18.0, -8.0, -8.0, 1.0, &[4.0, 6.0][..]),
        (-12.0, -2.0, -12.0, -1.0, &[4.0][..]),
    ] {
        let mesh = blades_over(x0, x1);
        for sides in ["plus", "minus"] {
            for &y in ys {
                let tps = plan(
                    json!({"y_offset": y, "sides": sides, "x_range": [-15.0, -5.0]}),
                    &mesh,
                );
                let left = left_on_end_faces(&tps, x, dir);
                eprintln!("end {dir:+}, {sides}, offset {y}: left on the end faces {left:?}");
                assert!(
                    left.0 < 0.02 && left.1 == 0.0,
                    "end {dir:+}, {sides}, offset {y}: {left:?}"
                );
            }
        }
    }
}

/// Over the axis (the offset worked out, 0 on these upright blades) the wrap is as it was: the
/// G-code to the byte as 8c3821c6's (v14.1.0's) `rotary_flowline.rs` writes it (its plain maths made
/// `det.rs`'s, all else as now: run so for these hashes), each side, with Wrap the blades' end faces
/// off and on (on: the blade's top within `WRAP_PEAK_STEPS` either way, as it was).
#[test]
fn over_the_axis_as_before() {
    let mesh = blades_over(-18.0, -8.0);
    let mut got = Vec::new();
    for ends in [false, true] {
        for sides in ["plus", "minus"] {
            let tps = plan(
                json!({"sides": sides, "wrap_end_faces": ends, "x_range": [-15.0, -5.0]}),
                &mesh,
            );
            got.push(gcode_hash(&tps));
        }
    }
    eprintln!(
        "over the axis: {:?}",
        got.iter()
            .map(|(h, n)| format!("{h:#x}, {n} lines"))
            .collect::<Vec<_>>()
    );
    assert_eq!(got, OVER_THE_AXIS);
}

/// [`over_the_axis_as_before`]'s G-code (sides plus, minus; then the same with Wrap the blades'
/// end faces): its hash and line count, as 8c3821c6's flowline writes it with the engine's own
/// maths (`det.rs`): the same on every platform.
const OVER_THE_AXIS: [(u64, usize); 4] = [
    (0xafcc_0099_2c45_b1ce, 61_175),
    (0xd561_1166_b7ae_59cd, 80_788),
    (0x72c6_90e0_b475_6beb, 42_034),
    (0xe27e_90f3_2b5a_007a, 61_483),
];

/// Eight blades with eight shorter ones between them (22.5 degrees apart, 1.2 mm thick, a 2 mm
/// ball): the short ones end at X -8, in the X range, and the long ones run on past it. The ball
/// fits between them only from about 8.5 mm off the axis up, over the axis too (under that it
/// leaves up to 0.8 mm on the short ends there), so the short ends are measured from 8.5 mm up.
/// Offsets of 4 and 6 mm, each side: the short ends are wrapped, all eight alike, each within
/// 0.02 mm (0.011 measured; over the axis the worse side leaves 0.065 mm, 16% over 0.02). On
/// 9677b0ed the plus side left one short end 0.069 mm at an offset of 4 mm and another 0.059 at
/// 6, the others 0.011: those blades' channels were joined to the one past the short ends and no
/// wrap was asked there ([`uneven_channels_wrap_within_their_own`]). Before (this fix's first
/// version, c0233577): up to 1.0 mm left on 78% of that band (offset 4, the plus side): the
/// channel's middle, turned as the edge is, stands on a blade's side between such blades, and the
/// levels stopped there, 1 mm over where the ball goes round the end; the levels now go down to
/// the lowest over the channel's own span.
#[test]
fn close_pitched_blades_wrap_their_own_ends() {
    let mut bl = Vec::new();
    for k in 0..8 {
        let a = k as f64 * 45.0;
        bl.push((a, -18.0, -2.0));
        bl.push((a + 22.5, -18.0, -8.0));
    }
    let mesh = blades_at(&bl);
    let short: Vec<f64> = (0..8).map(|k| k as f64 * 45.0 + 22.5).collect();
    for y in [0.0, 4.0, 6.0] {
        for sides in ["plus", "minus"] {
            let tps = plan(
                json!({"y_offset": y, "sides": sides, "x_range": [-15.0, -5.0]}),
                &mesh,
            );
            let left = left_on_ends_at(&tps, -8.0, 1.0, &short, 8.5);
            let each = left_on_each(&tps, &short, 8.5);
            eprintln!("close pitch, {sides}, offset {y}: left {left:?}, each {each:?}");
            // (over the axis: planned, no gouge, the G-code verified; what it leaves is told)
            if y == 0.0 {
                continue;
            }
            assert!(
                left.0 < 0.02 && left.1 == 0.0,
                "close pitch, {sides}, offset {y}: {left:?}"
            );
            assert_alike(&each, &format!("close pitch, {sides}, offset {y}"));
            let wraps = wraps_per_end(&tps, &short);
            eprintln!("wraps per short end, offset {y}: {wraps:?}");
            assert!(
                wraps.iter().all(|&w| w == 1),
                "close pitch, {sides}, offset {y}: each short end wrapped once, {wraps:?}"
            );
        }
    }
}

/// The most left on each of the short ends at X -8 at `angles` ([`left_on_ends_at`], each blade
/// on its own).
fn left_on_each(tps: &[Toolpath], angles: &[f64], from: f64) -> Vec<f64> {
    angles
        .iter()
        .map(|&a| left_on_ends_at(tps, -8.0, 1.0, &[a], from).0)
        .collect()
}

/// Like blades wrapped alike: the most left on the worst within 0.01 mm of the best's.
fn assert_alike(each: &[f64], what: &str) {
    let worst = each.iter().copied().fold(0.0f64, f64::max);
    let best = each.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(worst - best < 0.01, "{what}: like blades left {each:?}");
}

/// How many times each short end at `angles` (degrees) is wrapped: the edge wrap's feed moves (by
/// [`marcam::toolpath::pass_kinds`]) in runs between two moves that are not, each run given to
/// the short end nearest its ball centres round the axis; a run that starts higher than the last
/// one given to that end ended (by over a tenth of a millimetre) is a wrap begun again.
fn wraps_per_end(tps: &[Toolpath], angles: &[f64]) -> Vec<usize> {
    let kinds = marcam::toolpath::pass_kinds(&tps[0]);
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut open = false;
    for (m, k) in tps[0].moves.iter().zip(&kinds) {
        match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } if *k == Some(marcam::toolpath::PassKind::EdgeWrap) => {
                let c = [0, 1, 2].map(|i| tip[i] + axis[i]);
                if !open {
                    runs.push(Vec::new());
                    open = true;
                }
                runs.last_mut().unwrap().push(c);
            }
            _ => open = false,
        }
    }
    let mut wraps = vec![0usize; angles.len()];
    let mut last_end: Vec<Option<f64>> = vec![None; angles.len()];
    for r in &runs {
        let (y, z) = r.iter().fold((0.0, 0.0), |s, c| (s.0 + c[1], s.1 + c[2]));
        // (a blade at A `deg` stands at `90 + deg` round the axis, from +Y towards +Z)
        let at = z.datan2(y).to_degrees() - 90.0;
        let off = |a: f64| ((at - a).rem_euclid(360.0)).min((a - at).rem_euclid(360.0));
        let b = (0..angles.len())
            .min_by(|&p, &q| off(angles[p]).total_cmp(&off(angles[q])))
            .unwrap();
        let h = |c: &[f64; 3]| c[1].dhypot(c[2]);
        let (start, end) = (h(&r[0]), h(r.last().unwrap()));
        if last_end[b].is_none_or(|e| start > e + 0.1) {
            wraps[b] += 1;
        }
        last_end[b] = Some(end);
    }
    wraps
}

/// A ring of `n` blades from X -18 to -2 with as many short ones, from -18 to -8, a share `split`
/// of the pitch round from each, all `half` either side of their middle plane; and the short
/// blades' angles.
fn with_splitters(n: usize, split: f64, half: f64) -> (Mesh, Vec<f64>) {
    let pitch = 360.0 / n as f64;
    let mut bl = Vec::new();
    for k in 0..n {
        let a = k as f64 * pitch;
        bl.push((a, -18.0, -2.0));
        bl.push((a + split * pitch, -18.0, -8.0));
    }
    let short = (0..n).map(|k| (k as f64 + split) * pitch).collect();
    (blades_thick(&bl, half), short)
}

/// The edge wrap's feed moves (by [`marcam::toolpath::pass_kinds`]), their count.
fn wrap_moves(tps: &[Toolpath]) -> usize {
    let kinds = marcam::toolpath::pass_kinds(&tps[0]);
    tps[0]
        .moves
        .iter()
        .zip(&kinds)
        .filter(|(m, k)| {
            matches!(m, Move::Pose { feed: Some(_), .. })
                && **k == Some(marcam::toolpath::PassKind::EdgeWrap)
        })
        .count()
}

/// Nine blades with nine shorter ones between them, 20 degrees apart (less than twice the 11
/// degrees the turned edge fell short of the blade's middle on four blades at an offset of 6 mm),
/// 0.6 mm thick so the ball goes down between them: offsets of 4 and 6 mm wrap the short blades'
/// ends from 7.5 mm off the axis up, from each side, with no gouge. (Between blades this close the
/// turned edge falls only a degree or two short: it passes on efcf559a too, and the rule that
/// keeps an origin past the channel's lowest where it is does not come into play: no part in the
/// review's sweeps reached it, so no test forces it)
#[test]
fn twenty_degree_pitch_wraps_its_own_ends() {
    let (mesh, short) = with_splitters(9, 0.5, 0.3);
    for y in [4.0, 6.0] {
        for sides in ["plus", "minus"] {
            let tps = plan(
                json!({"y_offset": y, "sides": sides, "x_range": [-15.0, -5.0]}),
                &mesh,
            );
            let left = left_on_ends_at(&tps, -8.0, 1.0, &short, 7.5);
            let n = wrap_moves(&tps);
            eprintln!("20 degree pitch, {sides}, offset {y}: left {left:?}, {n} wrap moves");
            assert!(
                n > 0 && left.0 < 0.12 && left.1 < 0.12,
                "{sides}, offset {y}: {left:?}"
            );
            let wraps = wraps_per_end(&tps, &short);
            eprintln!("wraps per short end, {sides}, offset {y}: {wraps:?}");
            assert!(
                wraps.iter().all(|&w| w == 1),
                "20 degree pitch, {sides}, offset {y}: each short end wrapped once, {wraps:?}"
            );
        }
    }
}

/// Six blades with six shorter ones 24 degrees round from each (channels of 24 and 36 degrees,
/// their floors at different heights): from the plus side at offsets of 4 and 6 mm the short ends
/// are wrapped, the levels down to the lowest within the wrapped channel's own span (no gouge).
/// The six like blades alike, within 0.01 mm of one another. On 9677b0ed not at 6 mm: four kept
/// 0.006 mm, one 0.045 and one 0.106 (80% of its points over 0.02 mm, 15% of all): a ball's
/// radius past the short ends' faces (X -7, on the grid) whether the ball touches a face turns on
/// the last bit of the part's corners, each channel's floor there shrank to a sliver or a few,
/// and two of the six channels, widened from wall top to wall top, were joined across to the
/// channel past the ends: they did not end there, and the wrap, asked at a channel's end, was not.
/// Now off the axis the wrap is also asked where a channel goes on across such a floor.
#[test]
fn uneven_channels_wrap_within_their_own() {
    let (mesh, short) = with_splitters(6, 0.4, 0.6);
    for y in [4.0, 6.0] {
        let tps = plan(
            json!({"y_offset": y, "sides": "plus", "x_range": [-15.0, -5.0]}),
            &mesh,
        );
        let left = left_on_ends_at(&tps, -8.0, 1.0, &short, 8.5);
        let each = left_on_each(&tps, &short, 8.5);
        let n = wrap_moves(&tps);
        eprintln!(
            "uneven channels, plus, offset {y}: left {left:?}, each {each:?}, {n} wrap moves"
        );
        assert!(
            n > 0 && left.0 < 0.12 && left.1 < 0.12,
            "offset {y}: {left:?}"
        );
        assert_alike(&each, &format!("uneven channels, plus, offset {y}"));
        let wraps = wraps_per_end(&tps, &short);
        eprintln!("wraps per short end, offset {y}: {wraps:?}");
        assert!(
            wraps.iter().all(|&w| w == 1),
            "uneven channels, plus, offset {y}: each short end wrapped once, {wraps:?}"
        );
    }
}

/// Four blades 1 mm thick whose middle planes are 1.5 mm off the axis, from the plus side at
/// offsets of 4 and 6 mm, the ends that look along +X: the turned edge stood on the blade's side,
/// which goes on past the end there, and the end was left out before the walk (1.0 mm left on 66%
/// of the end faces at 4 mm on efcf559a, as on 8c3821c6). Now whether the blade goes on is asked
/// at the walked origin only, off the axis: wrapped, within 0.02 mm.
#[test]
fn off_plane_blades_wrap_from_the_plus_side() {
    let four: Vec<(f64, f64, f64)> = (0..4).map(|k| (k as f64 * 90.0, -18.0, -8.0)).collect();
    let mesh = blades_off(&four, 0.5, 1.5);
    for y in [4.0, 6.0] {
        let tps = plan(
            json!({"y_offset": y, "sides": "plus", "x_range": [-15.0, -5.0]}),
            &mesh,
        );
        let left = left_on_ends_off(&tps, -8.0, 1.0, &[0.0, 90.0, 180.0, 270.0], 5.25, 1.5);
        eprintln!("off plane, plus, offset {y}: left {left:?}");
        assert!(left.0 < 0.02 && left.1 == 0.0, "offset {y}: {left:?}");
    }
}
