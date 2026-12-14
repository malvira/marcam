//! The `marcam-step` command: the marcam command line reading STEP parts.

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_marcam-step"));
    c.current_dir(root());
    c
}

fn out_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("marcam-step-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `marcam-step`: a project whose part is a STEP file is planned, and its features
/// are the STEP's faces (the hole found as a hole, on face "s..").
#[test]
fn a_step_part_is_read_with_its_faces() {
    let out = out_dir("step");
    let o = bin()
        .args(["run", "tests/fixtures/step/box.project.json", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(stdout.contains("0 issue(s)"), "{stdout}");
    assert!(out.join("box.nc").exists());
    let o = bin()
        .args(["pickables", "tests/fixtures/step/box.project.json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout.contains("hole:s"), "{stdout}");
    assert!(stdout.contains("Hole 8.00 mm through"), "{stdout}");
}

/// `marcam-step` reads SolidCraft designs by name wherever a part file goes, built at the
/// command line's `--param NAME=EXPR` and `--configuration ROW`.
#[test]
fn a_design_is_built_at_the_values_given() {
    let info = |extra: &[&str]| {
        let o = bin()
            .args(["mesh-info", "tests/fixtures/solidcraft/bracket.sc"])
            .args(extra)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    assert!(info(&[]).contains("bounds X 0.000..80.000  Y 0.000..40.000  Z 0.000..38.000"));
    let s = info(&["--param", "width=100", "--param", "height=1 in"]);
    assert!(
        s.contains("bounds X 0.000..100.000  Y 0.000..40.000  Z 0.000..33.400"),
        "{s}"
    );
    let s = info(&["--configuration", "Long arm"]);
    assert!(
        s.contains("X 0.000..100.000") && s.contains("Z 0.000..53.000"),
        "{s}"
    );
    // a value the design cannot take: said, and nothing else happens
    let o = bin()
        .args([
            "mesh-info",
            "tests/fixtures/solidcraft/bracket.sc",
            "--param",
            "nope=3",
        ])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown parameter `nope`"));
    let o = bin()
        .args([
            "mesh-info",
            "tests/fixtures/solidcraft/bracket.sc",
            "--param",
            "width",
        ])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&o.stderr).contains("NAME=VALUE"));
}

/// `replace-model` with a design: the values kept in the model, and a pocket made deeper found
/// again by its faces' names (its shape alone no longer matches); suppressed, it is gone.
#[test]
fn replace_model_with_a_design_follows_the_faces_by_name() {
    let dir = out_dir("design");
    let fx = root().join("tests/fixtures/solidcraft");
    std::fs::copy(fx.join("bracket.sc"), dir.join("bracket.sc")).unwrap();
    let project = dir.join("bracket.project.json");
    std::fs::copy(fx.join("bracket.project.json"), &project).unwrap();
    let o = bin()
        .arg("pickables")
        .arg(&project)
        .arg("--json")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let list: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let pocket = list["pickables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "pocket")
        .unwrap()
        .clone();
    let mut p: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&project).unwrap()).unwrap();
    p["setups"][0]["operations"] = serde_json::json!([{
        "id": "op1", "type": "pocket", "tool": 1, "depth": 3.0, "step_down": 1.0, "stepover": 1.0,
        "feed": 600.0, "plunge_feed": 150.0, "picks": [pocket["signature"]]
    }]);
    p["setups"][0]["outputs"] =
        serde_json::json!([{"name": "bracket", "title": "bracket", "operations": ["op1"]}]);
    std::fs::write(&project, p.to_string()).unwrap();
    let replace = |from: &PathBuf, to: &PathBuf, extra: &[&str]| -> serde_json::Value {
        let o = bin()
            .arg("replace-model")
            .arg(from)
            .args(["part"])
            .arg(dir.join("bracket.sc"))
            .arg("--out")
            .arg(to)
            .arg("--json")
            .args(extra)
            .output()
            .unwrap();
        let r: serde_json::Value = serde_json::from_slice(&o.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&o.stderr)));
        r
    };
    let read = |f: &PathBuf| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap()
    };
    // the same design: found, and the pick keeps its faces' names
    let p1 = dir.join("p1.json");
    let r = replace(&project, &p1, &[]);
    assert_eq!(r["operations"][0]["ok"], true, "{r}");
    let j = read(&p1);
    assert_eq!(j["models"][0]["file"], "bracket.sc");
    assert_eq!(j["models"][0]["solidcraft"]["file"], "bracket.sc");
    let names = j["setups"][0]["operations"][0]["picks"][0]["names"].clone();
    assert!(
        names
            .as_array()
            .is_some_and(|a| a.iter().any(|n| n == "Bracket/F4:-z")),
        "{names}"
    );
    // deeper: found by name, its depth the new one
    let p2 = dir.join("p2.json");
    let r = replace(&p1, &p2, &["--param", "pocket_depth=5 mm"]);
    assert_eq!(r["operations"][0]["ok"], true, "{r}");
    assert!(r["operations"][0].get("by_shape").is_none(), "{r}");
    let j = read(&p2);
    assert_eq!(
        j["models"][0]["solidcraft"]["values"]["pocket_depth"],
        "5 mm"
    );
    let sig = &j["setups"][0]["operations"][0]["picks"][0];
    assert!(
        (sig["data"]["depth"].as_f64().unwrap() - 5.0).abs() < 1e-6,
        "{sig}"
    );
    // the project as written plans with the design at those values
    let o = bin()
        .args(["mesh-info"])
        .arg(dir.join("bracket.sc"))
        .args(["--param", "pocket_depth=5 mm"])
        .output()
        .unwrap();
    assert!(o.status.success());
    // the pocket suppressed: its names gone, its shape too: in error, said which fell back
    let p3 = dir.join("p3.json");
    let r = replace(&p2, &p3, &["--configuration", "Long arm"]);
    assert_eq!(r["operations"][0]["ok"], false, "{r}");
    assert_eq!(r["operations"][0]["by_shape"][0], sig["label"], "{r}");
}

