//! Waterline levels from a scallop (survey item 30), against levels a step-down apart. The
//! cusp dome part (tests/fixtures/cusp_dome: a sphere of radius 12 centred at Z -14, a round
//! boss) on a vise, a 3.175 ball: the scallop between each two levels on the dome worked out
//! exactly (two balls resting on the sphere, where their circles cross), and on the boss's
//! vertical wall.

use marcam::{limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job, Move};
use std::path::PathBuf;

const R: f64 = 1.5875;
const RS: f64 = 12.0;
const ZC: f64 = -14.0;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cusp_dome")
}

fn job(extra: &str) -> Job {
    let text = format!(
        r#"
schema_version = "0.2"
name = "cusp"
[[models]]
id = "part"
kind = "mesh"
file = "cusp_dome.stl"
[[tools]]
number = 1
library = "makera-starter"
tool = "ball-metal-3.175x10"
[[setups]]
id = "s"
name = "s"
machine = "makera-z1-4axis"
clearance = 5.0
part = ["part"]
spindle_rpm = 12000
[setups.stock]
shape = "box"
min = [0.0, 0.0, -20.0]
max = [60.0, 40.0, 0.0]
[setups.holding]
kind = "vise"
[[setups.operations]]
id = "w"
type = "waterline"
tool = 1
x_range = [14.0, 60.0]
y_range = [2.0, 38.0]
sample = 0.1
floor = -14.0
min_slope = 30.0
feed = 1000.0
plunge_feed = 60.0
{extra}
[[setups.outputs]]
name = "out"
title = "out"
operations = ["w"]
"#
    );
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1
}

/// The levels cut (the heights of the moves along them, the highest first) and the time; the
/// NC clean.
fn run(extra: &str) -> (Vec<f64>, f64) {
    let job = job(extra);
    let mesh = load_mesh(&job, &dir()).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let mut zs: Vec<f64> = Vec::new();
    let mut z0 = f64::NAN;
    for mv in &tps[0].moves {
        if let Move::Line3 { z, .. } = *mv {
            if (z - z0).abs() < 1e-9 && !zs.iter().any(|&q| (q - z).abs() < 1e-6) {
                zs.push(z);
            }
            z0 = z;
        } else if let Move::Rapid3 { z: Some(z), .. } = *mv {
            z0 = z;
        }
    }
    zs.sort_by(|a, b| b.total_cmp(a));
    let secs = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    (zs, secs)
}

/// The scallop between two levels (tip heights) on the dome: the balls' centres on the sphere
/// of radius RS + R round its centre, where their circles cross (the nearer crossing, the
/// cusp's crest) less RS.
fn dome_scallop(a: f64, b: f64) -> f64 {
    let c = |z: f64| {
        let cz = z + R - ZC;
        [((RS + R).powi(2) - cz * cz).max(0.0).sqrt(), cz]
    };
    let (p, q) = (c(a), c(b));
    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let k = (R * R - d * d / 4.0).max(0.0).sqrt();
    let n = [-(q[1] - p[1]) / d, (q[0] - p[0]) / d];
    let x = [m[0] + n[0] * k, m[1] + n[1] * k];
    let y = [m[0] - n[0] * k, m[1] - n[1] * k];
    x[0].hypot(x[1]).min(y[0].hypot(y[1])) - RS
}

/// The worst scallop on the dome's part at 30 degrees and steeper, and on the boss's wall.
fn worst(zs: &[f64]) -> (f64, f64) {
    let top = ZC + (RS + R) * 30f64.to_radians().cos() - R;
    let mut dome: f64 = 0.0;
    let mut wall: f64 = 0.0;
    for w in zs.windows(2) {
        if w[1] > ZC + 1e-6 && w[0] <= top + 1e-6 {
            dome = dome.max(dome_scallop(w[0], w[1]));
        }
        if w[1] > ZC + 1e-6 && w[0] <= -4.0 {
            let dz = w[0] - w[1];
            wall = wall.max(R - (R * R - dz * dz / 4.0).max(0.0).sqrt());
        }
    }
    (dome, wall)
}

#[test]
fn levels_from_a_scallop_meet_it_with_fewer_levels() {
    let (old, t0) = run("step_down = 0.1");
    let (new, t1) = run("step_down = 1.0\nscallop = 0.004");
    let (wo, wn) = (worst(&old), worst(&new));
    eprintln!(
        "levels {} -> {}, {t0:.0} s -> {t1:.0} s; worst scallop dome {:.4} -> {:.4}, boss wall {:.4} -> {:.4}",
        old.len(),
        new.len(),
        wo.0,
        wn.0,
        wo.1,
        wn.1
    );
    assert!(wn.0 < 0.004 * 1.15 && wn.1 < 0.004 * 1.15, "{wn:?}");
    assert!(
        new.len() * 10 < old.len() * 7,
        "{} vs {}",
        new.len(),
        old.len()
    );
    assert!(t1 < t0);
}

/// Off (no scallop): the levels a step-down apart, as before.
#[test]
fn off_is_as_it_was() {
    let (a, _) = run("step_down = 0.5");
    let (b, _) = run("step_down = 0.5\nscallop = 0.0");
    assert_eq!(a, b);
    assert!(a.windows(2).all(|w| w[0] - w[1] < 0.5 + 1e-6));
}

/// An equal-quality before: levels 0.12 mm apart leave about the worst scallop the scallop target
/// does, with more levels and in longer.
#[test]
fn levels_as_fine_as_the_scallop_take_longer() {
    let (even, t2) = run("step_down = 0.12");
    let (new, t1) = run("step_down = 1.0
scallop = 0.004");
    let (we, wn) = (worst(&even), worst(&new));
    eprintln!(
        "even 0.12: {} levels, {t2:.0} s, worst dome {:.4} wall {:.4}; scallop: {} levels, {t1:.0} s",
        even.len(),
        we.0,
        we.1,
        new.len()
    );
    assert!(we.0.max(we.1) > 0.9 * wn.0.max(wn.1), "{we:?} {wn:?}");
    assert!(t2 > t1 && even.len() > new.len());
}
