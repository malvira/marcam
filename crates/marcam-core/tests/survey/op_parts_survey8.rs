//! (survey item 8: the fillet pencil pass as a rolling ball, `fillet_find: rolling_ball`) on the
//! op test part `op_impeller`: its flowline (op3) on both blade sides, X -8..-4, the pencil pass
//! along the blades' roots found at the foot (the default) and by the rolling ball. The impeller's
//! roots are sharp (no fillet: a corner tighter than any ball), so the gain is small: both plan
//! clean, the rolling ball's pencil jumps no more and leaves no more along the roots. With the
//! blades' sides near their roots picked (no pencil at the foot, as before) the rolling ball's
//! pencil runs and leaves less there.

use crate::op_parts;

use marcam::{Move, Toolpath};
use serde_json::json;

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

/// Points on the blades' sides near their roots (0.05 to 0.6 mm off the hub, normal across the
/// radius), X -7.5..-4.5, about 0.1 mm apart.
fn root_points(mesh: &marcam::Mesh) -> Vec<[f64; 3]> {
    let mut pts = Vec::new();
    for t in &mesh.triangles {
        let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        let rho = c[1].hypot(c[2]);
        let (u, v) = (
            [0, 1, 2].map(|i| t[1][i] - t[0][i]),
            [0, 1, 2].map(|i| t[2][i] - t[0][i]),
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        let radial = (n[1] * c[1] + n[2] * c[2]) / (nl * rho);
        if !(-7.5..=-4.5).contains(&c[0]) || rho > 4.6 || radial.abs() > 0.5 {
            continue;
        }
        let l = (0..3)
            .map(|e| {
                let (p, q) = (t[e], t[(e + 1) % 3]);
                (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt()
            })
            .fold(0.0f64, f64::max);
        let k = (l / 0.1).ceil().max(1.0) as usize;
        for i in 0..=k {
            for j in 0..=(k - i) {
                let (a, b) = (i as f64 / k as f64, j as f64 / k as f64);
                let p = [0, 1, 2].map(|d| t[0][d] + a * u[d] + b * v[d]);
                let r = p[1].hypot(p[2]);
                if (4.05..=4.6).contains(&r) {
                    pts.push(p);
                }
            }
        }
    }
    pts
}

/// Feed moves whose tip goes more than `r`, and the mean and worst left on `pts` (the distance
/// to the nearest ball, capped at 1 mm). A way in is not counted: a feed move straight along
/// the tool's axis towards the part (against `axis`, which points to the spindle) that starts
/// where a rapid ended, as a pass comes in from above since 2026-12-18.
fn measure(tps: &[Toolpath], pts: &[[f64; 3]], r: f64) -> (usize, f64, f64) {
    let mut jumps = 0;
    let mut prev: Option<[f64; 3]> = None;
    let mut after_rapid = false;
    for mv in tps.iter().flat_map(|t| &t.moves) {
        match mv {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => {
                if let Some(p) = prev {
                    let d = (0..3).map(|i| (tip[i] - p[i]).powi(2)).sum::<f64>().sqrt();
                    // (the way in: straight into the part along the axis, from a rapid's end)
                    let dv = [0, 1, 2].map(|i| tip[i] - p[i]);
                    let cross = [
                        dv[1] * axis[2] - dv[2] * axis[1],
                        dv[2] * axis[0] - dv[0] * axis[2],
                        dv[0] * axis[1] - dv[1] * axis[0],
                    ];
                    let straight = cross.iter().map(|c| c * c).sum::<f64>().sqrt() < 1e-6 * d;
                    let into = (0..3).map(|i| dv[i] * axis[i]).sum::<f64>() < 0.0;
                    if d > r && !(after_rapid && straight && into) {
                        jumps += 1;
                    }
                }
                prev = Some(*tip);
                after_rapid = false;
            }
            Move::Pose { tip, .. } => {
                prev = Some(*tip);
                after_rapid = true;
            }
            _ => {
                prev = None;
                after_rapid = false;
            }
        }
    }
    let cs = centres(tps, r, 0.05);
    let cell = 0.5;
    let key = |p: [f64; 3]| [0, 1, 2].map(|i| (p[i] / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (i, &c) in cs.iter().enumerate() {
        grid.entry(key(c)).or_default().push(i);
    }
    let reach = ((r + 1.0) / cell).ceil() as i64;
    let (mut sum, mut worst) = (0.0, 0.0f64);
    for &p in pts {
        let g = key(p);
        let mut best = 1.0f64;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    if let Some(v) = grid.get(&[g[0] + dx, g[1] + dy, g[2] + dz]) {
                        for &i in v {
                            let c = cs[i];
                            let d = (0..3).map(|j| (c[j] - p[j]).powi(2)).sum::<f64>().sqrt();
                            best = best.min(d - r);
                        }
                    }
                }
            }
        }
        let left = best.clamp(0.0, 1.0);
        sum += left;
        worst = worst.max(left);
    }
    (jumps, sum / pts.len().max(1) as f64, worst)
}

#[test]
fn op_impeller_rolling_ball_pencil_along_the_roots() {
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let pts = root_points(&mesh);
    eprintln!("{} root points", pts.len());
    assert!(pts.len() > 1000, "{}", pts.len());
    let p = op_parts::project("op_impeller");
    let flow = |find: &str, faces: Option<&str>| {
        let mut w = op_parts::op(&p, "setup1", "op3");
        w["id"] = json!(format!("survey8_{find}"));
        w["x_range"] = json!([-8.0, -4.0]);
        w["sides"] = json!("both");
        w["fillet_pencil"] = json!(true);
        w["fillet_find"] = json!(find);
        if let Some(id) = faces {
            w["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [id]}]);
        }
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[w]));
        let (jumps, mean, worst) = measure(&r.tps, &pts, 1.0);
        eprintln!(
            "{find} picked {}: {} lines, {:.0} s, {jumps} jumps, left on the roots mean {mean:.4} worst {worst:.3}, gouge {:.4}",
            faces.is_some(), r.lines, r.secs, r.gouge
        );
        (r, jumps, mean, worst)
    };
    let (foot, fj, fm, fw) = flow("foot", None);
    let (ball, bj, bm, bw) = flow("rolling_ball", None);
    // the blades' sides near their roots picked (out to radius 5.5)
    let on: Vec<bool> = mesh
        .triangles
        .iter()
        .map(|t| {
            let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
            let (u, v) = (
                [0, 1, 2].map(|i| t[1][i] - t[0][i]),
                [0, 1, 2].map(|i| t[2][i] - t[0][i]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            let rho = c[1].hypot(c[2]);
            let radial = (n[1] * c[1] + n[2] * c[2]) / (nl * rho);
            (-9.5..=-2.5).contains(&c[0]) && rho < 5.5 && radial.abs() < 0.5
        })
        .collect();
    let id = marcam::surface::painted_id(&on);
    let (pfoot, pfj, pfm, pfw) = flow("foot", Some(&id));
    let (pball, pbj, pbm, pbw) = flow("rolling_ball", Some(&id));
    for (r, what) in [
        (&foot, "foot"),
        (&ball, "rolling ball"),
        (&pfoot, "foot, picked"),
        (&pball, "rolling ball, picked"),
    ] {
        op_parts::assert_clean(r, what, 0.01);
    }
    // (12-12, mean left on the roots: 0.1212 mm at the foot, 0.1204 by the rolling ball, 11,402
    // and 11,030 lines; picked, 0.2252 with no pencil at the foot, 0.2084 with the rolling ball's,
    // 785 and 829 lines)
    assert!(bj <= fj && pbj <= pfj, "jumps {bj} {fj} {pbj} {pfj}");
    assert!(
        fj == 0 && bj == 0 && pfj == 0 && pbj == 0,
        "jumps {fj} {bj} {pfj} {pbj}"
    );
    assert!(bm <= fm && bw <= fw + 0.002, "{bm} {bw} against {fm} {fw}");
    assert!(
        pbm < pfm && pbw <= pfw + 0.002,
        "{pbm} {pbw} against {pfm} {pfw}"
    );
    assert!(pball.lines > pfoot.lines, "{} {}", pball.lines, pfoot.lines);
    assert!((0.096..0.145).contains(&bm), "{bm}");
    assert!((0.167..0.250).contains(&pbm), "{pbm}");
    assert!((8800..13300).contains(&ball.lines), "{}", ball.lines);
}

/// (2026-12-19) The lead-in of the fillet pencil pass on the impeller's roots: the old 0.5 mm
/// against a shorter one set (`pencil_lead_in_mm`): the same left on the roots, no rapid through
/// the stock (as `marcam run` finds them), no gouge, no jump, and not longer. Not set, the plan is
/// the one the pass had before the parameter (781 lines picked, foot).
#[test]
fn op_impeller_pencil_lead_in_is_a_setting_default_unchanged() {
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let pts = root_points(&mesh);
    let on: Vec<bool> = mesh
        .triangles
        .iter()
        .map(|t| {
            let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
            let (u, v) = (
                [0, 1, 2].map(|i| t[1][i] - t[0][i]),
                [0, 1, 2].map(|i| t[2][i] - t[0][i]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            let rho = c[1].hypot(c[2]);
            let radial = (n[1] * c[1] + n[2] * c[2]) / (nl * rho);
            (-9.5..=-2.5).contains(&c[0]) && rho < 5.5 && radial.abs() < 0.5
        })
        .collect();
    let id = marcam::surface::painted_id(&on);
    let p = op_parts::project("op_impeller");
    let flow = |find: &str, picked: bool, lead: Option<f64>| {
        let mut w = op_parts::op(&p, "setup1", "op3");
        w["id"] = json!(format!("lead_{find}"));
        w["x_range"] = json!([-8.0, -4.0]);
        w["sides"] = json!("both");
        w["fillet_pencil"] = json!(true);
        w["fillet_find"] = json!(find);
        if picked {
            w["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [id]}]);
        }
        if let Some(l) = lead {
            w["pencil_lead_in_mm"] = json!(l);
        }
        let pr = op_parts::only(&p, "setup1", &[], &[w]);
        let r = op_parts::run(&pr);
        // (rapids through the stock, as `marcam run` finds them)
        let libs = marcam::profiles::builtin_libraries();
        let d = op_parts::dir();
        let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
        let mut q = pr.clone();
        q.as_object_mut().unwrap().remove("test_setup");
        let jobs = marcam::project::jobs_from_any_with(
            &serde_json::to_string(&q).unwrap(),
            &libs,
            &meshes,
        )
        .expect("its jobs");
        let job = &jobs
            .iter()
            .find(|(n, _)| *n == "setup1")
            .expect("the setup")
            .1;
        let m = marcam::load_mesh(job, &op_parts::dir()).expect("its part");
        let through = marcam::rapids_through_stock(job, &r.tps, m.as_ref(), 0.3, 180)
            .expect("the rapids' check");
        let hits: usize = through.iter().map(|p| p.1.len()).sum();
        let (jumps, mean, worst) = measure(&r.tps, &pts, 1.0);
        eprintln!(
            "{find} picked {picked}, pencil lead-in {lead:?}: {} lines, {:.0} s, {jumps} jumps, {hits} rapids through the stock, left mean {mean:.4} worst {worst:.3}, gouge {:.4}",
            r.lines, r.secs, r.gouge
        );
        op_parts::assert_clean(&r, find, 0.01);
        assert_eq!(hits, 0, "{find} {lead:?}: rapids through the stock");
        assert_eq!(jumps, 0, "{find} {lead:?}");
        (r, mean, worst)
    };
    for (find, picked) in [("foot", true), ("foot", false), ("rolling_ball", true)] {
        let (old, om, ow) = flow(find, picked, Some(0.5));
        // (not set: the 0.5 mm it always was)
        let (dflt, dm, dw) = flow(find, picked, None);
        assert_eq!(
            (dflt.lines, dflt.secs, dm, dw),
            (old.lines, old.secs, om, ow)
        );
        assert_eq!(dflt.nc, old.nc, "{find}: not set is the old plan");
        // (a shorter one: the same left on the roots, never longer; on this part the ways in
        // down the channels feed from the top of the stock beside them whatever the lead-in, the
        // rapid's ball within 0.05 mm of it all the way down, so it changes nothing)
        let (new, nm, nw) = flow(find, picked, Some(0.2));
        assert!(
            new.secs <= old.secs + 0.5,
            "{find}: {} s against {}",
            new.secs,
            old.secs
        );
        assert!(
            (nm - om).abs() < 0.01 && nw <= ow + 0.01,
            "{find}: left {nm} {nw} against {om} {ow}"
        );
        if find == "foot" && picked {
            // (the plan the pass had before there was a lead-in to set)
            assert_eq!(old.lines, 781, "{}", old.lines);
        }
    }
}

/// What a program's fingerprint holds: the number of motion lines (a line, comments cut off,
/// that begins with X, Y, Z, A or G and holds an X, Y, Z or A word: G0-G3 moves, but also the
/// modal lines and any G-code line with an axis word), for each address letter the sum of |value|
/// and the number of words, and for each axis (X, Y, Z, A) its travel, the sum of |v - previous v|
/// over the axis words of the motion lines (the first word counts from 0).
struct Print {
    moves: usize,
    sums: std::collections::BTreeMap<char, (f64, usize)>,
    travel: std::collections::BTreeMap<char, f64>,
}

fn fingerprint(text: &[String]) -> Print {
    let mut out = Print {
        moves: 0,
        sums: Default::default(),
        travel: Default::default(),
    };
    let mut last = std::collections::BTreeMap::new();
    for l in text.iter().flat_map(|g| g.lines()) {
        let l = l.split('(').next().unwrap_or("");
        let l = l.split(';').next().unwrap_or("");
        let t = l.trim_start();
        let motion = t.starts_with(['X', 'Y', 'Z', 'A', 'G']) && t.contains(['X', 'Y', 'Z', 'A']);
        if motion {
            out.moves += 1;
        }
        let cs: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            if cs[i].is_ascii_alphabetic() {
                let mut j = i + 1;
                while j < cs.len() && (cs[j].is_ascii_digit() || matches!(cs[j], '.' | '-' | '+')) {
                    j += 1;
                }
                let w: String = cs[i + 1..j].iter().collect();
                if let Ok(v) = w.parse::<f64>() {
                    let c = cs[i].to_ascii_uppercase();
                    let e = out.sums.entry(c).or_insert((0.0, 0));
                    e.0 += v.abs();
                    e.1 += 1;
                    if motion && matches!(c, 'X' | 'Y' | 'Z' | 'A') {
                        let from = last.insert(c, v).unwrap_or(0.0);
                        *out.travel.entry(c).or_insert(0.0) += (v - from).abs();
                    }
                }
                i = j.max(i + 1);
            } else {
                i += 1;
            }
        }
    }
    out
}

/// The most a letter's sum may move on another platform: the post prints coordinates and A to
/// 0.001 and F as a whole number, and a value on a rounding edge can print one unit apart, so
/// 5% of the golden's words of that letter may differ by one unit (a letter with 4 words: none).
fn tolerance(c: char, words: usize) -> f64 {
    let unit = if c == 'F' { 1.0 } else { 0.001 };
    (words as f64 * unit * 0.05).max(unit * 0.5)
}

/// (2026-12-19) Golden: the three impeller flowline plans with no lead-in set are the plans
/// origin/main made before the setting existed (da946a20, before d7c7fde0 added it); the goldens
/// below come from a backported copy of this test run on da946a20, and the current code gives the
/// same values. Not an exact hash of the G-code: a hash made on Windows failed on Linux CI, and the
/// post prints coordinates to 0.001 and F as an integer, so on another platform a value on a
/// rounding edge may print one unit apart. So the golden is: the time within 0.1 s; for each
/// address letter the sum of |value| and for X, Y, Z, A the travel (catches reordered or reversed
/// passes), each within 5% of the letter's words flipping one unit (see `tolerance`: plan 0's 717 X words absorb 35 flips of the last
/// digit, its 692 F words 34 flips of 1); and the line and move counts: exact for plan 0 (781, the one confirmed on Ubuntu), within
/// 2 for plans 1 and 2 (not seen on Linux; a path point on a tolerance edge may be kept or
/// dropped), where the sums also get 2 mean-sized words of slack. A lead-in or any real change of
/// the pass moves the sums and the travel by whole mm, a thousand times over these margins.
#[test]
fn op_impeller_default_lead_in_plans_are_those_of_before_the_setting() {
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let on: Vec<bool> = mesh
        .triangles
        .iter()
        .map(|t| {
            let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
            let (u, v) = (
                [0, 1, 2].map(|i| t[1][i] - t[0][i]),
                [0, 1, 2].map(|i| t[2][i] - t[0][i]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
            let rho = c[1].hypot(c[2]);
            let radial = (n[1] * c[1] + n[2] * c[2]) / (nl * rho);
            (-9.5..=-2.5).contains(&c[0]) && rho < 5.5 && radial.abs() < 0.5
        })
        .collect();
    let id = marcam::surface::painted_id(&on);
    let p = op_parts::project("op_impeller");
    let mut got = Vec::new();
    for (find, picked) in [("foot", true), ("foot", false), ("rolling_ball", true)].into_iter() {
        let mut w = op_parts::op(&p, "setup1", "op3");
        w["id"] = json!(format!("golden_{find}"));
        w["x_range"] = json!([-8.0, -4.0]);
        w["sides"] = json!("both");
        w["fillet_pencil"] = json!(true);
        w["fillet_find"] = json!(find);
        if picked {
            w["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [id]}]);
        }
        let r = op_parts::run(&op_parts::only(&p, "setup1", &[], &[w]));
        let print = fingerprint(&r.nc);
        eprintln!(
            "GOLDEN {find} picked {picked}: {} lines, {} moves, {:.3} s, {:?}, travel {:?}",
            r.lines, print.moves, r.secs, print.sums, print.travel
        );
        got.push((r.lines, print, r.secs));
    }
    for (i, (g, (lines, print, secs))) in GOLDEN.iter().zip(&got).enumerate() {
        let who = format!("plan {i}");
        let slack = if i == 0 { 0 } else { 2 };
        assert!(
            g.0.abs_diff(*lines) <= slack,
            "{who}: {lines} lines against {}",
            g.0
        );
        assert!(
            g.1.abs_diff(print.moves) <= slack,
            "{who}: {} moves against {}",
            print.moves,
            g.1
        );
        assert!((g.2 - secs).abs() <= 0.1, "{who}: {secs} s against {}", g.2);
        assert_eq!(
            g.3.len(),
            print.sums.len(),
            "{who}: address letters {:?}",
            print.sums
        );
        for ((c, want, words), (d, (have, _))) in g.3.iter().zip(&print.sums) {
            assert_eq!(c, d, "{who}: address letters");
            let mean = want / *words as f64;
            let tol = tolerance(*c, *words) + slack as f64 * mean;
            assert!(
                (want - have).abs() <= tol,
                "{who}: sum of |{c}| {have} against {want} (within {tol})"
            );
        }
        for (c, want, words) in g.4 {
            let have = print.travel[c];
            let tol = tolerance(*c, *words) + slack as f64 * (want / *words as f64);
            assert!(
                (want - have).abs() <= tol,
                "{who}: {c} travel {have} against {want} (within {tol})"
            );
        }
    }
}

/// (lines, moves, seconds, [(letter, sum of |value|, words)], [(axis, travel, words)]), see the test.
type Golden = (
    usize,
    usize,
    f64,
    &'static [(char, f64, usize)],
    &'static [(char, f64, usize)],
);
const GOLDEN: [Golden; 3] = [
    (
        781,
        771,
        252.036,
        &[
            ('A', 248574.75, 647),
            ('F', 226568.0, 692),
            ('G', 1010.0, 776),
            ('M', 44.0, 4),
            ('P', 3.0, 1),
            ('S', 12000.0, 1),
            ('T', 5.0, 1),
            ('X', 4302.215, 717),
            ('Y', 3214.469, 717),
            ('Z', 1832.58, 744),
        ],
        &[
            ('A', 2152.8, 647),
            ('X', 127.024, 717),
            ('Y', 25.364, 717),
            ('Z', 447.978, 744),
        ],
    ),
    (
        11402,
        11392,
        382.936,
        &[
            ('A', 4357540.574, 11297),
            ('F', 8409299.0, 11362),
            ('G', 11680.0, 11397),
            ('M', 44.0, 4),
            ('P', 3.0, 1),
            ('S', 12000.0, 1),
            ('T', 5.0, 1),
            ('X', 68040.75, 11364),
            ('Y', 22933.546, 11364),
            ('Z', 50149.357, 11382),
        ],
        &[
            ('A', 9532.022, 11297),
            ('X', 968.0, 11364),
            ('Y', 236.222, 11364),
            ('Z', 226.114, 11382),
        ],
    ),
    (
        825,
        815,
        318.836,
        &[
            ('A', 254820.488, 661),
            ('F', 228542.0, 706),
            ('G', 1024.0, 820),
            ('M', 44.0, 4),
            ('P', 3.0, 1),
            ('S', 12000.0, 1),
            ('T', 5.0, 1),
            ('X', 4437.465, 741),
            ('Y', 3313.014, 741),
            ('Z', 2046.223, 778),
        ],
        &[
            ('A', 2256.3, 661),
            ('X', 145.768, 741),
            ('Y', 25.524, 741),
            ('Z', 630.938, 778),
        ],
    ),
];
