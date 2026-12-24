//! Rotary parallel, circular: the rings are a stepover apart along the part's surface, not along X.
//! On a slope the surface between two rings is longer than their X step, and the cusp grows with
//! it (impeller finishes compared, 2026-12-18: p50 0.016 mm against 0.007 for the line pattern).
//! The op's `ring_spacing` chooses: `constant` (the default: a stepover apart in X), `mean` (by the
//! mean slope of the turn) or `steepest` (by the steepest slope of the turn).

use marcam::mesh::Mesh;
use marcam::{plan_with_mesh, Move};
use serde_json::json;

/// The radius at X `x` and angle `a` of [`bar_of`]: `4 + slope (x + 30)`, times `1 + wobble cos 2a`.
fn radius(slope: f64, wobble: f64, x: f64, a: f64) -> f64 {
    (4.0 + slope * (x + 30.0)) * (1.0 + wobble * (2.0 * a).cos())
}

/// A bar of radius 4 at X -30 growing by `slope` mm a mm of X (0: a cylinder), open ended.
fn bar(slope: f64) -> Mesh {
    bar_of(slope, 0.0)
}

/// As [`bar`], its section an oval (`wobble`): the slope differs round the turn, from
/// `slope (1 - wobble)` to `slope (1 + wobble)`.
fn bar_of(slope: f64, wobble: f64) -> Mesh {
    let n = 90;
    let at = |x: f64, i: usize| {
        let a = i as f64 * std::f64::consts::TAU / n as f64;
        let r = radius(slope, wobble, x, a);
        [x, r * a.cos(), r * a.sin()]
    };
    let mut t = Vec::new();
    let m = 40;
    for k in 0..m {
        let (xa, xb) = (
            -30.0 + 20.0 * k as f64 / m as f64,
            -30.0 + 20.0 * (k + 1) as f64 / m as f64,
        );
        for i in 0..n {
            let p = [at(xa, i), at(xa, i + 1), at(xb, i + 1), at(xb, i)];
            t.push([p[0], p[1], p[2]]);
            t.push([p[0], p[2], p[3]]);
        }
    }
    Mesh {
        triangles: t,
        faces: vec![],
    }
}

