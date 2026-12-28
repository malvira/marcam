//! `marcam mcp` over stdio, as an MCP client sees it: the handshake, the tools on the knob and
//! the plate (the knob's G-code byte-identical to the goldens), the resources, and files
//! confined to the client's roots or the `--allow` folders.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
    /// The roots it answers `roots/list` with (None: it has no roots capability).
    roots: Option<Vec<String>>,
}

impl Client {
    fn start(args: &[&str], roots: Option<Vec<String>>) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_marcam"))
            .arg("mcp")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            id: 0,
            roots,
        };
        let caps = if c.roots.is_some() {
            json!({"roots": {"listChanged": true}})
        } else {
            json!({})
        };
        let init = c.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": caps, "clientInfo": {"name": "test", "version": "1"}}),
        );
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["result"]["serverInfo"]["name"], "marcam");
        c.notify("notifications/initialized");
        c
    }

    fn send(&mut self, v: &Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str) {
        self.send(&json!({"jsonrpc": "2.0", "method": method}));
    }

    /// Send a request; answer the server's own requests (roots) until its response comes.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "the server closed"
            );
            let m: Value = serde_json::from_str(&line).unwrap();
            if m["method"] == "roots/list" {
                let roots: Vec<Value> = self
                    .roots
                    .clone()
                    .unwrap_or_default()
                    .iter()
                    .map(|u| json!({"uri": u, "name": "work"}))
                    .collect();
                self.send(&json!({"jsonrpc": "2.0", "id": m["id"], "result": {"roots": roots}}));
                continue;
            }
            if m["id"] == id {
                return m;
            }
        }
    }

    /// A tool's result: Ok(structured content) or Err(the error text).
    fn tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}));
        let res = &r["result"];
        if res["isError"] == true {
            return Err(res["content"][0]["text"].as_str().unwrap_or("").to_string());
        }
        Ok(res["structuredContent"].clone())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// A scratch copy of the knob and plate examples.
fn work(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("marcam-mcp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for ex in ["knob", "plate"] {
        let to = dir.join(ex);
        std::fs::create_dir_all(&to).unwrap();
        for f in std::fs::read_dir(root().join("examples").join(ex))
            .unwrap()
            .flatten()
        {
            if f.path().is_file() {
                std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
            }
        }
    }
    dir
}

