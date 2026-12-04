//! Every NC file the examples make, checked as a machine runs it (`nc_check`): each program and
//! each operation exported by itself (as the app's NC exports), for every built-in machine. The
//! fast gate's subset; `nc_sanity_full.rs` adds the 4th-axis finishing parts.

mod nc_check;

use marcam::{load_mesh, plan_with_mesh};
use nc_check::{check_all, project_jobs, root};
use std::path::PathBuf;

#[test]
fn the_interpreter_finds_what_a_machine_would_do_wrong() {
    let z1 = marcam::Machine::makera_z1();
    let run = |g: &str| nc_check::run(g, &z1, 14.0).problems;
    let ok = "G21 G90 G94\nT1 M6\nM3 S12000\nG0 Z14.125\nG0 X-10.000 Y0.000 A10.000\nG1 Z9.000 F60\nG0 Z14.125\nM5\nM30\n";
    assert!(run(ok).is_empty(), "{:?}", run(ok));
    let has = |g: &str, s: &str| run(g).iter().any(|p| p.what.contains(s));
    // (Mar's flowline file: no Y)
    assert!(has(&ok.replace(" Y0.000", ""), "Y not yet written"));
    assert!(has(&ok.replace("M3 S12000\n", ""), "spindle off"));
    assert!(has(&ok.replace(" F60", ""), "no feed"));
    assert!(has(&ok.replace("Z9.000", "Z9.0.0"), "not a number"));
    assert!(has(&ok.replace("Z9.000", "Znan"), "not a number"));
    assert!(has(
        &ok.replace("G1 Z9.000 F60\n", "G1 Z9.000 F60\nG0 A20.000\n"),
        "below the clearance"
    ));
    assert!(has(&ok.replace("M30", ""), "M30"));
    assert!(has(&ok.replace("G21 G90", "G21 G91"), "G91"));
    assert!(has(&ok.replace("A10.000", "A400.000"), "not wound back"));
    // (Mar's impeller-13 header: "((Warning: ...))", which LinuxCNC refuses)
    assert!(has(&format!("((Warning: x))\n{ok}"), "inside a comment"));
    assert!(has(&format!("(a (b) c)\n{ok}"), "inside a comment"));
    assert!(has(&format!("(a\n{ok}"), "not closed"));
    assert!(has(&format!("a)\n{ok}"), "no comment open"));
    // and again after a second tool change
    let two = ok.replace(
        "M5\nM30",
        "T2 M6\nM3 S12000\nG0 Z14.125\nG1 X-9.000 Z9.000 A10.000 F600\nM5\nM30",
    );
    assert!(has(&two, "XYA not yet written"));
}

#[test]
fn every_example_file_runs_as_planned_on_every_machine() {
    let mut n = 0;
    let mut list = vec![root().join("examples/knob/knob.job.json")];
    for dir in [
        "examples/knob",
        "examples/plate",
        "examples/ring",
        "examples/plaque",
    ] {
        let mut more: Vec<PathBuf> = std::fs::read_dir(root().join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().ends_with(".marcam.toml"))
            .collect();
        more.sort();
        list.extend(more);
    }
    for f in &list {
        for (name, job) in project_jobs(f) {
            let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
            let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
            n += check_all(&format!("{} {name}", f.display()), &tps);
        }
    }
    eprintln!("{n} files checked");
    assert!(n >= 100, "only {n} files");
}

#[test]
fn without_comments_and_numbered_the_same() {
    let f = root().join("examples/knob/knob_parting.marcam.toml");
    let (_, job) = project_jobs(&f).remove(0);
    let mut tps =
        plan_with_mesh(&job, load_mesh(&job, f.parent().unwrap()).unwrap().as_ref()).unwrap();
    for t in &mut tps {
        let mut p = t.post.clone().unwrap_or_default();
        p.no_comments = true;
        p.line_numbers = true;
        t.post = Some(p);
    }
    check_all("knob_parting numbered", &tps);
}

/// The replay catches a file that goes somewhere the plan does not: one number changed in the
/// knob's turning program, a Y dropped, the tool change's line taken out.
#[test]
fn the_replay_finds_a_file_that_differs_from_the_plan() {
    let f = root().join("examples/knob/knob.job.json");
    let (_, job) = project_jobs(&f).remove(0);
    let tps = plan_with_mesh(&job, None).unwrap();
    let m = marcam::Machine::makera_z1();
    let (text, _, lines) = marcam::post::post_lines(&tps[0], &m);
    assert!(nc_check::check_text(&tps[0], &m, &text, &lines).is_empty());
    let cut = text
        .lines()
        .position(|l| l.starts_with("G1 X") && l.contains(" A"))
        .unwrap();
    let mut wrong: Vec<String> = text.lines().map(str::to_string).collect();
    wrong[cut] = wrong[cut].replacen(" Z", " Z1", 1);
    let p = nc_check::check_text(&tps[0], &m, &(wrong.join("\n") + "\n"), &lines);
    assert!(
        p.iter()
            .any(|p| p.line == cut + 1 && p.what.contains("planned")),
        "{p:?}"
    );
    let no_y = text.replace(" Y0.000", "");
    let p = nc_check::check_text(&tps[0], &m, &no_y, &lines);
    assert!(
        p.iter().any(|p| p.what.contains("not yet written")),
        "{p:?}"
    );
}
