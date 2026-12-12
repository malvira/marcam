//! The A axis's top rate in the post (survey item 14): the knob's rotary program posted for the
//! LinuxCNC post (G93, F = 1 / minutes a move) and the Z1 (G94, F read `linear_or_arc`) with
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

/// The highest A rate (deg/min) of the program's feed moves, and their total minutes, each move
/// timed as the machine reads its F (`feed_length` in its feed mode: on the Z1 a move with A and
/// a linear part takes the larger of the two, the A arc at the tip's radius, a pure turn deg/min).
fn a_rates(g: &str, m: &Machine) -> (f64, f64) {
    let inverse = m.feed_mode == marcam::FeedMode::InverseTime;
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
                let radius = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
                let len = marcam::machine::feed_length(
                    m.feed_mode,
                    m.surface_radius_pad,
                    [q[0] - p[0], q[1] - p[1], q[2] - p[2], q[3] - p[3]],
                    radius,
                );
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
    for base in [Machine::linuxcnc(), Machine::makera_z1()] {
        let capped = Machine {
            max_a_rate: Some(3600.0),
            ..base.clone()
        };
        let (mut t0, mut t1, mut top0, mut top1) = (0.0, 0.0, 0.0f64, 0.0f64);
        for tp in &tps {
            let (a, m) = a_rates(&post(tp, &base), &base);
            let (b, n) = a_rates(&post(tp, &capped), &capped);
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

/// The fixture (`tests/fixtures/a_rate`: a slim twisted bar finished in rings near the axis, A
/// turning fast) posted for the Z1 as it is and with its capped profile (`z1_max_a_rate`, the
/// Z1's own with `max_a_rate` 3600), both reading F as the Z1 does (`linear_or_arc`): capped, A
/// turns no faster than 3600 deg/min on any cut, and the estimate, which reads F the same way,
/// says the longer time.
#[test]
fn the_fixture_on_the_z1_as_it_reads_f() {
    let d = root().join("tests/fixtures/a_rate");
    let (text, _) =
        marcam::project_file::read_bundle(&std::fs::read(d.join("a_rate.marcam")).unwrap())
            .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::Mesh::load(&d.join("a_rate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let tps = plan_with_mesh(&jobs[0].1, Some(&mesh)).unwrap();
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let capped = marcam::profiles::MachineProfile::from_json(
        &std::fs::read_to_string(d.join("z1_max_a_rate.machine.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(capped.post.feed_mode, z1.post.feed_mode);
    assert_eq!(capped.post.max_a_rate, Some(3600.0));
    let mut out = Vec::new();
    for prof in [&z1, &capped] {
        let (mut top, mut mins, mut est) = (0.0f64, 0.0, 0.0);
        for tp in &tps {
            let (a, m) = a_rates(&post(tp, &prof.post), &prof.post);
            top = top.max(a);
            mins += m;
            est += marcam::estimate::estimate_toolpath(tp, prof)
                .estimate
                .total_s;
        }
        eprintln!(
            "{}: A up to {top:.0} deg/min, {mins:.2} min of feed, estimate {est:.0} s",
            prof.name
        );
        out.push((top, mins, est));
    }
    let ((top0, m0, e0), (top1, m1, e1)) = (out[0], out[1]);
    assert!(top0 > 3600.0, "{top0}");
    assert!(top1 <= 3600.0 * 1.03, "{top1}");
    assert!(m1 > m0 && e1 > e0, "{out:?}");
}
