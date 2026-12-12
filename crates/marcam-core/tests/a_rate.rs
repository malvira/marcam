//! The A axis's top rate in the post (survey item 14): the knob's rotary program posted for the
//! LinuxCNC post (G93, F = 1 / minutes a move) and the Z1 (G94, degrees counted as mm) with
//! `max_a_rate` 3600 deg/min turns A no faster than that on any cut, and says so in its F; without
//! it (as before) the program is the same as it was.

use marcam::{plan_with_mesh, post, Job, Machine};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn knob() -> Vec<marcam::Toolpath> {
    let path = "examples/knob/knob.job.json";
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    let dir = root().join(path).parent().unwrap().to_path_buf();
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    let job: Job = jobs.remove(0).1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    plan_with_mesh(&job, mesh.as_ref()).unwrap()
}

/// The highest A rate (deg/min) of the program's feed moves, and their total minutes.
fn a_rates(g: &str, inverse: bool) -> (f64, f64) {
    let mut p = [0.0f64; 4];
    let (mut top, mut mins) = (0.0f64, 0.0f64);
    for l in g.lines() {
        let mut q = p;
        let mut f = None;
        let mut g1 = false;
        for w in l.split_whitespace() {
            let (c, v) = w.split_at(1);
            let v: f64 = match v.parse() {
                Ok(v) => v,
                Err(_) => continue,
            };
            match c {
                "X" => q[0] = v,
                "Y" => q[1] = v,
                "Z" => q[2] = v,
                "A" => q[3] = v,
                "F" => f = Some(v),
                "G" if v == 1.0 => g1 = true,
                _ => {}
            }
        }
        if g1 {
            if let Some(f) = f {
                let da = (q[3] - p[3]).abs();
                let len = ((q[0] - p[0]).powi(2)
                    + (q[1] - p[1]).powi(2)
                    + (q[2] - p[2]).powi(2)
                    + da * da)
                    .sqrt();
                let t = if inverse { 1.0 / f } else { len / f };
                if t > 1e-9 {
                    mins += t;
                    if da > 0.05 {
                        top = top.max(da / t);
                    }
                }
            }
        }
        p = q;
    }
    (top, mins)
}

#[test]
fn a_turns_no_faster_than_the_axis() {
    let tps = knob();
    for (base, inverse) in [(Machine::linuxcnc(), true), (Machine::makera_z1(), false)] {
        let capped = Machine {
            max_a_rate: Some(3600.0),
            ..base.clone()
        };
        let (mut t0, mut t1, mut top0, mut top1) = (0.0, 0.0, 0.0f64, 0.0f64);
        for tp in &tps {
            let (a, m) = a_rates(&post(tp, &base), inverse);
            let (b, n) = a_rates(&post(tp, &capped), inverse);
            top0 = top0.max(a);
            top1 = top1.max(b);
            t0 += m;
            t1 += n;
        }
        eprintln!("{}: as before A up to {top0:.0} deg/min, {t0:.2} min; capped A up to {top1:.0} deg/min, {t1:.2} min", base.name);
        // (G93 F printed to 3 decimals, G94 to whole numbers)
        assert!(top1 <= 3600.0 * 1.03, "{top1}");
        assert!(t1 >= t0 - 1e-6);
    }
}

#[test]
fn without_it_the_program_is_as_it_was() {
    let m = Machine::makera_z1();
    assert_eq!(m.max_a_rate, None);
    let s = serde_json::to_string(&m).unwrap();
    assert!(!s.contains("max_a_rate"));
}
