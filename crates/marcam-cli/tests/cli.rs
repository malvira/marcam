//! End-to-end: run the `marcam` binary on the bundled examples.

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_marcam"));
    c.current_dir(root());
    c
}

fn out_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("marcam-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn run_knob_reproduces_goldens_and_writes_previews() {
    let out = out_dir("knob");
    let o = bin()
        .args(["run", "examples/knob/knob.job.json", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(stdout.matches("0 issue(s)").count(), 2, "{stdout}");
    for name in ["knob_1_profile", "knob_2_knurl"] {
        let ours = std::fs::read(out.join(format!("{name}.nc"))).unwrap();
        let golden = std::fs::read_to_string(root().join(format!("tests/golden/{name}.nc")))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(
            ours,
            golden.as_bytes(),
            "{name} differs from the cut G-code"
        );
        let png = std::fs::read(out.join(format!("{name}.png"))).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
    }
    // the written files pass `marcam verify` on their own
    let o = bin()
        .arg("verify")
        .arg(out.join("knob_2_knurl.nc"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn run_on_linuxcnc_and_verify_detects_g93() {
    let out = out_dir("lcnc");
    let o = bin()
        .args([
            "run",
            "examples/knob/knob.job.json",
            "--machine",
            "linuxcnc",
            "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let o = bin()
        .arg("verify")
        .arg(out.join("knob_1_profile.nc"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn verify_flags_a_bad_file() {
    let out = out_dir("bad");
    let f = out.join("bad.nc");
    std::fs::write(&f, "G0 Z15.5\nG0 X0\nG1 Z5 F500\nG0 X-5\n").unwrap();
    let o = bin().arg("verify").arg(&f).output().unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success());
    assert!(stdout.contains("2 issue(s)"), "{stdout}");
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn mesh_info() {
    let o = bin()
        .args(["mesh-info", "examples/knob/knob.stl"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("10080 triangles"), "{stdout}");
    assert!(
        stdout.contains("largest radius about X: 10.000"),
        "{stdout}"
    );
    // part generation is a fixture tool, not a marcam command
    let o = bin()
        .args(["revolve", "examples/knob/knob.job.json", "x.stl"])
        .output()
        .unwrap();
    assert!(!o.status.success());
}

#[test]
fn bad_job_is_reported() {
    let out = out_dir("badjob");
    let f = out.join("job.json");
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json"))
        .unwrap()
        .replace("\"tool\": 2", "\"tool\": 5");
    std::fs::write(&f, text).unwrap();
    let o = bin()
        .arg("run")
        .arg(&f)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("T5"));
    std::fs::remove_dir_all(&out).ok();
}

fn profiles_env(name: &str) -> (PathBuf, Command) {
    let dir = out_dir(name);
    let mut c = bin();
    c.env("MARCAM_PROFILES", &dir);
    (dir, c)
}

#[test]
fn profiles_list_import_show_export() {
    let (dir, mut c) = profiles_env("profiles");
    let o = c.args(["profiles", "list"]).output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    for id in [
        "makera-z1-4axis",
        "makera-carvera-4axis",
        "makera-carvera-air-4axis",
        "linuxcnc-4axis",
        "makera-starter",
    ] {
        assert!(s.contains(id), "{s}");
    }
    // a Fusion 360 tool library (synthetic file in Fusion's format)
    let (_, mut c) = profiles_env("profiles");
    c.env("MARCAM_PROFILES", &dir);
    let o = c
        .args([
            "profiles",
            "import",
            "tests/fixtures/fusion-tool-library.json",
            "--id",
            "fixture-tools",
        ])
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{s}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        s.contains("imported tool library fixture-tools (3 tools)"),
        "{s}"
    );
    assert!(dir.join("fixture-tools.tools.json").exists());
    let mut c = bin();
    c.env("MARCAM_PROFILES", &dir);
    let s = String::from_utf8_lossy(
        &c.args(["profiles", "show", "fixture-tools"])
            .output()
            .unwrap()
            .stdout,
    )
    .to_string();
    assert!(s.contains("\"angle\": 90.0"), "{s}");
    let mut c = bin();
    c.env("MARCAM_PROFILES", &dir);
    let exported = dir.join("z1.json");
    let o = c
        .args(["profiles", "export", "makera-z1"])
        .arg("--out")
        .arg(&exported)
        .output()
        .unwrap();
    assert!(o.status.success());
    let text = std::fs::read_to_string(&exported).unwrap();
    assert!(marcam::profiles::MachineProfile::from_json(&text).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn run_checks_machine_limits_and_uses_library_tools() {
    let (dir, mut c) = profiles_env("limits");
    // knob job on the Z1: the cut G-code asks for F5209 against a 4000 mm/min cap (warning)
    let o = c
        .args(["run", "examples/knob/knob.job.json", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{s}");
    assert!(s.contains("machine: makera-z1-4axis"), "{s}");
    assert!(s.contains("feeds reach F5209"), "{s}");
    // tools from the built-in library, machine named in the job, a spindle the Air can't do
    let job = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: serde_json::Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&job).unwrap()).unwrap();
    v["machine"] = "makera-carvera-air-4axis".into();
    v["spindle_rpm"] = 15000.into();
    v["tools"] = serde_json::json!([
        {"number": 1, "library": "makera-starter", "tool": "spiral-o-metal-3.175x12"},
        {"number": 2, "library": "makera-starter", "tool": "vbit-90-3.175"}
    ]);
    let f = dir.join("air.job.json");
    std::fs::write(&f, v.to_string()).unwrap();
    let mut c = bin();
    c.env("MARCAM_PROFILES", &dir);
    let o = c
        .arg("run")
        .arg(&f)
        .arg("--out")
        .arg(&dir)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success(), "15000 rpm must fail on the Air: {s}");
    assert!(s.contains("machine: makera-carvera-air-4axis"), "{s}");
    assert!(
        s.contains("error: spindle 15000 rpm is outside 0..13000 rpm"),
        "{s}"
    );
    let nc = std::fs::read_to_string(dir.join("knob_1_profile.nc")).unwrap();
    assert!(
        nc.contains("(T1 Spiral O Metal 3.175 x 12 mm [single flute])"),
        "{}",
        &nc[..300]
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ops_registry_and_upgrade() {
    let o = bin().args(["ops", "list"]).output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    for k in [
        "rotary_turning",
        "rotary_rough",
        "rotary_parallel",
        "helical_knurl",
        "flank_chamfer",
    ] {
        assert!(s.contains(k), "{s}");
    }
    // (the retired Rotary finish is not listed, and still answers: with Rotary parallel's defaults)
    assert!(!s.contains("rotary_finish"), "{s}");
    let o = bin()
        .args([
            "ops",
            "defaults",
            "rotary_finish",
            "examples/knob/knob.marcam.toml",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let d: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(d["type"], "rotary_parallel");
    let o = bin()
        .args(["ops", "show", "helical_knurl"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["tool_shapes"], serde_json::json!(["vbit"]));
    let o = bin()
        .args(["ops", "check", "examples/knob/knob.marcam.toml"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(String::from_utf8_lossy(&o.stdout).contains("3 operation(s) checked, 0 problem(s)"));
    let dir = out_dir("upgrade");
    let f = dir.join("p.json");
    let o = bin()
        .args(["upgrade", "examples/knob/knob.job.json", "--out"])
        .arg(&f)
        .output()
        .unwrap();
    assert!(o.status.success());
    // (written as TOML)
    let p: serde_json::Value = serde_json::from_str(
        &marcam::project_file::to_json_text(&std::fs::read_to_string(&f).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(p["schema_version"], "0.2");
    assert_eq!(
        p["setups"][0]["outputs"][1]["operations"],
        serde_json::json!(["op2", "op3"])
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_knob_cut_off_matches_its_golden_and_leaves_the_others_unchanged() {
    let out = out_dir("parting");
    let o = bin()
        .args(["run", "examples/knob/knob_parting.marcam.toml", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{s}");
    assert!(s.contains("op 4 parting"), "{s}");
    for name in ["knob_1_profile", "knob_2_knurl", "knob_3_parting"] {
        let ours = std::fs::read(out.join(format!("{name}.nc"))).unwrap();
        let golden = std::fs::read_to_string(root().join(format!("tests/golden/{name}.nc")))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(ours, golden.as_bytes(), "{name} differs from its golden");
    }
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn two_setup_project_runs_every_setup() {
    let out = out_dir("setups");
    let o = bin()
        .args(["run", "examples/knob/knob_two_setups.marcam.toml", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{s}");
    assert!(
        s.contains("== setup setup1") && s.contains("== setup setup2"),
        "{s}"
    );
    for name in ["knob_1_profile", "knob_2_knurl"] {
        let ours = std::fs::read(out.join(format!("{name}.nc"))).unwrap();
        let golden = std::fs::read_to_string(root().join(format!("tests/golden/{name}.nc")))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(ours, golden.as_bytes(), "{name}");
    }
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn faces_list_and_face_selection_in_a_project() {
    let o = bin()
        .args([
            "faces",
            "examples/knob/knob_finish.marcam.toml",
            "--model",
            "mesh",
        ])
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(
        o.status.success() && s.contains("model mesh (8 faces)"),
        "{s}"
    );
    // pick the taper (the long cone) and finish only it
    let taper = s
        .lines()
        .find(|l| l.contains(" cone ") && l.contains("-15.000..-0.800"))
        .and_then(|l| l.split_whitespace().next())
        .unwrap()
        .to_string();
    let text =
        std::fs::read_to_string(root().join("examples/knob/knob_finish.marcam.toml")).unwrap();
    let mut p: serde_json::Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    let ops = p["setups"][0]["operations"].as_array_mut().unwrap();
    ops[1]["geometry"] = serde_json::json!([{"kind": "faces", "model": "mesh", "ids": [taper]}]);
    let dir = out_dir("faces");
    std::fs::copy(root().join("examples/knob/knob.stl"), dir.join("knob.stl")).unwrap();
    let f = dir.join("p.json");
    std::fs::write(&f, p.to_string()).unwrap();
    let o = bin()
        .arg("run")
        .arg(&f)
        .arg("--out")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let nc = std::fs::read_to_string(dir.join("knob_4_finish_along.nc")).unwrap();
    let xs: Vec<f64> = nc
        .lines()
        .filter(|l| l.starts_with("G1 X"))
        .filter_map(|l| l.split_whitespace().nth(1)?.strip_prefix('X')?.parse().ok())
        .collect();
    let lo = xs.iter().cloned().fold(f64::INFINITY, f64::min);
    assert!(
        lo >= -16.588,
        "the finish should stay on the taper (+ tool radius): min X {lo}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn knurl_wizard_rebuilds_the_knob() {
    // strip the operations from the knob project, let the wizard add them back, run it
    let text = std::fs::read_to_string(root().join("examples/knob/knob.marcam.toml")).unwrap();
    let mut p: serde_json::Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    p["setups"][0]["operations"] = serde_json::json!([]);
    p["setups"][0]["outputs"] = serde_json::json!([]);
    let dir = out_dir("wizard");
    let empty = dir.join("empty.json");
    std::fs::write(&empty, p.to_string()).unwrap();
    let full = dir.join("full.json");
    let o = bin()
        .args(["wizard", "knurl"])
        .arg(&empty)
        .arg("--out")
        .arg(&full)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("added operations op1, op2, op3"));
    let o = bin()
        .arg("run")
        .arg(&full)
        .arg("--out")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    for name in ["knob_1_profile", "knob_2_knurl"] {
        let ours = std::fs::read(dir.join(format!("{name}.nc"))).unwrap();
        let golden = std::fs::read_to_string(root().join(format!("tests/golden/{name}.nc")))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(ours, golden.as_bytes(), "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ops_defaults_for_every_type_are_valid_and_plan() {
    let dir = out_dir("defaults");
    let text = std::fs::read_to_string(root().join("examples/knob/knob.marcam.toml")).unwrap();
    let mut p: serde_json::Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    for (k, kind) in [
        "rotary_turning",
        "rotary_rough",
        "rotary_parallel",
        "helical_knurl",
        "flank_chamfer",
    ]
    .iter()
    .enumerate()
    {
        let o = bin()
            .args(["ops", "defaults", kind, "examples/knob/knob.marcam.toml"])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{kind}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        let mut op: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        let id = format!("d{k}");
        op["id"] = id.clone().into();
        p["setups"][0]["operations"]
            .as_array_mut()
            .unwrap()
            .push(op);
        p["setups"][0]["outputs"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"name": format!("defaults_{kind}"), "title": kind, "operations": [id]}));
    }
    let f = dir.join("defaults.project.json");
    std::fs::write(&f, p.to_string()).unwrap();
    let o = bin().args(["ops", "check"]).arg(&f).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(String::from_utf8_lossy(&o.stdout).contains("8 operation(s) checked, 0 problem(s)"));
    let o = bin()
        .arg("run")
        .arg(&f)
        .arg("--out")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    for kind in [
        "rotary_turning",
        "rotary_rough",
        "rotary_parallel",
        "helical_knurl",
        "flank_chamfer",
    ] {
        let nc = std::fs::read_to_string(dir.join(format!("defaults_{kind}.nc"))).unwrap();
        assert!(nc.lines().count() > 50, "{kind}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn pickables_lists_the_brackets_features() {
    let o = bin()
        .args([
            "pickables",
            "tests/fixtures/picking/bracket.project.json",
            "--type",
            "drill",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        stdout.contains("5 pickable(s)") && stdout.matches("through").count() == 4,
        "{stdout}"
    );
    let o = bin()
        .args([
            "pickables",
            "tests/fixtures/picking/bracket.project.json",
            "--json",
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["pickables"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["kind"] == "pocket"));
}

#[test]
fn work_zero_lists_the_points_and_sets_one() {
    let dir = std::env::temp_dir().join(format!("marcam-wz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bracket.project.json");
    for f in ["bracket.project.json", "bracket.stl"] {
        std::fs::copy(root().join("tests/fixtures/picking").join(f), dir.join(f)).unwrap();
    }
    let run = |args: &[&str]| {
        let o = bin()
            .arg("work-zero")
            .arg(&file)
            .args(args)
            .output()
            .unwrap();
        (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr),
        )
    };
    let (ok, text) = run(&["--faces"]);
    assert!(
        ok && text.contains("stock top, centre")
            && text.contains("part bottom, X- Y- corner")
            && text.contains("hole axis, D"),
        "{text}"
    );
    let (ok, text) = run(&[
        "--set",
        "stock top, centre",
        "--offset",
        "0,0,1",
        "--wcs",
        "G55",
    ]);
    assert!(
        ok && text.contains("X30.000 Y20.000 Z1.000") && text.contains("G55"),
        "{text}"
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        v["setups"][0]["post"],
        serde_json::json!({"work_offset": "G55", "zero": {"on": "stock", "at": ["mid", "mid", "max"]}, "origin": [0.0, 0.0, 1.0]})
    );
    let (ok, text) = run(&["--set", "nowhere"]);
    assert!(!ok && text.contains("no point"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_old_command_name_still_works() {
    // `4cam` (the name before the rename) runs marcam with the same arguments
    let o = Command::new(env!("CARGO_BIN_EXE_4cam"))
        .current_dir(root())
        .args(["verify", "tests/golden/knob_2_knurl.nc"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && stdout.contains("0 issue(s)"),
        "{stdout}"
    );
}

/// `replace-model`: an operation's picked pocket is gone from the new part (error, exit 1,
/// written in the project, left out of the G-code), and found again on the old one.
#[test]
fn replace_model_puts_operations_whose_features_are_gone_in_error() {
    let dir = out_dir("replace");
    let fx = root().join("tests/fixtures/picking");
    for f in ["oval_grip.stl", "bracket.stl"] {
        std::fs::copy(fx.join(f), dir.join(f)).unwrap();
    }
    let mut p: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fx.join("oval_grip.project.json")).unwrap())
            .unwrap();
    let project = dir.join("grip.project.json");
    std::fs::write(&project, p.to_string()).unwrap();
    // the oval pocket's signature, as picking keeps it
    let o = bin()
        .args(["pickables", "--json", "--type", "pocket"])
        .arg(&project)
        .output()
        .unwrap();
    let list: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let pocket = list["pickables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "pocket")
        .unwrap()
        .clone();
    p["setups"][0]["operations"] = serde_json::json!([
        {"id": "op1", "type": "pocket", "tool": 2, "rect": [1.0, 1.0, 5.0, 5.0], "depth": 1.0, "step_down": 0.5, "stepover": 0.5,
         "feed": 800.0, "plunge_feed": 200.0, "picks": [pocket["signature"]]}]);
    p["setups"][0]["outputs"] =
        serde_json::json!([{"name": "grip", "title": "grip", "operations": ["op1"]}]);
    std::fs::write(&project, p.to_string()).unwrap();
    let o = bin()
        .arg("replace-model")
        .arg(&project)
        .args(["part"])
        .arg(dir.join("bracket.stl"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert_eq!(
        o.status.code(),
        Some(1),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        stdout.contains("vise/op1: ERROR Pocket 20.00 x 14.00") && stdout.contains("1 in error"),
        "{stdout}"
    );
    let q: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&project).unwrap()).unwrap();
    assert_eq!(q["models"][0]["file"], "bracket.stl");
    assert!(q["setups"][0]["operations"][0]["error"].is_string());
    // back to the grip: found again, the pocket now follows the oval
    let o = bin()
        .arg("replace-model")
        .arg(&project)
        .args(["part"])
        .arg(dir.join("oval_grip.stl"))
        .arg("--json")
        .output()
        .unwrap();
    let r: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(
        o.status.success() && r["operations"][0]["ok"] == true,
        "{r}"
    );
    let q: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&project).unwrap()).unwrap();
    let op = &q["setups"][0]["operations"][0];
    assert!(
        op.get("error").is_none() && op["paths"].is_array() && op.get("rect").is_none(),
        "{op}"
    );
}

#[test]
fn simulate_and_left3d_take_a_block_in_a_vise() {
    // (the marcam skill's trial, 12-07: both said "the machining simulation doesn't handle
    // 3-axis (box stock) setups yet" and exited 2; the web app simulates the block)
    let out = out_dir("vise-sim");
    let o = bin()
        .args(["simulate", "examples/plate/plate.marcam.toml", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{stdout}{stderr}");
    for name in ["plate_1_flat", "plate_2_dome"] {
        assert!(
            stdout.contains(&format!("{name}: ")) && stdout.contains("0 rapid(s) through stock"),
            "{stdout}"
        );
        let png = std::fs::read(out.join(format!("{name}_stock.png"))).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
    }
    // the dome finished: no gouge, and the block's numbers are the engine's, as the web app's
    assert!(stdout.contains("(0 cells over 0.02 mm)"), "{stdout}");
    let o = bin()
        .args(["left3d", "examples/plate/plate.marcam.toml"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert_ne!(
        o.status.code(),
        Some(2),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        stdout.contains("the block after the last program")
            && stdout.contains("below the part: deepest 0.0"),
        "{stdout}"
    );
    // (--json says where the deepest cell below the part is: X, Y, or null with none)
    let o = bin()
        .args(["left3d", "examples/plate/plate.marcam.toml", "--json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let at = &v["gouge_at"];
    assert!(
        v["kind"] == "block"
            && (at.is_null() && v["max_gouge"] == 0.0
                || at.as_array().is_some_and(|a| a.len() == 2
                    && a.iter()
                        .all(|c| c.as_f64().is_some_and(|c| (0.0..=100.0).contains(&c))))),
        "{v}"
    );
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn run_checks_the_jaws_and_the_simulated_block_on_a_vise() {
    // (the marcam skill's trial, 12-07: the web app warned "contour (#5) cuts into the vise
    // jaws"; `marcam run` wrote the G-code and said nothing)
    let out = out_dir("vise-run");
    std::fs::create_dir_all(&out).unwrap();
    let plate = root().join("examples/plate");
    std::fs::copy(plate.join("dome.stl"), out.join("dome.stl")).unwrap();
    let text = std::fs::read_to_string(plate.join("plate.marcam.toml")).unwrap();
    // gripped 8.5 of the block's 10 mm: the outline runs 1 mm past the Y faces down to Z-2.5
    let high = text.replace("kind = \"vise\"\n", "kind = \"vise\"\njaws = 8.5\n");
    assert_ne!(high, text, "the plate's holding moved");
    std::fs::write(out.join("plate.marcam.toml"), high).unwrap();
    let o = bin()
        .arg("run")
        .arg(out.join("plate.marcam.toml"))
        .arg("--out")
        .arg(out.join("nc"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "{stdout}{stderr}");
    assert!(
        stdout.lines().any(|l| l.contains("JAWS:")
            && l.contains("contour")
            && l.contains("cuts into the vise jaws")),
        "{stdout}"
    );
    // the plate as it is: the jaws are clear and the dome's finish leaves no gouge
    let o = bin()
        .args(["run", "examples/plate/plate.marcam.toml", "--out"])
        .arg(out.join("nc0"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        !stdout.contains("JAWS:") && !stdout.contains("GOUGE:"),
        "{stdout}"
    );
    assert!(
        stdout.contains("gouge check (the simulated block"),
        "{stdout}"
    );
    std::fs::remove_dir_all(&out).ok();
}

/// An STL of `tris`.
fn stl(tris: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut b = vec![b' '; 80];
    b.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        b.extend([0u8; 12]);
        t.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
        b.extend([0u8; 2]);
    }
    b
}

/// A prism along X from `x0` to `x1` of the closed outline `yz` (counter-clockwise from +X).
fn prism(x0: f32, x1: f32, yz: &[[f32; 2]]) -> Vec<u8> {
    let (c0, c1) = ([x0, 0.0, 0.0], [x1, 0.0, 0.0]);
    let mut tris = Vec::new();
    for k in 0..yz.len() {
        let ([y0, z0], [y1, z1]) = (yz[k], yz[(k + 1) % yz.len()]);
        let (a, b, c, d) = ([x0, y0, z0], [x1, y0, z0], [x1, y1, z1], [x0, y1, z1]);
        tris.extend([[a, b, c], [a, c, d], [c0, d, a], [c1, b, c]]);
    }
    stl(&tris)
}

/// A box's 12 triangles, wound outward.
fn cuboid(lo: [f32; 3], hi: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
    let p = |k: usize| {
        [
            if k & 1 == 0 { lo[0] } else { hi[0] },
            if k & 2 == 0 { lo[1] } else { hi[1] },
            if k & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    // (each face's corners counter-clockwise seen from outside)
    [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|f| [[p(f[0]), p(f[1]), p(f[2])], [p(f[0]), p(f[2]), p(f[3])]])
    .collect()
}

/// The numbers `simulate` printed after "<name>: ... tool positions, " for its cells cut.
fn cells_cut(stdout: &str) -> Vec<u64> {
    stdout
        .lines()
        .filter_map(|l| {
            l.split("tool positions, ")
                .nth(1)?
                .split(' ')
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

#[test]
fn simulate_starts_from_a_stock_from_a_file() {
    // (Mar, 2026-12-10: a 4th-axis project whose stock is a mesh file, a fixture plate and its
    // blank: plan read it, simulate did not, "its stock's file ... is not given")
    let run = |project: &std::path::Path, out: &std::path::Path| {
        let o = bin()
            .args(["simulate", "--sim-res", "coarse", "--out"])
            .arg(out)
            .arg(project)
            .output()
            .unwrap();
        let s = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(
            o.status.success(),
            "{s}{}",
            String::from_utf8_lossy(&o.stderr)
        );
        s
    };
    // on the 4th axis: the knob's bar as a file, flattened on top (Z 9 instead of 12.5)
    let dir = out_dir("file-stock-bar");
    let yz: Vec<[f32; 2]> = (0..96)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 96.0;
            [12.5 * a.sin(), (12.5 * a.cos()).min(9.0)]
        })
        .collect();
    std::fs::write(dir.join("blank.stl"), prism(-30.0, 0.0, &yz)).unwrap();
    let knob = std::fs::read_to_string(root().join("examples/knob/knob_indexed.marcam.toml"))
        .unwrap()
        .replace(
            "shape = \"cylinder\"\nradius = 12.5\nlength = 100.0",
            "shape = \"file\"\nfile = \"blank.stl\"",
        );
    assert!(knob.contains("file = \"blank.stl\""));
    std::fs::write(dir.join("knob.marcam.toml"), knob).unwrap();
    let file = cells_cut(&run(&dir.join("knob.marcam.toml"), &dir.join("out")));
    let bar = cells_cut(&run(
        &root().join("examples/knob/knob_indexed.marcam.toml"),
        &dir.join("out-bar"),
    ));
    // (the profile turned out of less: the flat already gone)
    assert_eq!(file.len(), 3, "{file:?}");
    assert!(
        file[0] > 0 && file[0] < bar[0],
        "{file:?} vs the bar's {bar:?}"
    );
    // in a vise: the plate's block as a file, 1 mm taller (more faced off)
    let dir = out_dir("file-stock-block");
    std::fs::copy(root().join("examples/plate/dome.stl"), dir.join("dome.stl")).unwrap();
    let block = [[0.0, -10.0], [40.0, -10.0], [40.0, 1.0], [0.0, 1.0]];
    std::fs::write(dir.join("blank.stl"), prism(0.0, 60.0, &block)).unwrap();
    let plate = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml"))
        .unwrap()
        .replace(
            "shape = \"box\"\nmin = [0.0, 0.0, -10.0]\nmax = [60.0, 40.0, 0.0]",
            "shape = \"file\"\nfile = \"blank.stl\"",
        );
    assert!(plate.contains("file = \"blank.stl\""));
    std::fs::write(dir.join("plate.marcam.toml"), plate).unwrap();
    let file = cells_cut(&run(&dir.join("plate.marcam.toml"), &dir.join("out")));
    let boxed = cells_cut(&run(
        &root().join("examples/plate/plate.marcam.toml"),
        &dir.join("out-box"),
    ));
    assert_eq!(file.len(), 2, "{file:?}");
    assert!(file[0] > boxed[0], "{file:?} vs the box's {boxed:?}");
}

#[test]
fn convert_bundle_keeps_a_stock_from_a_file() {
    // (Mar, 2026-12-10: `convert --bundle` wrote the part's file only; the bundle opened in the
    // web app without its stock, a fixture plate and its blank, until it was added by hand)
    let dir = out_dir("bundle-stock");
    std::fs::copy(root().join("examples/plate/dome.stl"), dir.join("dome.stl")).unwrap();
    let block = [[0.0, -10.0], [40.0, -10.0], [40.0, 1.0], [0.0, 1.0]];
    let blank = prism(0.0, 60.0, &block);
    std::fs::write(dir.join("blank.stl"), &blank).unwrap();
    let plate = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml"))
        .unwrap()
        .replace(
            "shape = \"box\"\nmin = [0.0, 0.0, -10.0]\nmax = [60.0, 40.0, 0.0]",
            "shape = \"file\"\nfile = \"blank.stl\"",
        );
    assert!(plate.contains("file = \"blank.stl\""));
    std::fs::write(dir.join("plate.marcam.toml"), plate).unwrap();
    let bundle = dir.join("plate.marcam");
    let o = bin()
        .arg("convert")
        .arg(dir.join("plate.marcam.toml"))
        .arg("--bundle")
        .arg(&bundle)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let (_, files) = marcam::project_file::read_bundle(&std::fs::read(&bundle).unwrap()).unwrap();
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["dome.stl", "blank.stl"]);
    assert_eq!(files[1].1, blank);
    // and the bundle alone, away from the files: simulated from that stock
    let alone = out_dir("bundle-stock-alone").join("plate.marcam");
    std::fs::copy(&bundle, &alone).unwrap();
    let o = bin()
        .args(["simulate", "--sim-res", "coarse", "--out"])
        .arg(alone.parent().unwrap().join("out"))
        .arg(&alone)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// A 4th-axis project: a bar of radius 12 from X-40 to X0, a 6 mm flat, and `gcode` as a
/// custom toolpath on it.
fn bar_with(gcode: &str) -> String {
    serde_json::json!({
        "schema_version": "0.2", "name": "rapids",
        "models": [{"id": "bar", "kind": "profile", "points": [[-40.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "description": "flat 6", "kind": "flat", "diameter": 6.0, "flute_length": 22.0}],
        "setups": [{"id": "s", "name": "s", "machine": "makera-z1-4axis", "clearance": 3.0,
                    "stock": {"shape": "cylinder", "length": 40.0, "radius": 12.0},
                    "part": ["bar"], "spindle_rpm": 12000,
                    "operations": [{"id": "op1", "type": "custom", "tool": 1, "gcode": gcode,
                                    "feed": 300.0, "plunge_feed": 60.0}],
                    "outputs": [{"name": "rapids", "title": "rapids", "operations": ["op1"]}]}]
    })
    .to_string()
}

#[test]
fn run_finds_a_rapid_whose_cutter_side_goes_through_the_stock() {
    // (the toolpath survey, item 26f: a G0 descent with a 6 mm flat's side 0.28 mm into the
    // stock, red in the app's simulation, passed by `run` with 0 issues) the same descent past
    // the bar's front face: its side 0.28 mm into the bar, then 0.1 mm clear of it
    let out = out_dir("rapids");
    let run = |name: &str, x: f64| {
        let gcode = format!(
            "G21 G90 G94\nT1 M6\nM3 S12000\nG0 Z30\nG0 X{x} A0\nG0 Z5\nG0 Z30\nG1 Z31 F300\nM5\nM30\n"
        );
        let p = out.join(format!("{name}.json"));
        std::fs::write(&p, bar_with(&gcode)).unwrap();
        let o = bin()
            .arg("run")
            .arg(&p)
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    };
    let (ok, s) = run("through", 2.72);
    assert!(!ok, "{s}");
    assert!(
        s.contains("RAPIDS THROUGH THE STOCK: 1 (G-code line 13)"),
        "{s}"
    );
    let (ok, s) = run("clear", 3.1);
    assert!(ok, "{s}");
    assert!(s.contains("rapid check: none through the stock"), "{s}");
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn run_simulate_and_toolpath_check_the_operations() {
    // (2026-12-12: a pocket's stepover of 2, twice the tool's width, planned without a word;
    // `ops check` refused it, `run` never asked)
    let out = out_dir("opcheck");
    std::fs::create_dir_all(&out).unwrap();
    let plate = root().join("examples/plate");
    std::fs::copy(plate.join("dome.stl"), out.join("dome.stl")).unwrap();
    let text = std::fs::read_to_string(plate.join("plate.marcam.toml")).unwrap();
    let at = text.find("type = \"pocket\"").unwrap();
    let (head, tail) = text.split_at(at);
    let bad = format!(
        "{head}{}",
        tail.replacen("stepover = 0.5", "stepover = 2.0", 1)
    );
    assert_ne!(bad, text);
    let project = out.join("plate.marcam.toml");
    std::fs::write(&project, bad).unwrap();
    let o = bin()
        .args(["run"])
        .arg(&project)
        .arg("--out")
        .arg(out.join("nc"))
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success(), "{s}");
    assert!(
        s.contains("operation check:") && s.contains("stepover = 2 is outside"),
        "{s}"
    );
    for cmd in ["simulate", "toolpath"] {
        let mut c = bin();
        c.arg(cmd).arg(&project);
        if cmd == "simulate" {
            c.arg("--out").arg(out.join("sim"));
        }
        let o = c.output().unwrap();
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(
            e.contains("warning: operation check:") && e.contains("stepover = 2 is outside"),
            "{cmd}: {e}"
        );
    }
    // (as written: none)
    let o = bin()
        .args(["toolpath", "examples/plate/plate.marcam.toml"])
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&o.stderr).contains("operation check"));
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn left3d_measures_a_flat_part_on_a_fixture_in_its_own_frame() {
    // (Mar, 2026-12-10: "on the 4th axis, the material-left check measures all the way around
    // the bar. For a flat panel on a fixture, its numbers are meaningless": his dovetailed side
    // on its saddle read 43.5 mm left, the air round it counted as a bar's stock)
    let dir = out_dir("left3d-part-frame");
    // the panel, 6 thick above the axis; its blank 3 mm thicker, on a block of a fixture
    std::fs::write(
        dir.join("panel.stl"),
        stl(&cuboid([-60.0, -20.0, 6.0], [-10.0, 20.0, 12.0])),
    )
    .unwrap();
    let mut stock = cuboid([-60.0, -20.0, 6.0], [-10.0, 20.0, 15.0]);
    stock.extend(cuboid([-62.0, -12.0, -6.0], [-8.0, 12.0, 6.0]));
    std::fs::write(dir.join("stock.stl"), stl(&stock)).unwrap();
    let project = |floor: f64| {
        format!(
            r#"schema_version = "0.2"
name = "a panel on a fixture"

[[models]]
id = "part"
name = "panel.stl"
kind = "mesh"
file = "panel.stl"
axis = "x"

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-3.175x25"

[[setups]]
id = "s1"
name = "the panel at A0"
kind = "indexed"
machine = "makera-z1-4axis"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000

[setups.stock]
shape = "file"
file = "stock.stl"
min = [-62.0, -20.0, -6.0]
max = [-8.0, 20.0, 15.0]

[setups.holding]
kind = "rotary_chuck"
chuck = 20.0

[[setups.operations]]
id = "top"
name = "face the panel's top"
type = "raster3d"
tool = 1
indexes = [0.0]
x_range = [-62.0, -8.0]
y_range = [-22.0, 22.0]
pattern = "zigzag"
stepover = 0.5
sample = 0.32
step_down = 2.0
floor = {floor}
leave_z = 0.0
leave_xy = 0.0
feed = 1200.0
plunge_feed = 360.0

[[setups.outputs]]
name = "panel"
title = "panel"
operations = ["top"]
"#
        )
    };
    let run = |floor: f64| {
        let p = dir.join(format!("panel_{floor}.marcam.toml"));
        std::fs::write(&p, project(floor)).unwrap();
        let o = bin()
            .args(["left3d", "--h", "0.2", "--json"])
            .arg(&p)
            .output()
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap_or_else(|e| {
            panic!(
                "{e}: {}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
        })
    };
    // faced to the part's top: nothing left on it, the fixture and the bar round it not counted
    let done = run(12.0);
    let most = done["max_left"].as_f64().unwrap();
    assert!(done["part_frame"] == true && most < 0.05, "{done}");
    // a floor left 0.3 mm over the top (planted): said, over the whole top
    let high = run(12.3);
    let most = high["max_left"].as_f64().unwrap();
    let over = high["over"][2].as_u64().unwrap();
    let z = high["max_xyz"][2].as_f64().unwrap();
    assert!(
        (0.25..0.36).contains(&most) && over > 1000 && (12.2..12.4).contains(&z),
        "{high}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// (`ops check` flagged what the engine reads: picked "faces" on 3D raster finishing, rotary
/// finishing and rotary flowline, "flat_levels" on 3D roughing, rotary finishing's pattern
/// "line"; the page showed them in red) projects that use them check clean.
#[test]
fn ops_check_takes_what_the_engine_reads() {
    for f in [
        "tests/fixtures/coast/coast_before_after.marcam",
        "tests/fixtures/flats/flats_before_after.marcam",
        "tests/fixtures/leaning_fins/coverage_before_after.marcam",
        "tests/fixtures/picked_contact/contact_before_after.marcam",
        "tests/fixtures/twisted_blades/field_passes_before_after.marcam",
    ] {
        let o = bin().args(["ops", "check", f]).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success() && out.contains(" 0 problem(s)"),
            "{f}: {out}"
        );
    }
}

/// `marcam coverage` on the plate example's dome (a ball raster over a curved top, 0.3 mm
/// stepover): the top is finished within tolerance, the underside the vise holds
/// is all uncut, the dome's raster is told its own surface and its passes' spacing, and the
/// text report says the same as --json.
#[test]
fn coverage_reports_the_plate_examples_dome() {
    let o = bin()
        .args(["coverage", "examples/plate/plate.marcam.toml", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let f = |x: &serde_json::Value| x.as_f64().unwrap();
    let class = |name: &str| {
        v["classes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["class"] == name)
            .unwrap()
            .clone()
    };
    // (the dome's mesh: 276 mm2, a site each 0.25 mm2)
    assert!((f(&v["area"]) - 276.4).abs() < 1.0, "{}", v["area"]);
    assert_eq!(v["rotary"], false);
    assert_eq!(v["ball_radius"], 1.5875);
    let (top, under) = (class("top"), class("under"));
    assert!(f(&top["area"]) > 60.0, "{top}");
    assert!(f(&top["left"]["max"]) < 0.02, "{top}");
    assert_eq!(f(&top["over_tolerance"]), 0.0, "{top}");
    assert_eq!(f(&top["uncut"]), 0.0, "{top}");
    assert!(f(&top["scallop"]["p95"]) < 0.02, "{top}");
    assert_eq!(f(&under["uncut"]), f(&under["area"]), "{under}");
    // (gouges are not measured: the report says where they are)
    assert!(v["whole"].get("gouge").is_none(), "{}", v["whole"]);
    assert!(v.get("worst_gouge").is_none());
    assert_eq!(v["notes"].as_array().unwrap().len(), 1, "{}", v["notes"]);
    assert!(v["notes"][0].as_str().unwrap().contains("gouge check"));
    // (the underside is all at the rays' start: the mean is a lower bound, and says so)
    assert_eq!(v["whole"]["left"]["mean_is_lower_bound"], true);
    assert_eq!(top["left"]["mean_is_lower_bound"], false);
    assert_eq!(v["whole"]["scallop"]["mean_is_lower_bound"], false);
    assert!(v.get("unnamed").is_none(), "{}", v["unnamed"]);
    let ops = v["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 6);
    // (the flat tool's operations cut the block round the dome, none of the part's surface)
    for op in &ops[..5] {
        assert_eq!(op["cut"], true, "{op}");
        assert_eq!(f(&op["last_cut"]["area"]), 0.0, "{op}");
        assert!(op["pass_spacing"].is_null(), "{op}");
    }
    let dome = &ops[5];
    assert_eq!(dome["kind"], "raster3d");
    // (the sixth planned is the project's fifth: the plan follows the programs)
    assert_eq!(dome["id"], "op5");
    assert_eq!(dome["name"], "Dome");
    assert_eq!(dome["after"]["on"], "part");
    assert!(f(&dome["last_cut"]["area"]) > 140.0, "{dome}");
    // (passes 0.3 mm apart in Y: the ball's centres that far apart on the crown, further on
    // the slopes)
    // (a raster has regular passes only: they are all of them)
    assert_eq!(
        dome["pass_spacing"]["regular"], dome["pass_spacing"]["all"],
        "{dome}"
    );
    assert!(dome["pass_spacing"]["pencil"].is_null(), "{dome}");
    assert!(dome["pass_spacing"]["edge_wrap"].is_null(), "{dome}");
    let sp = &dome["pass_spacing"]["all"]["spread"];
    assert!((f(&sp["p5"]) - 0.3).abs() < 0.005, "{sp}");
    assert!(f(&sp["p50"]) > 0.3 && f(&sp["p50"]) < 0.35, "{sp}");
    let o = bin()
        .args(["coverage", "examples/plate/plate.marcam.toml"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{text}");
    for want in [
        "coverage of setup vise1: 1105 sites 0.5 mm apart",
        "whole part, after every operation",
        "by the way the faces look",
        "op 6 [op5, \"Dome\"] raster3d (T3, ball radius 1.5875 mm), program plate_2_dome",
        "pass spacing, regular passes (ball centres): p5 0.300",
        "pass spacing, all passes (ball centres): p5 0.300",
        "gouges: not measured here",
        // (the underside is at the rays' start: the whole part's mean is that or more)
        "material left   max >=0.500, p95 >=0.500, p50 0.027, mean >=0.2",
    ] {
        assert!(text.contains(want), "{want:?} not in:\n{text}");
    }
    assert!(!text.contains("not named"), "{text}");
}

/// `marcam coverage` refuses what it cannot measure, before it plans and with the reason: an
/// image relief's open mesh (it would be measured inside out), a spacing and a step too fine.
#[test]
fn coverage_refuses_an_open_mesh_and_too_fine_a_spacing() {
    for (args, want) in [
        (
            vec!["examples/plaque/plaque.marcam.toml"],
            "not a closed solid",
        ),
        (
            vec!["examples/plate/plate.marcam.toml", "--spacing", "0.001"],
            "the finest spacing for this part is 0.0118 mm",
        ),
        (
            vec!["examples/plate/plate.marcam.toml", "--step", "1e-9"],
            "the finest step at this spacing and window is",
        ),
        (
            vec!["examples/plate/plate.marcam.toml", "--spacing", "inf"],
            "--spacing: inf (a number of mm over 0)",
        ),
    ] {
        let o = bin().arg("coverage").args(&args).output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
}

/// The ring example's engraving and V-carve are cuts below the model's surface: the report
/// reads them as 0 left (cut away), gives no depth for them and points to the gouge checks.
#[test]
fn coverage_leaves_gouges_to_the_gouge_checks() {
    let o = bin()
        .args(["coverage", "examples/ring/ring.marcam.toml"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{text}");
    assert!(!text.contains("deepest gouges"), "{text}");
    assert!(!text.contains("gouged"), "{text}");
    assert!(
        text.contains("gouges: not measured here") && text.contains("`marcam simulate`"),
        "{text}"
    );
    assert!(
        text.contains("op 3 [op3, \"Diamond band\"] vcarve"),
        "{text}"
    );
}
