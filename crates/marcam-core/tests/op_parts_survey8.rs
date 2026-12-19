//! (survey item 8: the fillet pencil pass as a rolling ball, `fillet_find: rolling_ball`) on the
//! op test part `op_impeller`: its flowline (op3) on both blade sides, X -8..-4, the pencil pass
//! along the blades' roots found at the foot (the default) and by the rolling ball. The impeller's
//! roots are sharp (no fillet: a corner tighter than any ball), so the gain is small: both plan
//! clean, the rolling ball's pencil jumps no more and leaves no more along the roots. With the
//! blades' sides near their roots picked (no pencil at the foot, as before) the rolling ball's
//! pencil runs and leaves less there.

mod op_parts;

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

/// FNV-1a of a program's text.
fn fnv(text: &[String]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for l in text {
        for b in l.bytes().chain(std::iter::once(b'\n')) {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// (2026-12-19) Golden: the three impeller flowline plans with no lead-in set are the G-code
/// origin/main (f8d355df + c71b69e8's way in) made, byte for byte: the hashes below were made by
/// running this test, without the new settings, on origin/main (da946a20).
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
    let mut got = [0u64; 3];
    for (i, (find, picked)) in [("foot", true), ("foot", false), ("rolling_ball", true)]
        .into_iter()
        .enumerate()
    {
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
        let h = fnv(&r.nc);
        eprintln!("GOLDEN {find} picked {picked}: {h:#x} ({} lines)", r.lines);
        got[i] = h;
    }
    assert_eq!(got, GOLDEN, "the G-code changed");
}

const GOLDEN: [u64; 3] = [0xdff2d339fde78a41, 0x976a9b25c9e2d505, 0x269240f5813e5aec];
