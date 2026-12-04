//! (Mar's impeller-13 on the Z1, 2026-12-04: the rotary flowline program never wrote a Y word, so
//! the machine cut at whatever Y the tool length probe left it at, off the axis, while the sim had
//! it on the axis.) The machine's place is unknown when a program starts and after every tool
//! change: before the first feed move each axis it uses (X, Y, Z, and A in a program that turns
//! A) is written again. Checked on every program of the examples, the test bars and a finned hub
//! (rotary flowline, adaptive finishing round the bar), posted for the Z1 and for LinuxCNC.

use marcam::{load_mesh, plan_with_mesh, post, Job, Machine, Mesh, Toolpath};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every place in `gcode` where a feed move (G1, G2, G3) comes before an axis is written since
/// the start or the last tool change (M6): (line number, the line, the axes missing).
fn unplaced_cuts(gcode: &str) -> Vec<(usize, String, String)> {
    let words = |line: &str| -> Vec<String> {
        // (comments out)
        let mut s = String::new();
        let mut depth = 0;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                ';' if depth == 0 => break,
                _ if depth == 0 => s.push(c.to_ascii_uppercase()),
                _ => {}
            }
        }
        s.split_whitespace().map(str::to_string).collect()
    };
    let rotary = gcode
        .lines()
        .any(|l| words(l).iter().any(|w| w.starts_with('A')));
    let axes: &[char] = if rotary {
        &['X', 'Y', 'Z', 'A']
    } else {
        &['X', 'Y', 'Z']
    };
    let mut seen: Vec<char> = Vec::new();
    let mut checked = false;
    // the Z last written, and where it was when X, Y (and A) were all written
    let mut z: Option<f64> = None;
    let mut placed_at: Option<Option<f64>> = None;
    let value = |w: &[String], c: char| {
        w.iter()
            .find(|x| x.starts_with(c))
            .and_then(|x| x[1..].parse::<f64>().ok())
    };
    let mut bad = Vec::new();
    for (i, line) in gcode.lines().enumerate() {
        let w = words(line);
        if w.iter().any(|w| w == "M6" || w == "M06") {
            seen.clear();
            checked = false;
            placed_at = None;
            continue;
        }
        let feed = w
            .iter()
            .any(|w| ["G1", "G01", "G2", "G02", "G3", "G03"].contains(&w.as_str()));
        if feed && !checked {
            checked = true;
            let missing: String = axes.iter().filter(|a| !seen.contains(a)).collect();
            if !missing.is_empty() {
                bad.push((i + 1, line.to_string(), missing));
            } else if let Some(cut_z) = value(&w, 'Z') {
                // placed from above where the cut starts, not beside it at depth
                let at = placed_at.flatten();
                if at.is_none_or(|pz| pz < cut_z - 1e-6) {
                    bad.push((i + 1, line.to_string(), format!("placed at Z {at:?}")));
                }
            }
        }
        if let Some(v) = value(&w, 'Z') {
            z = Some(v);
        }
        for x in &w {
            let c = x.chars().next().unwrap();
            if axes.contains(&c) && !seen.contains(&c) {
                seen.push(c);
            }
        }
        if placed_at.is_none() && axes.iter().filter(|c| **c != 'Z').all(|c| seen.contains(c)) {
            placed_at = Some(z.filter(|_| seen.contains(&'Z')));
        }
    }
    bad
}

fn check(what: &str, tps: &[Toolpath], machines: &[(&str, Machine)]) -> usize {
    let mut n = 0;
    for tp in tps {
        for (mname, m) in machines {
            let g = post(tp, m);
            if !g.lines().any(|l| l.starts_with("G1") || l.contains(" G1 ")) {
                continue;
            }
            let bad = unplaced_cuts(&g);
            assert!(
                bad.is_empty(),
                "{what} / {} on {mname}: a cut before every axis is written: {:?}\n{}",
                tp.name,
                bad.first(),
                g.lines().take(30).collect::<Vec<_>>().join("\n")
            );
            n += 1;
        }
    }
    n
}

fn machines() -> Vec<(&'static str, Machine)> {
    vec![
        (
            "makera-z1-4axis",
            marcam::profiles::builtin_machine("makera-z1-4axis")
                .unwrap()
                .post,
        ),
        ("makera_z1", Machine::makera_z1()),
        ("linuxcnc", Machine::linuxcnc()),
    ]
}