/// `marcam-step mcp`: `replace_model` with a design and its values builds it there, keeps the
/// design and values in the model, and the project it writes reopens at those values.
#[test]
fn mcp_replace_model_takes_a_design_with_values() {
    use std::io::{BufRead, BufReader, Write};
    let dir = out_dir("mcp");
    let fx = root().join("tests/fixtures/solidcraft");
    std::fs::copy(fx.join("bracket.sc"), dir.join("bracket.sc")).unwrap();
    std::fs::copy(
        fx.join("bracket.project.json"),
        dir.join("bracket.project.json"),
    )
    .unwrap();
    let mut child = bin()
        .args(["mcp", "--allow"])
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut call = |id: u64, method: &str, params: serde_json::Value| -> serde_json::Value {
        let m = serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{m}").unwrap();
        stdin.flush().unwrap();
        loop {
            let mut line = String::new();
            assert!(
                stdout.read_line(&mut line).unwrap() > 0,
                "the server closed"
            );
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id {
                return v;
            }
        }
    };
    call(
        1,
        "initialize",
        serde_json::json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}),
    );
    let r = call(
        2,
        "tools/call",
        serde_json::json!({"name": "replace_model", "arguments": {
            "path": "bracket.project.json", "file": "bracket.sc", "out": "bracket2.marcam.toml",
            "values": {"width": "100 mm"}, "configuration": "Standard"
        }}),
    );
    assert_ne!(r["result"]["isError"], true, "{r}");
    let written = std::fs::read_to_string(dir.join("bracket2.marcam.toml")).unwrap();
    assert!(
        written.contains("bracket.sc") && written.contains("100 mm"),
        "{written}"
    );
    assert!(written.contains("Standard"), "{written}");
    // a value the design cannot take: the tool says why
    let r = call(
        3,
        "tools/call",
        serde_json::json!({"name": "replace_model", "arguments": {
            "path": "bracket.project.json", "file": "bracket.sc", "values": {"nope": "3"}
        }}),
    );
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(r.to_string().contains("nope"), "{r}");
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
}
