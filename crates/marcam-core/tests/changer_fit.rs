//! A job's tools fitted into a 6-slot tool changer (survey item 44): on
//! `tests/fixtures/changer_fit` (a plate cut with eight tools, the 4 mm T2 used again at the
//! end, for a Carvera). With the tools' own numbers the machine check refuses T7 and T8 (no slot
//! for them). With `changer_slots = 6` every tool change is to a slot 1-6, the program stops
//! twice (`M600`, the Carvera's pause) for a tool swapped in by hand, the one wanted furthest ahead giving up its slot
//! (T2 kept for the outline: a first-in-first-out changer swaps three times), and the toolpaths
//! are the same: the same time, no NC check issue.

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

/// Hand swaps for tool changes `seq` with `k` slots, first in first out (for comparison).
fn fifo_swaps(seq: &[u32], k: usize) -> usize {
    let mut mag: std::collections::VecDeque<u32> = Default::default();
    let mut swaps = 0;
    for &t in seq {
        if mag.contains(&t) {
            continue;
        }
        if mag.len() == k {
            mag.pop_front();
            swaps += 1;
        }
        mag.push_back(t);
    }
    swaps
}

#[test]
fn eight_tools_in_six_slots() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/changer_fit");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("changer_fit_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("plate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let tp = &tps[0];
        let nc = marcam::post(tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let errors: Vec<String> = marcam::profiles::check_limits(job, &tps, &m)
            .into_iter()
            .filter(|i| i.severity == "error")
            .map(|i| i.message)
            .collect();
        let tools: Vec<u32> = nc
            .lines()
            .filter_map(|l| l.strip_prefix('T')?.split(' ').next()?.parse().ok())
            .collect();
        // (the Carvera's pause is M600: its firmware ignores M0)
        assert_eq!(m.post.pause.as_deref(), Some("M600"));
        assert!(
            !nc.lines().any(|l| l.trim() == "M0"),
            "{setup}: an M0 a Carvera ignores"
        );
        let stops = nc.lines().filter(|l| l.trim() == "M600").count();
        let secs = marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
        let seq: Vec<u32> = tp
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::ToolChange { tool, .. } => Some(*tool),
                _ => None,
            })
            .collect();
        eprintln!("{setup}: changes {seq:?}, written {tools:?}, {stops} stop(s), errors {errors:?}, {secs:.0} s, first in first out {} swap(s)", fifo_swaps(&seq, 6));
        out.push((errors, tools, stops, secs, seq));
    }
    let (b, a) = (&out[0], &out[1]);
    assert!(b.0.iter().any(|e| e.contains("T7")) && b.0.iter().any(|e| e.contains("T8")));
    assert!(b.1.iter().any(|&t| t > 6));
    assert!(a.0.is_empty(), "{:?}", a.0);
    assert!(a.1.iter().all(|&t| (1..=6).contains(&t)), "{:?}", a.1);
    assert_eq!(a.2, 2);
    assert!(fifo_swaps(&a.4, 6) > a.2);
    // the toolpaths themselves the same
    assert_eq!(a.4, b.4);
    assert!((a.3 - b.3).abs() < 1.0);
}

/// The pause each machine writes before a tool swapped in by hand: M600 on the Makera machines
/// (Carvera firmware ignores M0), M0 elsewhere; each with its "Swap slot" comment before it.
#[test]
fn swap_stops_use_the_machines_pause() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/changer_fit");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("changer_fit_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("plate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = &jobs.iter().find(|(s, _)| s == "after").unwrap().1;
    let tp = &marcam::plan_with_mesh(job, Some(&mesh)).unwrap()[0];
    for (id, pause) in [
        ("makera-carvera-4axis", "M600"),
        ("makera-carvera-air-4axis", "M600"),
        ("makera-z1-4axis", "M600"),
        ("linuxcnc-4axis", "M0"),
    ] {
        let m = marcam::profiles::builtin_machine(id).unwrap();
        let nc = marcam::post(tp, &m.post);
        let lines: Vec<&str> = nc.lines().map(str::trim).collect();
        let at: Vec<usize> = (0..lines.len()).filter(|&i| lines[i] == pause).collect();
        assert_eq!(at.len(), 2, "{id}: {pause} {at:?}");
        for &i in &at {
            assert!(lines[i - 1].contains("Swap slot"), "{id}: {}", lines[i - 1]);
        }
        if pause != "M0" {
            assert!(!lines.contains(&"M0"), "{id}");
        }
    }
}