/// The rings' (X, tip radius), one per ring, of a circular finish at `step` over X -28..-12, its
/// `ring_spacing` as given (None: the field left out).
fn rings_by(m: &Mesh, step: f64, spacing: Option<&str>) -> Vec<(f64, f64)> {
    let mut op = json!({"id": "op1", "type": "rotary_parallel", "tool": 1, "pattern": "circular",
        "x_range": [-28.0, -12.0], "stepover_mm": step, "sample_deg": 5.0, "smoothing": 0.0,
        "feed": 600.0, "plunge_feed": 60.0});
    if let Some(s) = spacing {
        op["ring_spacing"] = json!(s);
    }
    let project = json!({
        "schema_version": "0.2", "name": "cone", "models": [],
        "tools": [{"number": 1, "description": "t", "kind": "ball", "diameter": 2.0, "flute_length": 12}],
        "setups": [{
            "id": "s1", "kind": "rotary", "machine": "makera-z1-4axis",
            "stock": {"shape": "cylinder", "radius": 32.0, "length": 40.0},
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": [op],
            "outputs": [{"name": "f", "title": "f", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1;
    let tps = plan_with_mesh(&job, Some(m)).unwrap();
    // a ring: the cuts that turn at one X (A changes, X does not)
    let (mut x, mut a) = (0.0, 0.0);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for mv in tps.iter().flat_map(|t| &t.moves) {
        match *mv {
            Move::Rapid { x: nx, a: na, .. } => {
                x = nx.unwrap_or(x);
                a = na.unwrap_or(a);
            }
            Move::Cut {
                x: nx, r, a: na, ..
            } => {
                if (nx - x).abs() < 1e-9
                    && (na - a).abs() > 1e-9
                    && out.last().is_none_or(|l| (l.0 - nx).abs() > 1e-6)
                {
                    out.push((nx, r));
                }
                (x, a) = (nx, na);
            }
            _ => {}
        }
    }
    out
}

/// The rings with `ring_spacing` mean (the spacing before `constant` was the default).
fn rings(m: &Mesh, step: f64) -> Vec<(f64, f64)> {
    rings_by(m, step, Some("mean"))
}

#[test]
fn rings_on_a_45_degree_cone_are_a_stepover_apart_on_the_surface() {
    let step = 0.5;
    let r = rings(&bar(1.0), step);
    assert!(r.len() > 20, "{} rings", r.len());
    assert!((r[0].0 + 28.0).abs() < 1e-6 && (r.last().unwrap().0 + 12.0).abs() < 1e-6);
    for w in r.windows(2) {
        let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        assert!(
            d <= step * 1.05 && d >= step * 0.8,
            "{d} mm between rings at X {}",
            w[0].0
        );
    }
}

#[test]
fn rings_on_a_cylinder_are_the_plain_x_steps() {
    let step = 0.5;
    let r = rings(&bar(0.0), step);
    assert_eq!(r.len(), 33, "{r:?}");
    for (i, p) in r.iter().enumerate() {
        assert!(
            (p.0 - (-28.0 + 0.5 * i as f64)).abs() < 1e-6,
            "ring {i} at {}",
            p.0
        );
    }
}

/// The widest the surface gets between two rings of the oval cone, over the turn: the rings' X
/// steps taken to the surface at each angle.
fn widest_gap(xs: &[f64], slope: f64, wobble: f64) -> f64 {
    let mut worst = 0.0f64;
    for w in xs.windows(2) {
        for k in 0..360 {
            let a = (k as f64).to_radians();
            let d = (w[1] - w[0])
                .hypot(radius(slope, wobble, w[1], a) - radius(slope, wobble, w[0], a));
            worst = worst.max(d);
        }
    }
    worst
}

#[test]
fn the_three_ring_spacings_plan_and_each_is_closer_to_the_stepover_than_the_last() {
    let (step, slope, wobble) = (0.5, 1.0, 0.3);
    let m = bar_of(slope, wobble);
    let xs = |s: Option<&str>| -> Vec<f64> { rings_by(&m, step, s).iter().map(|r| r.0).collect() };
    let (constant, mean, steepest) = (xs(Some("constant")), xs(Some("mean")), xs(Some("steepest")));
    for v in [&constant, &mean, &steepest] {
        assert!((v[0] + 28.0).abs() < 1e-6 && (v.last().unwrap() + 12.0).abs() < 1e-6);
    }
    // the more of the slope counted, the more rings
    assert_eq!(constant.len(), 33, "{constant:?}");
    assert!(
        mean.len() > constant.len(),
        "{} {}",
        mean.len(),
        constant.len()
    );
    assert!(
        steepest.len() > mean.len(),
        "{} {}",
        steepest.len(),
        mean.len()
    );
    // and the surface between two rings, where the turn is steepest: constant widest, steepest the
    // stepover or under
    let (wc, wm, ws) = (
        widest_gap(&constant, slope, wobble),
        widest_gap(&mean, slope, wobble),
        widest_gap(&steepest, slope, wobble),
    );
    assert!(
        wc > wm && wm > ws,
        "constant {wc}, mean {wm}, steepest {ws}"
    );
    assert!(
        ws <= step * 1.1,
        "steepest: {ws} mm of surface between rings for {step}"
    );
    assert!(
        wm > step * 1.02,
        "mean: {wm} should still pass the stepover on the steepest side"
    );
}

#[test]
fn constant_is_the_default_and_the_plain_x_steps() {
    let (step, m) = (0.5, bar_of(1.0, 0.3));
    let left_out = rings_by(&m, step, None);
    assert_eq!(left_out, rings_by(&m, step, Some("constant")));
    assert_eq!(left_out.len(), 33);
    for (i, p) in left_out.iter().enumerate() {
        assert!(
            (p.0 - (-28.0 + 0.5 * i as f64)).abs() < 1e-9,
            "ring {i} at {}",
            p.0
        );
    }
}

#[test]
fn every_spacing_keeps_a_cylinder_to_the_plain_x_steps() {
    for s in ["constant", "mean", "steepest"] {
        let r = rings_by(&bar(0.0), 0.5, Some(s));
        assert_eq!(r.len(), 33, "{s}: {r:?}");
    }
}

#[test]
fn a_project_without_ring_spacing_loads_as_constant_and_keeps_it_out_of_its_json() {
    use marcam::job::{Operation, RingSpacing};
    let load = |field: &str| -> Operation {
        let text = format!(
            r#"{{"type": "rotary_parallel", "tool": 1, "pattern": "circular", "x_range": [-28.0, -12.0], "stepover_mm": 0.5, "feed": 600.0, "plunge_feed": 60.0{field}}}"#
        );
        serde_json::from_str(&text).unwrap()
    };
    let spacing = |o: &Operation| match o {
        Operation::RotaryParallel(f) => f.ring_spacing,
        _ => panic!("not a rotary parallel"),
    };
    assert_eq!(spacing(&load("")), RingSpacing::Constant);
    assert_eq!(
        spacing(&load(r#", "ring_spacing": "constant""#)),
        RingSpacing::Constant
    );
    assert_eq!(
        spacing(&load(r#", "ring_spacing": "mean""#)),
        RingSpacing::Mean
    );
    let steep = load(r#", "ring_spacing": "steepest""#);
    assert_eq!(spacing(&steep), RingSpacing::Steepest);
    // saved again: constant is left out (the old projects' text, and their cache keys, unchanged),
    // the others kept
    assert!(!serde_json::to_string(&load(""))
        .unwrap()
        .contains("ring_spacing"));
    assert!(serde_json::to_string(&steep)
        .unwrap()
        .contains(r#""ring_spacing":"steepest""#));
}
