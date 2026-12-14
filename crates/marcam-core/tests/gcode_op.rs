//! A G-code operation (survey item 50, from Kiri:Moto): a custom toolpath posted verbatim with
//! lines alone (here an M0 to stop and check a pocket) between two operations, on
//! `tests/fixtures/gcodeop`. Before, a stop meant two programs; now one, the M0 between the
//! pocket's last move and the cut-out's first, and quicker (one start and tool change). Not
//! verbatim, a program with no feed moves is still refused.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn a_stop_between_operations_in_one_program() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gcodeop");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("gcode_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("slotplate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut time = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let mut t = 0.0;
        for tp in &tps {
            let nc = marcam::post(tp, &m.post);
            let issues = marcam::verify_gcode(&nc, &marcam::limits_for(tp, &m.post));
            assert!(
                issues.is_empty(),
                "{setup}: {:?}",
                &issues[..issues.len().min(3)]
            );
            t += marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
            if setup == "after" {
                let lines: Vec<&str> = nc.lines().collect();
                let stop: Vec<usize> = (0..lines.len())
                    .filter(|&i| lines[i].starts_with("M0 "))
                    .collect();
                assert_eq!(stop.len(), 1, "{nc}");
                // after the pocket's cutting, before the cut-out's
                let cut = |i: &usize| lines[*i].starts_with("G1") || lines[*i].starts_with("G3");
                assert!((0..stop[0]).any(|i| cut(&i)), "nothing cut before the stop");
                assert!(
                    (stop[0]..lines.len()).any(|i| cut(&i)),
                    "nothing cut after the stop"
                );
            }
        }
        eprintln!("{setup}: {} program(s), {:.2} min", tps.len(), t / 60.0);
        time.push((tps.len(), t));
    }
    assert_eq!((time[0].0, time[1].0), (2, 1), "{time:?}");
    assert!(time[1].1 < time[0].1, "{time:?}");
    // not verbatim: refused as before
    let mut job = jobs.iter().find(|(s, _)| s == "after").unwrap().1.clone();
    let text2 = serde_json::to_string(&job)
        .unwrap()
        .replace("\"verbatim\":true", "\"verbatim\":false");
    job = serde_json::from_str(&text2).unwrap();
    let e = marcam::plan_with_mesh(&job, Some(&mesh))
        .unwrap_err()
        .to_string();
    assert!(e.contains("no feed moves"), "{e}");
}