fn file_uri(p: &Path) -> String {
    let s = std::fs::canonicalize(p)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let s = s.trim_start_matches("//?/").to_string();
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

fn golden(name: &str) -> String {
    std::fs::read_to_string(root().join("tests/golden").join(name)).unwrap()
}

#[test]
fn the_protocol_tools_and_resources() {
    let dir = work("proto");
    let mut c = Client::start(&["--allow", dir.to_str().unwrap()], None);
    assert_eq!(c.request("ping", json!({}))["result"], json!({}));
    let tools: Vec<String> = c.request("tools/list", json!({}))["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        tools,
        [
            "describe",
            "open_project",
            "operation_defaults",
            "plan",
            "simulate",
            "feeds",
            "pickables",
            "add_custom_toolpath",
            "replace_model"
        ]
    );
    assert_eq!(c.request("no/such", json!({}))["error"]["code"], -32601);
    // resources: the docs and the examples
    let list = c.request("resources/list", json!({}));
    let uris: Vec<&str> = list["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert!(
        uris.contains(&"marcam://docs/mcp.md")
            && uris.contains(&"marcam://examples/knob.marcam.toml")
    );
    let knob = c.request(
        "resources/read",
        json!({"uri": "marcam://examples/knob.marcam.toml"}),
    );
    assert_eq!(
        knob["result"]["contents"][0]["text"].as_str().unwrap(),
        std::fs::read_to_string(root().join("examples/knob/knob.marcam.toml")).unwrap()
    );
    assert!(c.request("resources/read", json!({"uri": "marcam://nope"}))["error"].is_object());
    // describe: operations with fields, machines, tool libraries, materials
    let d = c.tool("describe", json!({})).unwrap();
    assert!(d["operations"].as_array().unwrap().len() >= 16);
    assert!(d["machines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["id"] == "makera-z1-4axis"));
    assert!(d["tool_libraries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["id"] == "makera-starter"));
    assert!(d["materials"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m == "aluminium"));
    let one = c
        .tool(
            "describe",
            json!({"topic": "operations", "operation": "pocket"}),
        )
        .unwrap();
    assert_eq!(one["operations"].as_array().unwrap().len(), 1);
    assert!(one.get("machines").is_none());
    // feeds
    let f = c
        .tool("feeds", json!({"material": "aluminium", "tool": {"kind": "flat", "diameter": 3.175}, "op": "pocket", "adaptive": true, "machine": "makera-carvera-4axis"}))
        .unwrap();
    assert_eq!(f["rpm"], 15000.0);
    assert!(f["feed"].as_f64().unwrap() > 500.0);
    assert!(c
        .tool(
            "feeds",
            json!({"material": "unobtainium", "tool": {"kind": "flat", "diameter": 3}})
        )
        .is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_knob_plans_to_the_goldens() {
    let dir = work("knob");
    let mut c = Client::start(&["--allow", dir.to_str().unwrap()], None);
    let p = c
        .tool("open_project", json!({"path": "knob/knob.marcam.toml"}))
        .unwrap();
    assert_eq!(p["setups"][0]["operations"].as_array().unwrap().len(), 3);
    assert_eq!(p["problems"], json!([]));
    // the G-code, all of it, and written to a folder inside the allowed one
    let r = c
        .tool(
            "plan",
            json!({"path": "knob/knob.marcam.toml", "gcode": "full", "out": "out"}),
        )
        .unwrap();
    let progs = r["setups"][0]["programs"].as_array().unwrap();
    assert_eq!(progs.len(), 2);
    for p in progs {
        let name = p["name"].as_str().unwrap();
        let want = golden(&format!("{name}.nc"));
        assert!(
            p["gcode"].as_str().unwrap() == want,
            "{name}: not the golden"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("out").join(format!("{name}.nc"))).unwrap(),
            want
        );
        assert!(p["issues"].as_array().unwrap().is_empty());
        // (as `run` finds them) no rapid through the stock
        assert_eq!(p["rapids_through_stock"], 0, "{name}");
        assert!(p["time_s"].as_f64().unwrap() > 60.0);
    }
    // by default only the head of the G-code
    let head = c
        .tool("plan", json!({"path": "knob/knob.marcam.toml"}))
        .unwrap();
    let p0 = &head["setups"][0]["programs"][0];
    assert_eq!(p0["gcode_complete"], false);
    assert_eq!(p0["gcode"].as_str().unwrap().lines().count(), 40);
    // some operations only; one new operation with its defaults
    let only = c
        .tool(
            "plan",
            json!({"path": "knob/knob.marcam.toml", "operations": ["op1"]}),
        )
        .unwrap();
    assert_eq!(only["setups"][0]["programs"].as_array().unwrap().len(), 1);
    // (planned alone: the stock the others leave unknown, the rapids not checked)
    assert!(only["setups"][0]["programs"][0]["rapids_through_stock"].is_null());
    let new = c
        .tool("plan", json!({"path": "knob/knob.marcam.toml", "operation": {"type": "rotary_finish", "feed": 500.0}, "name": "finish"}))
        .unwrap();
    let np = &new["setups"][0]["programs"][0];
    assert_eq!(np["name"], "finish");
    // (the retired Rotary finish: read as the Rotary parallel it is now)
    assert_eq!(np["operations"][0]["type"], "rotary_parallel");
    let d = c
        .tool(
            "operation_defaults",
            json!({"path": "knob/knob.marcam.toml", "type": "rotary_finish"}),
        )
        .unwrap();
    assert_eq!(d["type"], "rotary_parallel");
    let types = c.tool("describe", json!({"topic": "operations"})).unwrap();
    assert!(
        !types.to_string().contains("rotary_finish"),
        "listed: {types}"
    );
    assert!(d["feed"].is_number() && d["tool"].is_number(), "{d}");
    // the stock simulated: rotary, each program's material left
    let s = c
        .tool(
            "simulate",
            json!({"path": "knob/knob.marcam.toml", "resolution": "coarse"}),
        )
        .unwrap();
    let sp = s["programs"].as_array().unwrap();
    assert_eq!(sp.len(), 2);
    assert!(sp[0]["max_left"].is_number() && sp[0].get("r").is_none());
    // an inline project (no files): planned the same
    let text = std::fs::read_to_string(dir.join("knob/knob.marcam.toml")).unwrap();
    let inline = c
        .tool("plan", json!({"project": text, "gcode": "full"}))
        .unwrap();
    assert_eq!(
        inline["setups"][0]["programs"][0]["gcode"],
        progs[0]["gcode"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_plate_three_axis() {
    let dir = work("plate");
    let mut c = Client::start(&["--allow", dir.to_str().unwrap()], None);
    let r = c
        .tool("plan", json!({"path": "plate/plate.marcam.toml"}))
        .unwrap();
    let progs = r["setups"][0]["programs"].as_array().unwrap();
    assert_eq!(progs.len(), 2);
    assert!(progs
        .iter()
        .all(|p| p["issues"].as_array().unwrap().is_empty()));
    let pk = c
        .tool("pickables", json!({"path": "plate/plate.marcam.toml"}))
        .unwrap();
    assert!(
        !pk["pickables"].as_array().is_none_or(|a| a.is_empty()),
        "{pk}"
    );
    let s = c
        .tool(
            "simulate",
            json!({"path": "plate/plate.marcam.toml", "resolution": "coarse"}),
        )
        .unwrap();
    assert_eq!(s["kind"], "xyz");
    assert!(s["programs"][0]["max_gouge"].is_number() && s["programs"][0].get("z").is_none());
    // the dome put back as a new file: every pick found again, the project written
    std::fs::copy(dir.join("plate/dome.stl"), dir.join("plate/dome2.stl")).unwrap();
    let rm = c
        .tool("replace_model", json!({"path": "plate/plate.marcam.toml", "file": "plate/dome2.stl", "out": "plate/plate2.marcam.toml"}))
        .unwrap();
    assert!(rm["operations"].is_array(), "{rm}");
    let written = std::fs::read_to_string(dir.join("plate/plate2.marcam.toml")).unwrap();
    assert!(written.contains("dome2.stl"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_only_inside_the_roots() {
    let dir = work("roots");
    let other = work("other");
    // the client's roots
    let mut c = Client::start(&[], Some(vec![file_uri(&dir)]));
    assert!(c
        .tool("open_project", json!({"path": "knob/knob.marcam.toml"}))
        .is_ok());
    let abs_in = dir.join("plate/plate.marcam.toml");
    assert!(c
        .tool("open_project", json!({"path": abs_in.to_str().unwrap()}))
        .is_ok());
    let abs_out = other.join("knob/knob.marcam.toml");
    let e = c
        .tool("open_project", json!({"path": abs_out.to_str().unwrap()}))
        .unwrap_err();
    assert!(e.contains("outside"), "{e}");
    assert!(c
        .tool("open_project", json!({"path": "../x.toml"}))
        .is_err());
    // nor written outside
    let e = c
        .tool(
            "plan",
            json!({"path": "knob/knob.marcam.toml", "out": other.join("out").to_str().unwrap()}),
        )
        .unwrap_err();
    assert!(e.contains("outside"), "{e}");
    assert!(!other.join("out").exists());
    drop(c);
    // no roots, no --allow: no files at all (an inline project still plans)
    let mut none = Client::start(&[], None);
    let e = none
        .tool("open_project", json!({"path": abs_in.to_str().unwrap()}))
        .unwrap_err();
    assert!(e.contains("no folder"), "{e}");
    let text = std::fs::read_to_string(dir.join("knob/knob.marcam.toml")).unwrap();
    assert!(none.tool("plan", json!({"project": text})).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn custom_toolpaths_through_mcp() {
    let dir = work("custom");
    let mut c = Client::start(&["--allow", dir.to_str().unwrap()], None);
    // a vise program, as an AI would send it: a slot and an arc, a canned cycle it can't read
    let g = "G21 G90
T1 M6
G0 X10 Y10 Z5
G1 Z-1 F50
G1 X40 F400
G2 X40 Y30 I0 J10
G81 X1 Y1 Z-2 R1
G0 Z5
M30
";
    let r = c
        .tool("add_custom_toolpath", json!({"path": "plate/plate.marcam.toml", "setup": "vise1", "gcode": g, "name": "Slot", "out": "plate/with_custom.marcam.toml"}))
        .unwrap();
    assert_eq!(r["read"]["tools"], json!([1]), "{r}");
    assert!(
        r["read"]["warnings"][0]
            .as_str()
            .unwrap()
            .starts_with("line 7: G81"),
        "{r}"
    );
    let prog = &r["plan"]["setups"][0]["programs"][0];
    assert!(prog["issues"].as_array().unwrap().is_empty(), "{prog}");
    assert!(
        prog["gcode"].as_str().unwrap_or("").contains("G1") || prog["lines"].as_u64().unwrap() > 10,
        "{prog}"
    );
    let written = std::fs::read_to_string(dir.join("plate/with_custom.marcam.toml")).unwrap();
    assert!(
        written.contains("custom") && written.contains("G2 X40 Y30 I0 J10"),
        "{written}"
    );
    // the written project plans with it (the custom one among the others)
    let all = c
        .tool("plan", json!({"path": "plate/with_custom.marcam.toml"}))
        .unwrap();
    assert_eq!(
        all["setups"][0]["programs"].as_array().unwrap().len(),
        2,
        "{all}"
    );
    // on the 4th axis: a helix two turns long on the knob's bar
    let h = "G0 X-5 Z16 A0
G1 Z11.5 F60
G1 X-20 A720 F300
G0 Z16
";
    let r = c
        .tool(
            "add_custom_toolpath",
            json!({"path": "knob/knob.marcam.toml", "setup": "setup1", "gcode": h, "tool": 1}),
        )
        .unwrap();
    assert!(r["read"]["errors"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["project"]["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["type"] == "custom"));
    // off the axis: refused, with its line
    let e = c
        .tool(
            "add_custom_toolpath",
            json!({"path": "knob/knob.marcam.toml", "setup": "setup1", "gcode": "G0 X0 Y2 Z16
G1 Z10 F60
"}),
        )
        .unwrap_err();
    assert!(
        e.contains("line 1") && e.contains("off the 4th axis"),
        "{e}"
    );
    // or through plan: one new operation of the type
    let p = c
        .tool("plan", json!({"path": "plate/plate.marcam.toml", "setup": "vise1", "operation": {"type": "custom", "tool": 1, "gcode": "G0 X5 Y5 Z5
G1 Z-0.5 F50
G1 X20 F300
"}}))
        .unwrap();
    assert!(
        p["setups"][0]["programs"][0]["issues"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{p}"
    );
    // (no name given: named as the app names a new program, place, tool, operation)
    let name = p["setups"][0]["programs"][0]["name"].as_str().unwrap_or("");
    assert!(name.starts_with("1-T1-") && !name.contains(' '), "{name}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `replace_model` with setups that have parts of their own: the other setup's picks stay as they
/// are; the same file named another way by the other's model, and made again: both are looked at.
#[test]
fn replace_model_and_the_other_setups_part() {
    let dir = work("replace-other");
    let fx = root().join("tests/fixtures/picking");
    for f in ["oval_grip.stl", "bracket.stl"] {
        std::fs::copy(fx.join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(root().join("examples/plate/dome.stl"), dir.join("dome.stl")).unwrap();
    let path = dir.join("two.project.json");
    let mut p: Value =
        serde_json::from_str(&std::fs::read_to_string(fx.join("oval_grip.project.json")).unwrap())
            .unwrap();
    std::fs::write(&path, p.to_string()).unwrap();
    let mut m = Client::start(&["--allow", dir.to_str().unwrap()], None);
    let list = m
        .tool("pickables", json!({"path": path.to_str().unwrap()}))
        .unwrap();
    // (the right oval's, gone from the other grip)
    let pocket = list["pickables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "pocket" && x["data"]["outline"][0][0].as_f64().unwrap() > 30.0)
        .unwrap()["signature"]
        .clone();
    let op = |id: &str| json!([{"id": id, "type": "pocket", "tool": 2, "rect": [1.0, 1.0, 5.0, 5.0], "depth": 1.0, "step_down": 0.5, "stepover": 0.5, "feed": 800.0, "plunge_feed": 200.0, "picks": [pocket]}]);
    p["setups"][0]["operations"] = op("op1");
    p["setups"][0]["outputs"] = json!([]);
    let (mut m2, mut s2) = (p["models"][0].clone(), p["setups"][0].clone());
    m2["id"] = json!("part2");
    s2["id"] = json!("vise2");
    s2["part"] = json!(["part2"]);
    s2["operations"] = op("op2");
    p["models"].as_array_mut().unwrap().push(m2);
    p["setups"].as_array_mut().unwrap().push(s2);
    let mut reports = |other: &str, model: &str, file: &str| {
        let mut q = p.clone();
        q["models"][1]["file"] = json!(other);
        std::fs::write(&path, q.to_string()).unwrap();
        let a = json!({"path": path.to_str().unwrap(), "model": model, "file": dir.join(file).to_str().unwrap()});
        let r = m.tool("replace_model", a).unwrap();
        r["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| format!("{} {}", o["op"].as_str().unwrap(), o["ok"]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        reports("bracket.stl", "part2", "dome.stl"),
        ["op2 false"],
        "the first setup's part is another file"
    );
    std::fs::copy(fx.join("oval_grip_one_oval.stl"), dir.join("oval_grip.stl")).unwrap();
    assert_eq!(
        reports("./oval_grip.stl", "part", "oval_grip.stl"),
        ["op1 false", "op2 false"],
        "both setups' part is the file made again"
    );
}

/// A stock from a file is the file's, not the part's (found 2026-12-28: the part's file alone was
/// given to the engine, which took it for the stock's too; with no part file, nothing was given).
#[test]
fn simulate_with_a_stock_from_a_file() {
    let dir = work("file-stock");
    let ascii = |tris: &[[[f64; 3]; 3]]| {
        let mut t = String::from("solid s\n");
        for v in tris {
            t += "facet normal 0 0 0\nouter loop\n";
            for p in v {
                t += &format!("vertex {} {} {}\n", p[0], p[1], p[2]);
            }
            t += "endloop\nendfacet\n";
        }
        t + "endsolid s\n"
    };
    // the plate's own block as a file, and a bar of the knob's own radius (its corners on it)
    let c = |i: usize| {
        let pick = |bit: usize, a: f64, b: f64| if i & bit != 0 { b } else { a };
        [pick(1, 0.0, 60.0), pick(2, 0.0, 40.0), pick(4, -10.0, 0.0)]
    };
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let block: Vec<_> = faces
        .iter()
        .flat_map(|&[i, j, k, l]| [[c(i), c(j), c(k)], [c(i), c(k), c(l)]])
        .collect();
    std::fs::write(dir.join("block.stl"), ascii(&block)).unwrap();
    let at = |x: f64, k: usize| {
        let a = std::f64::consts::TAU * k as f64 / 720.0;
        [x, 12.5 * a.cos(), 12.5 * a.sin()]
    };
    let bar: Vec<_> = (0..720)
        .flat_map(|k| {
            let (a, b, c, d) = (at(-60.0, k), at(0.0, k), at(0.0, k + 1), at(-60.0, k + 1));
            [
                [a, c, b],
                [a, d, c],
                [[0.0; 3], b, c],
                [[-60.0, 0.0, 0.0], d, a],
            ]
        })
        .collect();
    std::fs::write(dir.join("bar.stl"), ascii(&bar)).unwrap();
    std::fs::copy(root().join("examples/plate/dome.stl"), dir.join("dome.stl")).unwrap();
    let mut m = Client::start(&["--allow", dir.to_str().unwrap()], None);
    for (name, own, file) in [
        (
            "plate",
            "shape = \"box\"\nmin = [0.0, 0.0, -10.0]\nmax = [60.0, 40.0, 0.0]",
            "block.stl",
        ),
        (
            "knob",
            "shape = \"cylinder\"\nradius = 12.5\nlength = 100.0",
            "bar.stl",
        ),
    ] {
        let text =
            std::fs::read_to_string(root().join(format!("examples/{name}/{name}.marcam.toml")))
                .unwrap()
                .replace("\r\n", "\n");
        let with = text.replace(own, &format!("shape = \"file\"\nfile = \"{file}\""));
        assert_ne!(with, text);
        std::fs::write(dir.join("own.marcam.toml"), &text).unwrap();
        std::fs::write(dir.join("file.marcam.toml"), &with).unwrap();
        let of = |f: &str| dir.join(f).to_str().unwrap().to_string();
        let own = m
            .tool(
                "simulate",
                json!({"path": of("own.marcam.toml"), "resolution": "coarse"}),
            )
            .unwrap();
        let got = m
            .tool(
                "simulate",
                json!({"path": of("file.marcam.toml"), "resolution": "coarse"}),
            )
            .unwrap();
        let (own, got) = (
            own["programs"].as_array().unwrap(),
            got["programs"].as_array().unwrap(),
        );
        assert_eq!(own.len(), got.len(), "{name}");
        for (a, b) in own.iter().zip(got) {
            for k in ["max_left", "mean_left", "max_gouge"] {
                let (x, y) = (a[k].as_f64().unwrap(), b[k].as_f64().unwrap());
                assert!(
                    (x - y).abs() < 0.05,
                    "{name} {k}: {x} with its own stock, {y} from the file"
                );
            }
            assert_eq!(b["rapid_hits"], 0, "{name}: {b}");
        }
    }
    // the part's file missing, and the stock's of the same name in another folder: said, not taken for the part
    std::fs::create_dir_all(dir.join("blanks")).unwrap();
    std::fs::copy(dir.join("block.stl"), dir.join("blanks/dome.stl")).unwrap();
    let text = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("\"dome.stl\"", "\"parts/dome.stl\"")
        .replace(
            "shape = \"box\"\nmin = [0.0, 0.0, -10.0]\nmax = [60.0, 40.0, 0.0]",
            "shape = \"file\"\nfile = \"blanks/dome.stl\"",
        );
    assert!(text.contains("file = \"parts/dome.stl\"") && text.contains("blanks/dome.stl"));
    std::fs::write(dir.join("missing.marcam.toml"), text).unwrap();
    for tool in ["simulate", "pickables"] {
        let e = m
            .tool(
                tool,
                json!({"path": dir.join("missing.marcam.toml").to_str().unwrap()}),
            )
            .unwrap_err();
        assert!(
            e.contains("not read beside the project: parts/dome.stl"),
            "{tool}: {e}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
