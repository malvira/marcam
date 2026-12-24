//! `nc_sanity.rs` on the 4th-axis finishing parts (the full suite): the dome bar (roughing,
//! adaptive finishing round the bar) and a finned hub (rotary flowline with a 1 mm ball, its blade
//! sides off the axis in Y, adaptive finishing), each file and each operation exported by itself.

use crate::nc_check;

use marcam::{load_mesh, plan_with_mesh, Job, Mesh};
use nc_check::{check_all, project_jobs, root};
use serde_json::{json, Value};

#[test]
fn the_dome_bar_files_run_as_planned() {
    let f = root().join("tests/fixtures/dome_bar/dome_bar.marcam.toml");
    for (name, job) in project_jobs(&f) {
        let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
        let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
        check_all(&format!("dome bar {name}"), &tps);
    }
}

#[test]
fn the_finned_hub_files_run_as_planned() {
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
    let sides = json!({"type": "rotary_flowline", "tool": 3, "x_range": [-28.0, -2.0],
        "stepover_mm": 1.5, "feed": 600.0, "plunge_feed": 60.0, "sides": "both", "y_offset": 1.0});
    let afin = json!({"type": "rotary_adaptive_finish", "tool": 4, "x_range": [-28.0, -2.0],
        "finish": 0.3, "feed": 600.0, "plunge_feed": 60.0});
    v["programs"] = json!([
        {"name": "all", "title": "all", "operations": [flow, sides, afin]},
    ]);
    let job = Job::from_json(&v.to_string()).unwrap();
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    check_all("finned hub", &tps);
}

/// Mar's own projects (the `fixtures-local` folder beside the checkout, or MARCAM_FIXTURES_LOCAL;
/// not in the repository: skipped without them), impeller-13 among them, whose flowline file had
/// no Y word: every .marcam bundle there, each file and each operation exported by itself.
#[test]
fn mars_projects_files_run_as_planned() {
    let local = std::env::var("MARCAM_FIXTURES_LOCAL")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| root().join("../fixtures-local"));
    let Ok(dir) = std::fs::read_dir(&local) else {
        eprintln!("no {}: skipped", local.display());
        return;
    };
    let mut bundles: Vec<_> = dir
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "marcam"))
        .collect();
    bundles.sort();
    for b in &bundles {
        let (toml, files) = marcam::project_file::read_bundle(&std::fs::read(b).unwrap()).unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "marcam-nc-{}-{}",
            std::process::id(),
            b.file_stem().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        for (name, bytes) in &files {
            std::fs::write(tmp.join(name), bytes).unwrap();
        }
        std::fs::write(tmp.join("project.marcam.toml"), &toml).unwrap();
        for (name, job) in project_jobs(&tmp.join("project.marcam.toml")) {
            let mesh = load_mesh(&job, &tmp).unwrap();
            let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
            let n = check_all(&format!("{} {name}", b.display()), &tps);
            eprintln!("{} {name}: {n} files", b.display());
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