fn project_jobs(file: &Path) -> Vec<(String, Job)> {
    let d = file.parent().unwrap().to_path_buf();
    let text = std::fs::read_to_string(file).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&text, &libs, &|s| s.load(&d).ok()).unwrap()
}

#[test]
fn the_checker_finds_the_missing_y() {
    // (the start of Mar's setup1_export4.nc)
    let old = "(setup1_export4)\nG21 G90 G94\nT3 M6\nM3 S12000\nG0 Z14.125\nG0 X-10.000 A287.471\nG1 Z9.661 F60\n";
    assert_eq!(unplaced_cuts(old).len(), 1);
    assert_eq!(unplaced_cuts(old)[0].2, "Y");
    let fixed = old.replace("X-10.000 A287.471", "X-10.000 Y0.000 A287.471");
    assert!(unplaced_cuts(&fixed).is_empty());
    // and again after the next tool change
    let two = format!("{fixed}T4 M6\nM3 S12000\nG0 Z14.125\nG1 X-9.000 Z9.000 A287.000 F600\n");
    assert!(unplaced_cuts(&two)[0].2.contains('Y'));
}

#[test]
fn every_example_program_writes_every_axis_before_its_first_cut() {
    let mut n = 0;
    let mut files = vec![root().join("examples/knob/knob.job.json")];
    for dir in [
        "examples/knob",
        "examples/plate",
        "examples/ring",
        "examples/plaque",
    ] {
        for e in std::fs::read_dir(root().join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.to_string_lossy().ends_with(".marcam.toml") {
                files.push(p);
            }
        }
    }
    files.push(root().join("tests/fixtures/dome_bar/dome_bar.marcam.toml"));
    for f in &files {
        let d = f.parent().unwrap();
        let jobs = if f.extension().is_some_and(|e| e == "json") {
            vec![(
                String::new(),
                Job::from_json(&std::fs::read_to_string(f).unwrap()).unwrap(),
            )]
        } else {
            project_jobs(f)
        };
        for (name, job) in jobs {
            let mesh = load_mesh(&job, d).unwrap();
            let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
            n += check(&format!("{} {name}", f.display()), &tps, &machines());
        }
    }
    assert!(n >= 20, "only {n} programs checked");
}

/// The finned hub (an impeller, simplified) on the 4th axis: roughed, then rotary flowline with a
/// 1 mm ball after a tool change, then adaptive finishing round the bar, each its own program
/// and all in one.
#[test]
fn rotary_flowline_and_adaptive_finishing_write_y_after_each_tool_change() {
    // (the hub from X -30 to 0, as the stock's front face is X 0)
    let mut mesh = Mesh::load(&root().join("tests/fixtures/finned_hub.stl")).unwrap();
    for t in &mut mesh.triangles {
        for p in t.iter_mut() {
            p[0] -= 30.0;
        }
    }
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["stock"] = json!({"radius": 13.0, "length": 40.0});
    let tools = v["tools"].as_array_mut().unwrap();
    tools.push(
        json!({"number": 3, "description": "1 mm ball", "kind": "ball",
        "diameter": 1.0, "flute_length": 6.0}),
    );
    tools.push(
        json!({"number": 4, "description": "3.175 ball", "kind": "ball",
        "diameter": 3.175, "flute_length": 12.0}),
    );
    let flow = json!({"type": "rotary_flowline", "tool": 3, "x_range": [-28.0, -2.0],
        "stepover_mm": 1.5, "feed": 600.0, "plunge_feed": 60.0});
    let afin = json!({"type": "rotary_adaptive_finish", "tool": 4, "x_range": [-28.0, -2.0],
        "finish": 0.3, "feed": 600.0, "plunge_feed": 60.0});
    v["programs"] = json!([
        {"name": "flow", "title": "flow", "operations": [flow.clone()]},
        {"name": "afin", "title": "afin", "operations": [afin.clone()]},
        {"name": "both", "title": "both", "operations": [flow, afin]},
    ]);
    let job = Job::from_json(&v.to_string()).unwrap();
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    assert_eq!(tps.len(), 3);
    for tp in &tps {
        let g = post(tp, &Machine::makera_z1());
        let changes = g.lines().filter(|l| l.contains("M6")).count();
        assert!(changes >= 1, "{}: no tool change", tp.name);
        assert!(
            g.lines().any(|l| l.starts_with("G0") && l.contains(" Y")),
            "{}: no Y word",
            tp.name
        );
    }
    assert_eq!(check("finned hub", &tps, &machines()), 9);
}
