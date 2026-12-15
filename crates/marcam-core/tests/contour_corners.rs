//! A contour round an outline whose round corners are tighter than the tool (Mar's Gridfinity
//! bin, 2026-12-14: the pocket's corners, 2.7 mm round, traced 1.6 mm in under the stacking lip's
//! ledge with a 3.175 mm cutter). The tool's path was the outline's every edge moved over by the
//! radius and joined at their crossings: round a corner of many short edges tighter than that, the
//! moved edges crossed the wrong way and the path looped back out into the part (a "swallowtail").
//! Now the tool keeps a radius off the outline all the way round: into such a corner only as far
//! as it fits.

use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A rounded square centred on (0, 0): half size `h`, corners of radius `rc` in `seg` edges each,
/// counter-clockwise.
fn rounded(h: f64, rc: f64, seg: usize) -> Vec<[f64; 2]> {
    let c = h - rc;
    let mut out = Vec::new();
    for (q, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        for k in 0..=seg {
            let a = std::f64::consts::FRAC_PI_2 * (q as f64 + k as f64 / seg as f64);
            out.push([sx * c + rc * a.cos(), sy * c + rc * a.sin()]);
        }
    }
    out
}

fn to_loop(l: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a[0] + dx * t - q[0]).hypot(a[1] + dy * t - q[1])
        })
        .fold(f64::INFINITY, f64::min)
}

fn inside(l: &[[f64; 2]], q: [f64; 2]) -> bool {
    let n = l.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a[1] > q[1]) != (b[1] > q[1])
            && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            c = !c;
        }
    }
    c
}

/// The cuts of a contour (the 3.175 mm flat) round `path` on `side`, planned on the picking
/// bracket's project (its stock; the part does not matter here).
fn cuts(path: &[[f64; 2]], side: &str) -> Vec<[f64; 3]> {
    let dir = root().join("tests/fixtures/picking");
    let mut p: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("bracket.project.json")).unwrap())
            .unwrap();
    // (over the bracket's middle, X30 Y20)
    let path: Vec<[f64; 2]> = path.iter().map(|q| [q[0] + 30.0, q[1] + 20.0]).collect();
    let op = json!({ "id": "c", "type": "contour", "tool": 2, "path": path, "side": side,
        "top": 0.0, "depth": 1.0, "step_down": 1.0, "feed": 600.0, "plunge_feed": 100.0,
        "index_a": 0.0, "in_process": false });
    p["setups"][0]["operations"] = json!([op]);
    p["setups"][0]["outputs"] = json!([{ "name": "c", "title": "c", "operations": ["c"] }]);
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = dir.clone();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let tps = marcam::plan_with_mesh(job, None).unwrap();
    tps.iter()
        .flat_map(|tp| tp.moves.iter())
        .filter_map(|m| match m {
            marcam::toolpath::Move::Line3 { x, y, z, .. } if *z < -0.5 => {
                Some([*x - 30.0, *y - 20.0, *z])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_contour_keeps_a_radius_off_corners_tighter_than_the_tool() {
    let r = 3.175 / 2.0;
    for (rc, seg) in [(1.1, 12), (0.5, 24), (1.5, 6)] {
        let l = rounded(10.0, rc, seg);
        let c = cuts(&l, "inside");
        assert!(!c.is_empty());
        let near = c
            .iter()
            .map(|q| to_loop(&l, [q[0], q[1]]))
            .fold(f64::INFINITY, f64::min);
        let out = c.iter().filter(|q| !inside(&l, [q[0], q[1]])).count();
        assert!(
            near >= r - 0.01 && out == 0,
            "inside, corners {rc} mm round: a cut {near:.4} mm from the outline (the tool {r}), {out} outside it"
        );
        // and along the straight sides, on the wall
        assert!(c
            .iter()
            .any(|q| (to_loop(&l, [q[0], q[1]]) - r).abs() < 0.005));
    }
    // outside an outline the moved edges never cross: as it was
    let l = rounded(10.0, 1.1, 12);
    let c = cuts(&l, "outside");
    let near = c
        .iter()
        .map(|q| to_loop(&l, [q[0], q[1]]))
        .fold(f64::INFINITY, f64::min);
    assert!(near >= r - 0.01, "outside: {near}");
}
