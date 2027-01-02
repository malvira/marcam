//! WebAssembly build of marcam. No wasm-bindgen: the module exports `fc_alloc`, `fc_free`,
//! `fc_call` and `fc_panic` (the last panic's message and location, after a call trapped), and `js/marcam.js` wraps them. Every call takes up to three byte strings (UTF-8
//! JSON or raw mesh bytes) and returns a JSON document.
//!
//! The [`api`] functions are plain Rust so they are tested natively.

pub mod api {
    use marcam::job::{Job, StockBox};
    use marcam::pickables;
    use marcam::profiles::{self, MachineProfile, ToolLibrary};
    use marcam::{
        gouge_check, limits_for, plan_with_mesh, render, sim, sim3, simulate_job, verify_gcode,
        Machine, Mesh, Toolpath,
    };
    use serde_json::{json, Value};

    pub const EXAMPLE_JOB: &str = include_str!("../data/knob.job.json");

    fn err(msg: impl std::fmt::Display) -> Value {
        json!({ "error": msg.to_string() })
    }

    pub fn version() -> Value {
        json!({ "name": "marcam", "version": env!("CARGO_PKG_VERSION"), "schema_version": marcam::job::SCHEMA_VERSION, "sim_tolerance": marcam::sim::DEVIATION_TOL })
    }

    /// Built-in machine by name, or the default (Makera Z1) for an empty name.
    pub fn machine(name: &str) -> Value {
        let name = if name.is_empty() { "makera-z1" } else { name };
        match Machine::builtin(name) {
            Some(m) => serde_json::to_value(m).unwrap_or(Value::Null),
            None => err(format!(
                "unknown machine {name:?} (built in: makera-z1, linuxcnc)"
            )),
        }
    }

    /// Machine from a built-in id/alias, a marcam machine profile, an older marcam machine file,
    /// or a Fusion 360 machine definition (JSON). Empty: the job's `machine`, else the Z1.
    fn parse_machine(text: &str, job: Option<&Job>) -> Result<MachineProfile, String> {
        let t = text.trim();
        let t = if t.is_empty() {
            job.and_then(|j| j.machine.as_deref())
                .unwrap_or("makera-z1-4axis")
        } else {
            t
        };
        if let Some(m) = profiles::builtin_machine(t) {
            return Ok(m);
        }
        if !t.starts_with('{') {
            return Err(format!("unknown machine {t:?}"));
        }
        match profiles::import(t.as_bytes(), "machine.json")?.item {
            profiles::Imported::Machine(m) => Ok(m),
            profiles::Imported::Tools(_) => Err("that is a tool library, not a machine".into()),
        }
    }

    /// The job to plan from a 0.1 job or a 0.2 project (its first setup).
    /// (Also given the mesh bytes, so face selections on mesh models resolve.)
    /// The setup's job (`opts.setup`, see [`SETUP`]) with the stock the setup before left
    /// when it takes that ([`marcam::carry::carry_stock`]: those setups planned and simulated).
    fn job_any_mesh(text: &str, libs: &[ToolLibrary], mesh: &[u8]) -> Result<Job, String> {
        job_of(text, libs, mesh, true)
    }

    /// The setup's job as the project gives it (no carried stock worked out: for drawing).
    fn job_plain(text: &str, libs: &[ToolLibrary], mesh: &[u8]) -> Result<Job, String> {
        job_of(text, libs, mesh, false)
    }

    fn job_of(text: &str, libs: &[ToolLibrary], mesh: &[u8], carry: bool) -> Result<Job, String> {
        let meshes = |src: &marcam::job::MeshSource| {
            (!mesh.is_empty()).then(|| src.mesh(mesh).ok()).flatten()
        };
        let mut jobs = marcam::project::jobs_from_any_with(text, libs, &meshes)?;
        if jobs.is_empty() {
            return Err("the project has no setups".into());
        }
        let k = match SETUP.with(|s| s.borrow().clone()) {
            Some(id) => jobs
                .iter()
                .position(|(sid, _)| *sid == id)
                .ok_or(format!("no setup {id:?}"))?,
            None => 0,
        };
        // a setup whose stock the one before left: that stock (the setups before planned and
        // simulated, the mesh the same file)
        if carry && jobs[k].1.carry.is_some() {
            let part = |j: &Job| {
                j.part
                    .mesh
                    .as_ref()
                    .filter(|_| !mesh.is_empty())
                    .and_then(|src| src.mesh(mesh).ok())
            };
            // (with the plan cache: an edit to the setup before plans only what it changed
            // there, as the page's plan of that setup did; its counts are this call's plan's)
            PLAN_CACHE.with(|c| match c.try_borrow_mut() {
                Ok(mut c) => {
                    let r = marcam::carry::carry_stock_cached(&mut jobs, &part, Some(k), &mut c);
                    c.take_counts();
                    r
                }
                Err(_) => marcam::carry::carry_stock(&mut jobs, &part, Some(k)),
            })?;
        }
        Ok(jobs.swap_remove(k).1)
    }

    thread_local! {
        /// Setup chosen by the current call's `opts.setup` (None = the first).
        static SETUP: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    thread_local! {
        /// Toolpaths planned elsewhere (the page's planning worker) for a project, by the key
        /// the page gives them: [`plan_for_sim`] takes them when a call names that key.
        static SEED: std::cell::RefCell<Option<(String, Vec<Toolpath>)>> = const { std::cell::RefCell::new(None) };
    }

    /// Hand this worker the toolpaths planned elsewhere (`toolpaths`: JSON, as planAndPost's
    /// `toolpaths_json`) under `key`: `{ok, toolpaths}`.
    /// A custom toolpath's program read as the planner reads it (`frame`: "three" or
    /// "rotary"): `{steps, feeds, tools, speeds, warnings, errors}` (each `line N: ...`), for
    /// its form to show its lines with what is wrong with them.
    pub fn read_gcode(text: &str, frame: &str) -> Value {
        let f = if frame == "rotary" {
            marcam::gcode_in::Frame::Rotary
        } else {
            marcam::gcode_in::Frame::Three
        };
        let p = marcam::gcode_in::read(text, f);
        json!({
            "steps": p.steps.len(),
            "feeds": p.steps.iter().filter(|s| !s.rapid).count(),
            "tools": p.tools,
            "changes": p.tool_changes.iter().map(|(_, t)| *t).collect::<Vec<_>>(),
            "speeds": p.speeds,
            "warnings": p.warnings,
            "errors": p.errors,
        })
    }

    /// Add a custom toolpath to a setup: `opts` = {setup, gcode | moves, tool?, verbatim?,
    /// name?}. Its defaults for the setup, the program, its tool (`tool`, else the program's T
    /// word when the project has that tool, else the setup's first operation's, else the
    /// project's first tool), in the setup's last output file (a new one when it has none).
    /// `{project, operation, frame, read: {feed_moves, tools, warnings, errors}}`; an error
    /// when the project or setup can't take it (the program's own errors are in `read`).
    pub fn add_custom(doc: &str, opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let mut d: Value = match serde_json::from_str(doc) {
            Ok(v) => v,
            Err(e) => return err(format!("not a project: {e}")),
        };
        if d["schema_version"] != "0.2" {
            return err("a 0.2 project (an older job is upgraded first)");
        }
        let Some(setups) = d["setups"].as_array() else {
            return err("the project has no setups");
        };
        let setup = o["setup"]
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                setups
                    .first()
                    .and_then(|s| s["id"].as_str())
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let Some(si) = setups.iter().position(|s| s["id"] == setup.as_str()) else {
            return err(format!(
                "no setup {setup:?} (the project's: {})",
                setups
                    .iter()
                    .filter_map(|s| s["id"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        let s = &setups[si];
        let rotary = s["kind"] == "rotary"
            || (s["kind"].is_null()
                && s["stock"]["shape"] != "box"
                && s["holding"]["kind"] == "rotary_chuck");
        let frame = if rotary {
            marcam::gcode_in::Frame::Rotary
        } else {
            marcam::gcode_in::Frame::Three
        };
        let gcode = o["gcode"].as_str().unwrap_or("").to_string();
        let moves = o["moves"].clone();
        let read = if gcode.trim().is_empty() && moves.is_array() {
            match serde_json::from_value::<Vec<marcam::gcode_in::JsonMove>>(moves.clone()) {
                Ok(m) => marcam::gcode_in::from_json(&m, frame),
                Err(e) => return err(format!("moves: {e}")),
            }
        } else {
            marcam::gcode_in::read(&gcode, frame)
        };
        if gcode.trim().is_empty() && !moves.as_array().is_some_and(|m| !m.is_empty()) {
            return err("gcode (the program's text) or moves");
        }
        let has = |n: u32| {
            d["tools"]
                .as_array()
                .is_some_and(|ts| ts.iter().any(|t| t["number"] == n))
        };
        let tool = o["tool"]
            .as_u64()
            .map(|t| t as u32)
            .or_else(|| read.tools.iter().copied().find(|t| has(*t)))
            .or_else(|| {
                s["operations"]
                    .as_array()
                    .and_then(|o| o.first())
                    .and_then(|o| o["tool"].as_u64())
                    .map(|n| n as u32)
            })
            .or_else(|| {
                d["tools"]
                    .as_array()
                    .and_then(|t| t.first())
                    .and_then(|t| t["number"].as_u64())
                    .map(|n| n as u32)
            });
        let Some(tool) = tool else {
            return err("no tool: the project has none (add one, or give its number)");
        };
        if !has(tool) {
            return err(format!("the project has no tool T{tool}"));
        }
        // (an imported .nc, "import_nc": its tool changes are the project's tools; else custom)
        let kind = if o["type"] == "import_nc" {
            "import_nc"
        } else {
            "custom"
        };
        let dflt_name = if kind == "import_nc" {
            "Import NC"
        } else {
            "Custom toolpath"
        };
        let mut op = op_defaults(
            &d.to_string(),
            &json!({"type": kind, "setup": setup, "tool": tool}).to_string(),
            &[],
        );
        if op.get("error").is_some_and(|e| !e.is_null()) {
            return op;
        }
        let ids: Vec<String> = setups
            .iter()
            .flat_map(|s| s["operations"].as_array().into_iter().flatten())
            .filter_map(|o| o["id"].as_str().map(str::to_string))
            .collect();
        let id = (1..)
            .map(|k| format!("op{k}"))
            .find(|i| !ids.contains(i))
            .expect("an id");
        op["id"] = json!(id);
        op["type"] = json!(kind);
        op["tool"] = json!(tool);
        op["gcode"] = json!(gcode);
        if kind == "custom" {
            if gcode.trim().is_empty() {
                op["moves"] = moves;
            }
            op["verbatim"] = json!(o["verbatim"].as_bool().unwrap_or(false));
        }
        if let Some(n) = o["name"].as_str() {
            op["name"] = json!(n);
        }
        // (a new program's default name, as the app names one: "1-T1-Facing")
        let taken: Vec<String> = d["setups"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|s| s["outputs"].as_array().into_iter().flatten())
            .filter_map(|o| o["name"].as_str().map(str::to_string))
            .collect();
        let program = marcam::export::file_name(
            taken.len() + 1,
            &[tool],
            Some(o["name"].as_str().unwrap_or(dflt_name)),
            &taken,
            "program",
        );
        let s = &mut d["setups"][si];
        if let Some(ops) = s["operations"].as_array_mut() {
            ops.push(op);
        } else {
            s["operations"] = json!([op]);
        }
        let title = o["name"].as_str().unwrap_or(dflt_name).to_string();
        match s["outputs"].as_array_mut() {
            Some(outs) if !outs.is_empty() => {
                if let Some(list) = outs.last_mut().and_then(|o| o["operations"].as_array_mut()) {
                    list.push(json!(id));
                }
            }
            _ => s["outputs"] = json!([{"name": program, "title": title, "operations": [id]}]),
        }
        json!({
            "project": d,
            "operation": id,
            "frame": if rotary { "rotary" } else { "three" },
            "read": {
                "feed_moves": read.steps.iter().filter(|s| !s.rapid).count(),
                "tools": read.tools,
                "changes": read.tool_changes.iter().map(|(_, t)| *t).collect::<Vec<_>>(),
                "warnings": read.warnings,
                "errors": read.errors,
            },
        })
    }

    pub fn seed_plan(key: &str, toolpaths: &str) -> Value {
        match serde_json::from_str::<Vec<Toolpath>>(toolpaths) {
            Ok(t) => {
                let n = t.len();
                SEED.with(|s| *s.borrow_mut() = Some((key.to_string(), t)));
                json!({ "ok": true, "toolpaths": n })
            }
            Err(e) => err(format!("seed_plan: {e}")),
        }
    }

    /// A plan's toolpaths, its operations' ids in planning order, its post, and its job.
    type LastPost = (
        Vec<Toolpath>,
        Option<Vec<String>>,
        marcam::machine::Machine,
        Job,
    );

    thread_local! {
        /// Operations planned before (see marcam::PlanCache).
        static PLAN_CACHE: std::cell::RefCell<marcam::PlanCache> = std::cell::RefCell::new(marcam::PlanCache::new());
        /// The gouge and collision checks' work before (see marcam::CheckCache): an edit
        /// checks again only from the first operation it changed.
        static CHECK_CACHE: std::cell::RefCell<marcam::CheckCache> = std::cell::RefCell::new(marcam::CheckCache::new());
        /// The last plan_and_post's toolpaths, operation ids and post: an NC export added,
        /// changed or renamed is posted from them (post_exports), nothing planned again.
        static LAST_POST: std::cell::RefCell<Option<LastPost>> = const { std::cell::RefCell::new(None) };
    }

    /// The setup's named exports posted from toolpaths: each its operations' moves spliced
    /// into one program, its G-code, lines and fingerprint (see marcam::export).
    ///
    /// `failed`: the setup's operations in error, and why (see [`setup_exports`]).
    fn exports_json(
        (exports, failed): &(Vec<marcam::project::Export>, Vec<(String, String)>),
        tps: &[Toolpath],
        op_ids: &Option<Vec<String>>,
        machine: &marcam::machine::Machine,
        job: &Job,
    ) -> Vec<Value> {
        let planned = op_ids.clone().unwrap_or_default();
        let name = |n: u32| {
            planned
                .get(n as usize)
                .cloned()
                .unwrap_or_else(|| format!("#{n}"))
        };
        // (the operations of the exports before: run first, in order)
        let mut before: Vec<u32> = Vec::new();
        exports
            .iter()
            .map(|e| {
                let (nums, missing) = marcam::export::numbers_of(&planned, &e.operations);
                // (machine safety) an operation planned on the stock earlier ones left, posted
                // without them: not written, and why
                let left = marcam::export::left_out_of(job, tps, &|k| nums.contains(&k), &|k| before.contains(&k));
                // (an operation in error makes no toolpath: a file without it would say nothing of
                // the cut it lacks)
                let in_error: Vec<&(String, String)> =
                    failed.iter().filter(|(id, _)| missing.contains(id)).collect();
                let in_error = (!in_error.is_empty()).then(|| {
                    let why: Vec<String> = in_error
                        .iter()
                        .map(|(id, why)| format!("{id} is not planned ({why})"))
                        .collect();
                    let it = if why.len() > 1 { "them" } else { "it" };
                    format!("Not written: {}. Put {it} right, or untick {it} in this export.", why.join("; "))
                });
                let refused = in_error.or_else(|| left.first().map(|(op, need)| {
                    let need: Vec<String> = need.iter().map(|&n| name(n)).collect();
                    let need = need.join(", ");
                    format!(
                        "Not written: {} skips what {need} cleared, and this export leaves {need} out (no export before it has {}). Tick {need} in this export or in one before it.",
                        name(*op),
                        if need.contains(", ") { "them" } else { "it" },
                    )
                }));
                // (a refused one makes no file: it has cut nothing for those after it)
                if refused.is_none() {
                    before.extend(&nums);
                }
                let tp = if refused.is_some() {
                    None
                } else {
                    marcam::export::splice(tps, &|k| nums.contains(&k), &e.name)
                };
                let gcode = tp
                    .as_ref()
                    .map(|tp| marcam::post::post_lines(tp, machine).0)
                    .unwrap_or_default();
                json!({
                    "name": e.name,
                    "operations": nums.len(),
                    "missing": missing,
                    "refused": refused,
                    "lines": gcode.lines().count(),
                    "fingerprint": tp.is_some().then(|| marcam::export::fingerprint(&gcode)),
                    "gcode": gcode,
                })
            })
            .collect()
    }

    /// (Mar: "adding an nc export regenerates all the toolpaths (when it shouldn't regen
    /// anything)") The project's NC exports for the setup `opts.setup` posted from the last
    /// plan's toolpaths: an export added, renamed or its operations ticked changes no
    /// toolpath, so nothing is planned. An error when there is no plan yet.
    pub fn post_exports(job_json: &str, opts: &str) -> Value {
        let opts_v: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let exports = with_setup(&opts_v, || setup_exports(job_json)).unwrap_or_default();
        LAST_POST.with(|l| match &*l.borrow() {
            Some((tps, op_ids, machine, job)) => {
                json!({ "exports": exports_json(&exports, tps, op_ids, machine, job) })
            }
            None => err("nothing planned yet"),
        })
    }

    /// The project's operations (ids, colours) the simulation plays: those not hidden
    /// (`opts.hide`, planning numbers), in order, so they line up with its operation list.
    fn visible_ops(ids: Vec<String>, colors: Vec<Option<String>>, opts: &Value) -> Value {
        let hide: Vec<usize> = opts["hide"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_u64().map(|x| x as usize))
                    .collect()
            })
            .unwrap_or_default();
        let keep = |k: &usize| !hide.contains(k);
        json!({
            "ids": ids.into_iter().enumerate().filter(|(k, _)| keep(k)).map(|(_, v)| v).collect::<Vec<_>>(),
            "colors": colors.into_iter().enumerate().filter(|(k, _)| keep(k)).map(|(_, v)| v).collect::<Vec<_>>(),
        })
    }

    /// The job planned for a simulation (through the plan cache), without the operations
    /// `opts.hide` lists (planning numbers): hidden in the view, so not simulated either.
    fn plan_for_sim(
        job: &Job,
        mesh: Option<&Mesh>,
        opts: &Value,
    ) -> Result<Vec<Toolpath>, marcam::Error> {
        // (the toolpaths the page's planner made, handed over for this very project: not
        // planned again here, the impeller's took 12 s more before its playback could open)
        // (`only_seeded`, the rest check's worker: the seed is taken, not copied, as nothing
        // else asks it for the plan again)
        let take = opts["only_seeded"] == true;
        let seeded = opts["plan_key"].as_str().and_then(|k| {
            SEED.with(|s| {
                let mut s = s.borrow_mut();
                if !s.as_ref().is_some_and(|(key, _)| key == k) {
                    return None;
                }
                if take {
                    s.take().map(|(_, t)| t)
                } else {
                    s.as_ref().map(|(_, t)| t.clone())
                }
            })
        });
        let mut tps = match seeded {
            Some(t) => t,
            None => PLAN_CACHE.with(|c| {
                let mut c = c.borrow_mut();
                let r = marcam::plan_with_mesh_cached(job, mesh, &mut c);
                c.take_counts();
                r
            })?,
        };
        let hide: Vec<u32> = opts["hide"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_u64().map(|x| x as u32))
                    .collect()
            })
            .unwrap_or_default();
        marcam::sim::without_ops(&mut tps, &hide);
        Ok(tps)
    }

    fn with_setup<T>(opts: &Value, f: impl FnOnce() -> T) -> T {
        let id = opts["setup"].as_str().map(str::to_string);
        SETUP.with(|s| *s.borrow_mut() = id);
        let out = f();
        SETUP.with(|s| *s.borrow_mut() = None);
        out
    }

    /// For a 0.2 project: (project operation ids in planning order, their colours).
    fn op_ids_and_colors(doc: &str) -> Option<(Vec<String>, Vec<Option<String>>)> {
        let v: Value = serde_json::from_str(doc).ok()?;
        if v["schema_version"] != "0.2" {
            return None;
        }
        let (p, _) = marcam::project::Project::from_json_any(doc).ok()?;
        let want = SETUP.with(|s| s.borrow().clone());
        let setup = match want {
            Some(id) => p.setup(&id)?,
            None => p.setups.first()?,
        };
        let ids = p.planned_op_ids(setup);
        let colors = ids
            .iter()
            .map(|id| {
                setup
                    .operations
                    .iter()
                    .find(|o| &o.id == id)
                    .and_then(|o| o.color.clone())
            })
            .collect();
        Some((ids, colors))
    }

    /// The named exports of the setup planned (0.2 documents), and its operations in error (a
    /// disabled one is left out on purpose) with why.
    #[allow(clippy::type_complexity)]
    fn setup_exports(doc: &str) -> Option<(Vec<marcam::project::Export>, Vec<(String, String)>)> {
        let (p, _) = marcam::project::Project::from_json_any(doc).ok()?;
        let want = SETUP.with(|s| s.borrow().clone());
        let setup = match want {
            Some(id) => p.setup(&id)?,
            None => p.setups.first()?,
        };
        let failed = setup
            .operations
            .iter()
            .filter(|o| o.enabled && !p.op_plans(o));
        let failed = failed.map(|o| {
            let why = match &o.error {
                Some(e) => e.clone(),
                None if o.cleared() => "nothing is picked for it".into(),
                None => format!("its tool T{} is not in the project", o.op.tool()),
            };
            (o.id.clone(), why)
        });
        Some((setup.exports.clone(), failed.collect()))
    }

    /// Built-in libraries plus `opts.libraries` (marcam tool library objects).
    fn libraries(opts: &Value) -> Result<Vec<ToolLibrary>, String> {
        let mut libs = profiles::builtin_libraries();
        for l in opts["libraries"].as_array().into_iter().flatten() {
            let lib = ToolLibrary::from_json(&l.to_string())?;
            libs.retain(|x| x.id != lib.id);
            libs.push(lib);
        }
        Ok(libs)
    }

    /// Built-in machine profiles and tool libraries.
    pub fn profile_list() -> Value {
        json!({
            "machines": profiles::builtin_machines(),
            "libraries": profiles::builtin_libraries(),
            "materials": profiles::MATERIALS,
        })
    }

    /// Convert a profile file (marcam JSON, Fusion .tools/.json/.mch/.f3d, older machine file)
    /// into marcam JSON: `{kind: "machine"|"tools", profile, notes}`.
    pub fn import_profile(bytes: &[u8], name: &str) -> Value {
        match profiles::import(bytes, name) {
            Ok(imp) => match imp.item {
                profiles::Imported::Machine(m) => {
                    json!({"kind": "machine", "profile": m, "notes": imp.notes})
                }
                profiles::Imported::Tools(l) => {
                    json!({"kind": "tools", "profile": l, "notes": imp.notes})
                }
            },
            Err(e) => err(e),
        }
    }

    /// Mesh bytes (STL or 3MF), placed on the axis as the job's `part.mesh` says. None when the
    /// job names no part file (a profile, no part): the files given are then another setup's part
    /// or a stock's, and taken for this one's part the cut was a gouge into them.
    fn parse_mesh(job: &Job, bytes: &[u8]) -> Result<Option<Mesh>, String> {
        match &job.part.mesh {
            Some(src) if !bytes.is_empty() => src.mesh(bytes).map(Some).map_err(|e| e.to_string()),
            _ => Ok(None),
        }
    }

    /// Tool-tip polyline, flattened `[x, r, a, kind, ...]` (kind 0 rapid, 1 feed), thinned
    /// to about `max_points` points (rapids and direction changes between rapid and feed are
    /// always kept). 3-axis programs give `[x, y, z, kind, ...]` with kind 2 rapid, 3 feed.
    /// The preview polyline (thinned to about `max_points`), and where each operation starts
    /// in it: (operation index, first point).
    fn polyline(
        tp: &Toolpath,
        max_points: usize,
        xyz: bool,
    ) -> (Vec<f32>, usize, bool, Vec<(u32, usize)>) {
        let (pts, marks) = if xyz {
            render::polyline3_marked(tp)
        } else {
            render::polyline_marked(tp)
        };
        let mut starts = Vec::new();
        let mut next_mark = 0;
        let kind0 = if xyz { 2u8 } else { 0 };
        let total = pts.len();
        let stride = if max_points > 0 && total > max_points {
            total.div_ceil(max_points)
        } else {
            1
        };
        let mut out = Vec::with_capacity(4 * (total / stride + 16));
        for (i, p) in pts.iter().enumerate() {
            while next_mark < marks.len() && marks[next_mark].1 <= i {
                starts.push((marks[next_mark].0, out.len() / 4));
                next_mark += 1;
            }
            let keep = stride == 1
                || i % stride == 0
                || i + 1 == total
                || !p.3
                || pts.get(i + 1).is_some_and(|q| !q.3);
            if keep {
                out.extend_from_slice(&[
                    p.0 as f32,
                    p.1 as f32,
                    p.2 as f32,
                    f32::from(kind0 + u8::from(p.3)),
                ]);
            }
        }
        for m in &marks[next_mark..] {
            starts.push((m.0, out.len() / 4));
        }
        (out, total, stride > 1, starts)
    }

    /// Plan, post, verify and gouge-check a job. `opts`: `{"max_points": n}` (default 200000).
    /// (Planning in step with the pool's workers, see marcam::prefetch::Pool) `pool`:
    /// `{"share": i, "of": n}`: this engine asks its share of each set of pieces ahead and
    /// hands its answers over through the page's `marcam_ahead` (which returns every
    /// engine's); share 0 is the planner, the others (`helper`) stop after the gouge check
    /// and return `{"helped": true}`.
    pub fn plan_and_post(job_json: &str, machine_text: &str, mesh: &[u8], opts: &str) -> Value {
        let opts_v: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        // (Mar: "clicking an op's checkbox, or pausing ops, while things are replanning can
        // leave the plan spinners spinning forever") `cache_out: true`: each operation planned
        // told to the host as it is kept (marcam_cached), and the keys this plan used in its
        // result, so a host that ends this engine mid-plan (a plan superseded) hands what was
        // planned to the next one (seed_plan_cache); the setups carried in too
        let export = opts_v["cache_out"] == true;
        PLAN_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            c.export = export;
            c.take_used();
            // (`cache_known`: the keys the host was told before and still keeps; one reused
            // that it has not is told as well, see marcam::PlanCache::known)
            c.known = opts_v["cache_known"].as_array().map(|a| {
                a.iter()
                    .filter_map(|k| k.as_str().and_then(|k| u64::from_str_radix(k, 16).ok()))
                    .collect()
            });
        });
        // (planning in step with the pool's workers: see marcam::prefetch::Pool; a helper, share
        // past 0, stops after the gouge check and says only that it helped)
        let out = if opts_v["pool"].is_object() {
            let share = opts_v["pool"]["share"].as_u64().unwrap_or(0) as usize;
            let of = opts_v["pool"]["of"].as_u64().unwrap_or(1) as usize;
            let pool = marcam::prefetch::Pool::new(share, of, Box::new(crate::ahead_sync));
            let out = marcam::prefetch::with_pool(pool, || {
                plan_and_post_inner(job_json, machine_text, mesh, opts, &opts_v)
            });
            if share > 0 && !out["error"].is_string() {
                json!({"helped": true})
            } else {
                out
            }
        } else {
            plan_and_post_inner(job_json, machine_text, mesh, opts, &opts_v)
        };
        PLAN_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            c.export = false;
            c.known = None;
            let used = c.take_used();
            match out {
                Value::Object(mut o) if export && !o.contains_key("error") => {
                    o.insert("plan_cache_keys".into(), json!(used));
                    Value::Object(o)
                }
                v => v,
            }
        })
    }

    /// Operations another engine planned (what `marcam_cached` was told, as `[[key, op], ...]`),
    /// kept in this one's plan cache: a plan of them here reuses them.
    pub fn seed_plan_cache(entries: &str) -> Value {
        match PLAN_CACHE.with(|c| c.borrow_mut().seed(entries)) {
            Ok(n) => json!({ "ok": true, "operations": n }),
            Err(e) => err(format!("seed_plan_cache: {e}")),
        }
    }

    /// A warning's `[op#k]` (an operation's number in the plan) as its id in the project.
    fn op_tag_to_id(w: String, ids: Option<&Vec<String>>) -> String {
        match (w.find("[op#"), ids) {
            (Some(i), Some(ids)) => {
                let rest = &w[i + 4..];
                let end = rest.find(']').unwrap_or(0);
                match rest[..end].parse::<usize>().ok().and_then(|k| ids.get(k)) {
                    Some(id) => format!("{}{id}{}", &w[..i], &rest[end + 1..]),
                    None => w,
                }
            }
            _ => w,
        }
    }

    /// The rest material check (see marcam::rest_check) for a plan: `opts.plan_key` names the
    /// toolpaths handed over (`seed_plan`; planned here when not), `opts.setup` the setup. Its
    /// answer is kept per setup. `{warnings: {program: [text, ...]}, kept: bool}`, each text
    /// with the operation's id in the project.
    pub fn rest_check(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        // (`only_seeded`: the toolpaths this plan_key names are handed over, or nothing is
        // planned here: a worker that was started anew has none, and planning the setup (or the
        // setups carried into it) for a warning would cost far more than it is worth; asked
        // before anything is read of the job)
        if opts["only_seeded"] == true {
            let seeded = opts["plan_key"].as_str().is_some_and(|k| {
                SEED.with(|s| s.borrow().as_ref().is_some_and(|(key, _)| key == k))
            });
            if !seeded {
                return json!({ "skipped": true });
            }
        }
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let slot = opts["setup"].as_str().unwrap_or("").to_string();
        let (l, kept) = CHECK_CACHE.with(|c| {
            marcam::rest_check::check_cached_was(
                &job,
                &tps,
                mesh.as_ref(),
                &mut c.borrow_mut(),
                &slot,
            )
        });
        let op_ids = with_setup(&opts, || op_ids_and_colors(job_json)).map(|(ids, _)| ids);
        let mut warnings = serde_json::Map::new();
        // (by place in the job too: an output renamed meanwhile keeps its warning)
        let mut by_program: Vec<Vec<String>> = vec![Vec::new(); job.programs.len()];
        for s in l.said.unwrap_or_default() {
            let text = op_tag_to_id(s.text, op_ids.as_ref());
            if let Some(v) = by_program.get_mut(s.index) {
                v.push(text.clone());
            }
            warnings
                .entry(s.program)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .expect("an array")
                .push(json!(text));
        }
        json!({
            "warnings": warnings,
            "by_program": by_program,
            "key": l.key.map(|k| format!("{k:x}")),
            "kept": kept,
        })
    }

    fn plan_and_post_inner(
        job_json: &str,
        machine_text: &str,
        mesh: &[u8],
        opts: &str,
        opts_v: &Value,
    ) -> Value {
        // (the drop-cutter indexes planning made, kept for the gouge check after it, then let
        // go: see marcam::index_cache)
        let indexes = marcam::index_cache::scope();
        let opts_v = opts_v.clone();
        let libs = match libraries(&opts_v) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts_v, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let profile = match parse_machine(machine_text, Some(&job)) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let machine = profile.post.clone();
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        if job.part.mesh.is_some() && mesh.is_none() {
            return err(format!(
                "this job uses the mesh file {:?}: load it too",
                job.part
                    .mesh
                    .as_ref()
                    .map(|m| m.file.as_str())
                    .unwrap_or("")
            ));
        }
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let max_points = opts["max_points"].as_u64().unwrap_or(200_000) as usize;
        // operations planned before and unchanged are reused (the page's edits plan only what
        // they touch)
        // (`cache: false`: planned from scratch, the cache left alone: tests compare with it)
        // (Mar: "draw the toolpaths as they are being generated") `stream: true`: the moves
        // told to the page as they are planned (see stream_moves)
        if opts["stream"] == true {
            let ids = with_setup(&opts_v, || op_ids_and_colors(job_json)).map(|(ids, _)| ids);
            crate::STREAM.with(|s| *s.borrow_mut() = Some(crate::Stream::new(ids)));
        }
        let planned_now = if opts["cache"] == false {
            plan_with_mesh(&job, mesh.as_ref())
        } else {
            PLAN_CACHE
                .with(|c| marcam::plan_with_mesh_cached(&job, mesh.as_ref(), &mut c.borrow_mut()))
        };
        crate::STREAM.with(|s| *s.borrow_mut() = None);
        let tps = match planned_now {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let (reused, planned) = if opts["cache"] == false {
            (
                0,
                tps.iter()
                    .map(|t| {
                        t.moves
                            .iter()
                            .filter(|m| matches!(m, marcam::Move::Operation { .. }))
                            .count()
                    })
                    .sum(),
            )
        } else {
            PLAN_CACHE.with(|c| c.borrow_mut().take_counts())
        };
        // (`cache: false`: checked from scratch, the cache left alone)
        let cached = opts["cache"] != false;
        let gouges = if cached {
            CHECK_CACHE.with(|c| {
                marcam::gouge_check_cached(&job, &tps, mesh.as_ref(), &mut c.borrow_mut())
            })
        } else {
            gouge_check(&job, &tps, mesh.as_ref())
        }
        .unwrap_or_default();
        drop(indexes);
        // (a helper of the pool: nothing after the gouge check is asked ahead)
        if opts_v["pool"]["share"].as_u64().unwrap_or(0) > 0 {
            return json!({"helped": true});
        }
        // (a check that could not run says so: not shown, it read as nothing found)
        let checked = if cached {
            CHECK_CACHE
                .with(|c| marcam::collision_check_cached(&job, &tps, &machine, &mut c.borrow_mut()))
        } else {
            marcam::collision_check(&job, &tps, &machine)
        };
        let (collisions, check_error) = match checked {
            Ok(c) => (c, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        // (rest material on picked faces: only read from the cache here, never measured: a miss
        // says `rest_pending` and the page asks a worker of its own, `rest_check`, once it has
        // shown the plan; a pool helper returned above)
        let setup_slot = opts_v["setup"].as_str().unwrap_or("").to_string();
        let rest_l = if cached {
            CHECK_CACHE.with(|c| {
                marcam::rest_check::cached(&job, &tps, mesh.as_ref(), &c.borrow(), &setup_slot)
            })
        } else {
            // (`cache: false`: from scratch, as a test compares it)
            marcam::rest_check::check_cached(
                &job,
                &tps,
                mesh.as_ref(),
                &mut marcam::CheckCache::new(),
                &setup_slot,
            )
        };
        let rest_pending = rest_l.said.is_none();
        let rest_key = rest_l.key.map(|k| format!("{k:x}"));
        let rest_said = rest_l.said.unwrap_or_default();
        marcam::phase("machine limits");
        let limits = profiles::check_limits(&job, &tps, &profile);
        let jaws = marcam::jaw_check(&job, &tps);
        // project operation ids by planning order (0.2 documents), for per-operation times
        let op_ids = with_setup(&opts_v, || op_ids_and_colors(job_json)).map(|(ids, _)| ids);
        let mut total_s = 0.0;
        let programs: Vec<Value> = tps
            .iter()
            .enumerate()
            .map(|(pi, tp)| {
                marcam::phase(&format!("post {}", tp.name));
                // (and each move's line: the results' entries go to their place in the
                // playback, a line to its move)
                let (gcode, _, move_lines) = marcam::post::post_lines(tp, &machine);
                let time = marcam::estimate::estimate_toolpath(tp, &profile);
                total_s += time.estimate.total_s;
                let ops: Vec<Value> = time
                    .ops
                    .iter()
                    .map(|(id, kind, s)| {
                        let pid = op_ids.as_ref().and_then(|v| v.get(*id as usize)).cloned();
                        json!({"index": id, "id": pid, "kind": kind, "seconds": s})
                    })
                    .collect();
                let issues: Vec<String> = verify_gcode(&gcode, &limits_for(tp, &machine))
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                let g = gouges.iter().find(|g| g.program == tp.name);
                let c = match collisions.iter().find(|c| c.program == tp.name) {
                    Some(c) => {
                        let mut v = json!(c);
                        // (what each operation's tool needs: the operation by its project id)
                        let needs: Vec<Value> = c
                            .needs
                            .iter()
                            .map(|n| {
                                let body = job.tool(n.tool).map(marcam::collision::ToolBody::of);
                                let id = n.op.and_then(|o| {
                                    op_ids.as_ref().and_then(|ids| ids.get(o as usize)).cloned()
                                });
                                json!({
                                    "op": id.map_or_else(|| n.op.map_or(String::new(), |o| format!("op {}", o + 1)), |i| i.to_string()),
                                    "kind": n.kind,
                                    "count": n.count,
                                    "said": body.map_or(String::new(), |b| n.said(&b)),
                                })
                            })
                            .collect();
                        v["needs"] = json!(needs);
                        v
                    }
                    None => json!(check_error.as_ref().map(|e| json!({"error": e}))),
                };
                let (points, total, thinned, starts) = polyline(tp, max_points, job.stock_box.is_some());
                // each operation's first point in `points` (by planning index and project id),
                // and its first move in the program with the tool changes among its moves (the
                // simulation's move numbers, its hidden operations' moves left out but for
                // those: a rapid into the stock said by its operation)
                let mut op_moves: Vec<(usize, usize)> = Vec::new();
                for (k, m) in tp.moves.iter().enumerate() {
                    match m {
                        marcam::Move::Operation { .. } => op_moves.push((k, 0)),
                        marcam::Move::ToolChange { .. } => {
                            if let Some(o) = op_moves.last_mut() {
                                o.1 += 1;
                            }
                        }
                        _ => {}
                    }
                }
                let op_starts: Vec<Value> = starts
                    .iter()
                    .enumerate()
                    .map(|(n, (i, k))| {
                        let (mv, tc) = op_moves.get(n).copied().unzip();
                        json!({"index": i, "id": op_ids.as_ref().and_then(|v| v.get(*i as usize)).cloned(), "start": k, "move": mv, "tool_changes": tc})
                    })
                    .collect();
                json!({
                    "name": tp.name,
                    "title": tp.title,
                    "tool": tp.tool,
                    "lines": gcode.lines().count(),
                    // what its G-code warns about (tools without a number, one tool twice)
                    // (and cuts that reach the vise's jaws)
                    "warnings": tp.notes.iter().filter(|n| n.starts_with("(Warning")).map(|n| n.trim_start_matches("(Warning: ").trim_end_matches(')').to_string())
                        // (rest material left on picked faces: said by the check, not in the G-code)
                        .chain(rest_said.iter().filter(|r| r.index == pi).map(|r| r.text.clone()))
                        // (an operation's number in the plan: its id in the project)
                        .map(|w| op_tag_to_id(w, op_ids.as_ref()))
                        .chain(jaws.iter().filter(|(p, _)| p == &tp.name).map(|(_, w)| w.clone()))
                        // (cuts into the part, by operation: in red)
                        .chain(gouges.iter().filter(|g| g.program == tp.name).flat_map(|g| {
                            g.ops.iter().zip(g.said()).map(|(o, w)| {
                                match op_ids.as_ref().and_then(|ids| ids.get(o.0 as usize)) {
                                    Some(id) => w.replacen(&format!("op {} ", o.0 + 1), &format!("{id} "), 1),
                                    None => w,
                                }
                            }).collect::<Vec<_>>()
                        }))
                        .collect::<Vec<_>>(),
                    "gcode": gcode,
                    "move_lines": f32s(&move_lines.iter().map(|&l| l as f32).collect::<Vec<f32>>()),
                    "issues": issues,
                    "gouge": g.map(|g| json!({"moves_checked": g.moves_checked, "max_depth": g.max_depth, "at": g.at})),
                    "collisions": c,
                    "safe_r": tp.safe_r,
                    "time": {
                        "total_s": time.estimate.total_s,
                        "feed_s": time.estimate.feed_s,
                        "rapid_s": time.estimate.rapid_s,
                        "other_s": time.estimate.other_s,
                        "feed_mm": time.estimate.feed_mm,
                        "rapid_mm": time.estimate.rapid_mm,
                        "ops": ops,
                    },
                    "toolpath": { "points": points, "total": total, "thinned": thinned, "ops": op_starts },
                })
            })
            .collect();
        // the setup's named exports: its picked operations' toolpaths posted to a file of
        // their own, with the fingerprint that says whether the file written is in sync
        let exports = exports_json(
            &with_setup(&opts_v, || setup_exports(job_json)).unwrap_or_default(),
            &tps,
            &op_ids,
            &machine,
            &job,
        );
        // (kept: an export changed later is posted from them, see post_exports)
        LAST_POST.with(|l| {
            *l.borrow_mut() = Some((tps.clone(), op_ids.clone(), machine.clone(), job.clone()))
        });
        json!({
            "machine": machine.name,
            "machine_id": profile.id,
            // (rest material on picked faces not known yet: `rest_check` says it, see there)
            "rest_pending": rest_pending,
            // (what the answer is for: the page keeps it, and tells it again when it asks)
            "rest_key": rest_key,
            "limits": limits,
            "tools": job.tools,
            "stock": job.stock,
            "stock_box": job.stock_box,
            "jaws": job.jaws,
            "profile": job.part.profile,
            "mesh_bounds": mesh.as_ref().and_then(|m| m.bounds()),
            // (Kiri:Moto set, K8) the setup's tabs, drawn on the part
            "setup_tabs": mesh.as_ref().and_then(|m| marcam::setup_tab_marks(&job, m)).map(|(marks, width, height, bottom)| json!({
                "width": width,
                "height": height,
                "bottom": bottom,
                "marks": marks.iter().map(|(c, t, n)| json!({"at": c, "along": t, "out": n})).collect::<Vec<_>>(),
            })),
            "programs": programs,
            "exports": exports,
            "time_total_s": total_s,
            "plan_cache": { "reused": reused, "planned": planned },
            // (`export_toolpaths`: the toolpaths too, for the page to hand to its simulating
            // worker instead of it planning them again)
            "toolpaths_json": (opts["export_toolpaths"] == true).then(|| serde_json::to_string(&tps).ok()).flatten(),
        })
    }

    /// Machining time of any G-code text for `machine` (id/alias or a profile object; default
    /// Makera Z1): {total_s, feed_s, rapid_s, other_s, feed_mm, rapid_mm, notes}.
    pub fn estimate_gcode(text: &str, machine_text: &str) -> Value {
        let profile = match parse_machine(machine_text, None) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let e = marcam::estimate::estimate_gcode(
            text,
            &marcam::estimate::Dynamics::from_profile(&profile),
        );
        json!({
            "machine": profile.id,
            "total_s": e.total_s,
            "feed_s": e.feed_s,
            "rapid_s": e.rapid_s,
            "other_s": e.other_s,
            "feed_mm": e.feed_mm,
            "rapid_mm": e.rapid_mm,
            "notes": e.notes,
        })
    }

    /// Simulate all programs in order. `opts`: `{"dx": mm, "na": cells}` (default 0.1, 360).
    /// Returns the grid, the part map and the stock map after each program (radii, f32).
    pub fn simulate(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        // (the person's libraries too: a project with one of their tools)
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        // (the setup asked for: `opts.setup`)
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let (dx, na) = rotary_res(&opts);
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        if let Some(why) = too_slow(&job, &tps, mesh.as_ref(), &opts, BATCH_FACTOR) {
            return json!({"error": why, "too_slow": true});
        }
        if let Some(sb) = job.stock_box {
            return simulate_xyz(&job, &tps, mesh.as_ref(), &sb, &opts);
        }
        let res = match simulate_job(
            &job,
            &tps,
            mesh.as_ref(),
            dx,
            na,
            marcam::sim::DEVIATION_TOL,
        ) {
            Ok(r) => r,
            Err(e) => return err(e),
        };
        // the stock after each program, as the simulation left it (not simulated again: the
        // impeller's 126k moves took twice as long)
        let mut stocks = Vec::new();
        for (((name, st, dev), coll), r) in res.programs.iter().zip(&res.collisions).zip(&res.after)
        {
            stocks.push(json!({
                "name": name,
                "collisions": coll,
                "samples": st.samples,
                "cells_cut": st.cells_cut,
                "rapid_hits": st.rapid_hits.len(),
                "rapid_grazes": st.rapid_grazes.len(),
                "heavy": st.heavy,
                // (which moves: the results' entries go to them in the playback)
                "rapid_moves": st.rapid_hits.iter().take(200).collect::<Vec<_>>(),
                "graze_moves": st.rapid_grazes.iter().take(200).collect::<Vec<_>>(),
                "max_left": dev.max_left,
                "mean_left": dev.mean_left,
                "max_gouge": dev.max_gouge,
                "gouge_cells": dev.gouge_cells,
                "feature_cells": dev.feature_cells,
                "r": r,
            }));
        }
        let g = res.stock.grid;
        json!({
            "grid": { "x0": g.x0, "dx": g.dx, "nx": g.nx, "na": g.na },
            "stock_radius": job.stock.radius,
            "part": res.part.center.r,
            "stocks": stocks,
        })
    }

    /// A setup's stock and part as its job has them (`opts.setup`): a setup whose stock the
    /// one before left has them turned and moved from that one's. For drawing; nothing planned.
    pub fn setup_frame(job_json: &str, opts: &str) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = libraries(&opts).unwrap_or_default();
        // (Mar: "Center on axis: operation "op4": model "part" has no faces to select") the frame alone:
        // an operation's painted faces need the mesh, not sent here, and are not this question's
        let frame = || -> Result<marcam::Job, String> {
            let mut jobs = marcam::project::job_frames_from_any(job_json, &libs)?;
            let k = match SETUP.with(|s| s.borrow().clone()) {
                Some(id) => jobs
                    .iter()
                    .position(|(sid, _)| *sid == id)
                    .ok_or(format!("no setup {id:?}"))?,
                None => 0,
            };
            if jobs.is_empty() {
                return Err("the project has no setups".into());
            }
            Ok(jobs.swap_remove(k).1)
        };
        match with_setup(&opts, frame) {
            Ok(job) => json!({
                "stock": job.stock,
                "stock_box": job.stock_box,
                "stock_axis": job.stock_axis,
                "profile": job.part.profile,
                "mesh": job.part.mesh,
                "carry": job.carry,
            }),
            Err(e) => err(e),
        }
    }

    /// A setup's work zero (`opts.setup`): where it is (`origin`, in the setup's coordinates, or
    /// why it has none, `error`), what it is anchored to, and the points it can be put at: the
    /// stock's and the part's, and (`opts.faces`) the part's faces' (see marcam::work_zero).
    pub fn work_zero(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_plain(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        // (no model in this setup: its stock alone)
        let m = match &job.part.mesh {
            Some(_) => match parse_mesh(&job, mesh) {
                Ok(m) => m,
                Err(e) => return err(e),
            },
            None => None,
        };
        let mut out =
            marcam::work_zero::describe(&job, m.as_ref(), opts["faces"].as_bool() == Some(true));
        // (the probe features it can be put on: their centres in this setup, at its top)
        if let Ok((p, _)) = marcam::project::Project::from_json_any(job_json) {
            let setup = match opts["setup"].as_str() {
                Some(id) => p.setup(id),
                None => p.setups.first(),
            };
            if let (Some(setup), Some(points)) = (setup, out["points"].as_array_mut()) {
                for (op, kind, at, a) in p.probe_points(setup) {
                    let on = a.map_or(String::new(), |a| format!(", A {a}\u{b0}"));
                    points.push(json!({
                        "kind": "feature",
                        "label": format!("probe {kind} centre ({op}{on})"),
                        "at": [at[0], at[1], 0.0],
                        "zero": {"on": "feature", "op": op},
                    }));
                }
            }
        }
        out
    }

    /// The stock a setup starts with when it takes what a setup before left (`opts.setup`):
    /// that cut result, turned and moved into this setup, as triangles (flattened xyz, f32)
    /// for drawing, and (`opts.stl`) as a binary STL (base64).
    pub fn carried_mesh(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let Some(c) = job.carried.as_deref() else {
            return err("this setup's stock is not what a setup before left, nor from a file");
        };
        // (a stock from a file: only where it is, for the page to keep)
        if opts["bounds_only"].as_bool() == Some(true) {
            return json!({ "bounds": marcam::carry::solid_of(c).and_then(|m| m.bounds()) });
        }
        // (Mar: "the carried over cut stock is still really bad") the solid it was sampled
        // from, when it went on as a mesh: drawn as it is (the samples are for simulating)
        let solid = marcam::carry::solid_of(c);
        let sampled_volume = marcam::carry::sampled_volume(c);
        let m = if let Some(s) = &solid {
            (**s).clone()
        } else {
            match c {
                marcam::carry::Carried::Block {
                    x0,
                    y0,
                    cell,
                    nx,
                    ny,
                    top,
                    bot,
                } => marcam::carry_mesh::block_mesh(*x0, *y0, *cell, *nx, *ny, top, bot),
                marcam::carry::Carried::Bar(map) => marcam::carry_mesh::bar_mesh(map),
            }
        };
        let tri: Vec<f32> = m
            .triangles
            .iter()
            .flat_map(|t| t.iter().flat_map(|p| p.iter().map(|&c| c as f32)))
            .collect();
        let mut out = json!({ "triangles": tri, "total": m.triangles.len(), "bounds": m.bounds(),
            "solid": solid.is_some(),
            "volume": {"drawn": marcam::carry::mesh_volume(&m), "simulated": sampled_volume} });
        if opts["stl"].as_bool() == Some(true) {
            out["stl"] = json!(b64(&marcam::carry_mesh::to_stl(
                &m,
                "marcam: the stock a setup starts with"
            )));
        }
        out
    }

    /// (Indexed 3D roughing's angle search, across the page's workers) the turns whose depths
    /// it needs for `opts.n` angles: `{keys}` (tenths of a degree).
    pub fn gap_keys(opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        json!({ "keys": marcam::gap_keys(o["n"].as_u64().unwrap_or(0) as u32) })
    }

    /// The depths at `opts.keys` for tool `opts.tool` in setup `opts.setup`: `{depths}`.
    pub fn gap_depths(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let keys: Vec<i64> = opts["keys"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        let tool = opts["tool"].as_u64().unwrap_or(0) as u32;
        match marcam::indexed_gap_depths(&job, mesh.as_ref(), tool, &keys) {
            Ok(d) => json!({ "depths": d }),
            Err(e) => err(e),
        }
    }

    /// The turns the fine search needs, given the coarse ones' `opts.depths` at `opts.keys`:
    /// `{keys}` (those not given).
    pub fn gap_fine_keys(opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let at = depths_at(&o);
        let n = o["n"].as_u64().unwrap_or(0) as u32;
        if marcam::gap_keys(n).iter().any(|k| !at.contains_key(k)) {
            return err("gap_fine_keys: depths missing");
        }
        let keys: Vec<i64> = marcam::gap_fine_keys(n, |k| at[&k])
            .into_iter()
            .filter(|k| !at.contains_key(k))
            .collect();
        json!({ "keys": keys })
    }

    fn depths_at(o: &Value) -> std::collections::HashMap<i64, f64> {
        let nums = |k: &str| -> Vec<f64> {
            o[k].as_array()
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default()
        };
        nums("keys")
            .into_iter()
            .map(|k| k as i64)
            .zip(nums("depths"))
            .collect()
    }

    /// The `opts.n` angles from the depths `opts.depths` at `opts.keys`: `{angles}`.
    pub fn gap_pick(opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let at = depths_at(&o);
        let n = o["n"].as_u64().unwrap_or(0) as u32;
        // (a depth missing: the planner finds the angles itself)
        let missing = |k: &i64| !at.contains_key(k);
        if marcam::gap_keys(n).iter().any(missing)
            || marcam::gap_fine_keys(n, |k| at.get(&k).copied().unwrap_or(f64::INFINITY))
                .iter()
                .any(missing)
        {
            return err("gap_pick: depths missing");
        }
        json!({ "angles": marcam::gap_pick(n, |k| at[&k]) })
    }

    /// Oriented mesh triangles (flattened xyz, f32) for display, thinned to about
    /// `max_triangles` (`opts`, default 200000).
    pub fn mesh_triangles(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        // (a project with one of the person's tools reads only with their libraries)
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        // (Mar's "they just snap back": without `opts.setup` this drew the first setup's part
        // in every setup, so a part moved in setup 2 never moved on screen)
        let job = match with_setup(&opts, || job_plain(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let m = match parse_mesh(&job, mesh) {
            Ok(Some(m)) => m,
            Ok(None) => return err("no mesh given"),
            Err(e) => return err(e),
        };
        let max = opts["max_triangles"].as_u64().unwrap_or(200_000).max(1) as usize;
        let thinned = thin_for_display(&m.triangles, max);
        let tri: Vec<f32> = thinned
            .as_deref()
            .unwrap_or(&m.triangles)
            .iter()
            .flat_map(|t| t.iter().flat_map(|p| p.iter().map(|&c| c as f32)))
            .collect();
        // (where it turns about, for Center on axis: a part round, or the same every k-th of a
        // turn (an impeller's blades), its centroid; else none, its box's middle)
        json!({ "triangles": tri, "total": m.triangles.len(), "thinned": thinned.is_some(), "bounds": m.bounds(), "axis": m.turning_axis().or_else(|| m.round_axis()) })
    }

    /// Where a display cell's vertices merge: the point nearest the mean `m` that the
    /// quadric `q` (the planes of the cell's triangles, area-weighted: a2 ab ac ad b2 bc bd c2 cd
    /// d2) holds least, through its eigenvectors (Jacobi), the flat directions (eigenvalue
    /// under 1/1000 of the largest) left at the mean: a corner of three planes is found, an edge
    /// of two kept, a flat or curved patch left at its mean. Off its cell (`lo`, `cell`, with a
    /// quarter of a cell's play), the mean.
    #[allow(clippy::needless_range_loop)] // Jacobi rotations index rows and columns
    fn cell_point(q: &[f64; 10], m: [f64; 3], lo: [f64; 3], cell: f64) -> [f64; 3] {
        let mut a = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let g = [
            a[0][0] * m[0] + a[0][1] * m[1] + a[0][2] * m[2] + q[3],
            a[1][0] * m[0] + a[1][1] * m[1] + a[1][2] * m[2] + q[6],
            a[2][0] * m[0] + a[2][1] * m[1] + a[2][2] * m[2] + q[8],
        ];
        let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for _ in 0..12 {
            let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
            if off < 1e-30 {
                break;
            }
            for (p, r) in [(0, 1), (0, 2), (1, 2)] {
                if a[p][r].abs() < 1e-300 {
                    continue;
                }
                let th = (a[r][r] - a[p][p]) / (2.0 * a[p][r]);
                let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
                let t = if th == 0.0 { 1.0 } else { t };
                let (c, s) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
                for k in 0..3 {
                    let (akp, akr) = (a[k][p], a[k][r]);
                    a[k][p] = c * akp - s * akr;
                    a[k][r] = s * akp + c * akr;
                }
                for k in 0..3 {
                    let (apk, ark) = (a[p][k], a[r][k]);
                    a[p][k] = c * apk - s * ark;
                    a[r][k] = s * apk + c * ark;
                }
                for row in v.iter_mut() {
                    let (vp, vr) = (row[p], row[r]);
                    row[p] = c * vp - s * vr;
                    row[r] = s * vp + c * vr;
                }
            }
        }
        let lam = [a[0][0], a[1][1], a[2][2]];
        let top = lam.iter().fold(0.0f64, |x, &y| x.max(y));
        if top <= 0.0 {
            return m;
        }
        let mut x = m;
        for i in 0..3 {
            if lam[i] > 1e-3 * top {
                let e = [v[0][i], v[1][i], v[2][i]];
                let f = (e[0] * g[0] + e[1] * g[1] + e[2] * g[2]) / lam[i];
                for k in 0..3 {
                    x[k] -= f * e[k];
                }
            }
        }
        let play = 0.25 * cell;
        if (0..3).all(|k| x[k].is_finite() && x[k] >= lo[k] - play && x[k] <= lo[k] + cell + play) {
            x
        } else {
            m
        }
    }

    /// A mesh of more than `max` triangles made coarser for display: its vertices merged
    /// within the cells of a grid (each cell's vertices at their mean), the cell grown until at
    /// most `max` triangles are left. The surface stays whole: keeping every n-th triangle
    /// instead striped a fine mesh with holes (a STEP part at its 0.01 mm chord: 440 000
    /// slivers, drawn a third of them). `None` when it has no more than `max` already.
    pub(crate) fn thin_for_display(
        tris: &[[[f64; 3]; 3]],
        max: usize,
    ) -> Option<Vec<[[f64; 3]; 3]>> {
        use std::collections::{HashMap, HashSet};
        if tris.len() <= max {
            return None;
        }
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let area: f64 = tris
            .iter()
            .map(|[a, b, c]| {
                let (u, v) = (sub(*b, *a), sub(*c, *a));
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
            })
            .sum();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let diag = (0..3)
            .map(|k| (hi[k] - lo[k]).powi(2))
            .sum::<f64>()
            .sqrt()
            .max(1e-9);
        // about two triangles a cell of the surface to start with
        let mut cell = (2.0 * area / max as f64).sqrt().max(diag * 1e-6);
        for _ in 0..64 {
            let mut ids: HashMap<[i64; 3], usize> = HashMap::new();
            let mut sums: Vec<([f64; 3], f64)> = Vec::new();
            let mut kept: Vec<[usize; 3]> = Vec::new();
            let mut seen = HashSet::new();
            for t in tris {
                let c = t.map(|p| {
                    let key = [0, 1, 2].map(|k| ((p[k] - lo[k]) / cell).floor() as i64);
                    let id = *ids.entry(key).or_insert_with(|| {
                        sums.push(([0.0; 3], 0.0));
                        sums.len() - 1
                    });
                    let s = &mut sums[id];
                    for (a, b) in s.0.iter_mut().zip(p) {
                        *a += b;
                    }
                    s.1 += 1.0;
                    id
                });
                if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
                    continue;
                }
                let mut key = c;
                key.sort_unstable();
                if seen.insert(key) {
                    kept.push(c);
                }
            }
            if kept.len() <= max {
                // each cell's point where the planes of its triangles meet (its quadric's
                // least, Lindstrom's clustering), not their corners' mean: a mean pulled a sharp
                // edge's points in, so a blade's edge showed ragged (Mar's impeller)
                let mean: Vec<[f64; 3]> = sums.iter().map(|(s, n)| s.map(|x| x / n)).collect();
                let mut quad = vec![[0.0f64; 10]; sums.len()];
                for t in tris {
                    let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
                    let n = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if l.is_nan() || l <= 0.0 {
                        continue;
                    }
                    let [a, b, c] = n.map(|x| x / l);
                    let d = -(a * t[0][0] + b * t[0][1] + c * t[0][2]);
                    let w = 0.5 * l;
                    let q = [
                        a * a,
                        a * b,
                        a * c,
                        a * d,
                        b * b,
                        b * c,
                        b * d,
                        c * c,
                        c * d,
                        d * d,
                    ];
                    for p in t {
                        let key = [0, 1, 2].map(|k| ((p[k] - lo[k]) / cell).floor() as i64);
                        let id = ids[&key];
                        for (x, y) in quad[id].iter_mut().zip(q) {
                            *x += w * y;
                        }
                    }
                }
                let mut at = mean.clone();
                for (key, &id) in &ids {
                    let lo_c = [0, 1, 2].map(|k| lo[k] + key[k] as f64 * cell);
                    at[id] = cell_point(&quad[id], mean[id], lo_c, cell);
                }
                return Some(kept.iter().map(|c| c.map(|i| at[i])).collect());
            }
            cell *= 1.25;
        }
        None
    }

    // ------------------------------------------------------------ playback sessions

    enum Session {
        Rotary(sim::Playback),
        Xyz(sim3::Playback3),
        /// A rotary job played on its stock in 3D (`opts.solid`): see
        /// [`marcam::solid_play`].
        Solid(Box<marcam::solid_play::SolidPlayback>),
    }

    /// Tiles of the stock's surface as JSON: each its key, vertices and triangles (base64).
    fn tiles_json(tiles: Vec<marcam::solid_play::Tile>) -> Vec<Value> {
        tiles
            .into_iter()
            .map(|t| {
                let idx: Vec<u8> = t
                    .mesh
                    .indices
                    .iter()
                    .flat_map(|i| i.to_le_bytes())
                    .collect();
                let mut o = json!({"key": t.key, "positions": f32s(&t.mesh.positions), "indices": b64(&idx), "ops": u16s(&t.mesh.ops)});
                // (the surface's own normals, for the shading: zero where none)
                if !t.mesh.normals.is_empty() {
                    o["shade"] = json!(f32s(&t.mesh.normals));
                }
                o
            })
            .collect()
    }

    /// Cell size for a block: `opts.cell`, else about 240 cells along its longer side.
    /// The resolution asked for: a preset (`res`: coarse, normal, fine, ultra; default normal)
    /// with `dx` / `na` / `cell` overriding it.
    fn preset_of(opts: &Value) -> sim::Resolution {
        opts["res"]
            .as_str()
            .and_then(sim::Resolution::preset)
            .unwrap_or_else(|| sim::Resolution::preset("normal").expect("built in"))
    }

    /// Rotary grid: (dx mm, cells around).
    fn rotary_res(opts: &Value) -> (f64, usize) {
        let r = preset_of(opts);
        (
            opts["dx"].as_f64().unwrap_or(r.dx).max(0.005),
            (opts["na"].as_u64().map_or(r.na, |v| v as usize)).clamp(8, 8192),
        )
    }

    /// 3-axis cell size (mm) for a block.
    fn cell_for(sb: &StockBox, opts: &Value) -> f64 {
        opts["cell"]
            .as_f64()
            .unwrap_or_else(|| preset_of(opts).cell_for(sb))
            .max(0.005)
    }

    /// Cell visits a second the simulation makes in a browser (measured on the knob: a little
    /// under the native rate on one thread): rotary grids, block heightmaps. These estimate a
    /// playback; the batch simulation (`simulate`) takes about twice as long (the job twice,
    /// and the collision check).
    const BROWSER_RATE_ROTARY: f64 = 34e6;
    const BROWSER_RATE_XYZ: f64 = 170e6;
    const BATCH_FACTOR: f64 = 2.0;
    const PLAYBACK: f64 = 1.0;
    /// Longest simulation started (seconds in a browser, estimated): past it the grid is
    /// refused with the finest preset that fits (`opts.max_seconds` lowers it).
    pub const SIM_MAX_SECONDS: f64 = 600.0;

    /// About how long simulating `tps` takes in a browser at `opts`' resolution (seconds).
    fn sim_seconds(
        job: &Job,
        tps: &[Toolpath],
        mesh: Option<&Mesh>,
        opts: &Value,
    ) -> Result<f64, String> {
        let cutters = cutters_of(job);
        if let Some(sb) = job.stock_box {
            let cell = cell_for(&sb, opts);
            let step = (cell * 0.5).min(0.1);
            let w = sim3::work_estimate3(
                cell,
                sb.min[2],
                sb.max[2],
                &sim3::segments3(tps),
                &cutters,
                step,
            );
            return Ok(w / BROWSER_RATE_XYZ);
        }
        let (dx, na) = rotary_res(opts);
        let g = marcam::sim_grid(job, mesh, dx, na).map_err(|e| e.to_string())?;
        let w = sim::work_estimate(
            g,
            job.stock.radius,
            &sim::segments(tps),
            &cutters,
            (dx * 2.0).min(0.1),
        );
        Ok(w / BROWSER_RATE_ROTARY)
    }

    fn fmt_seconds(s: f64) -> String {
        if s < 90.0 {
            format!("{} s", s.ceil().max(1.0))
        } else if s < 5400.0 {
            format!("{} min", (s / 60.0).round())
        } else {
            format!("{:.1} h", s / 3600.0)
        }
    }

    /// Why the simulation is not started at `opts`' resolution (too long), with the finest
    /// preset that would do: None to go on.
    fn too_slow(
        job: &Job,
        tps: &[Toolpath],
        mesh: Option<&Mesh>,
        opts: &Value,
        factor: f64,
    ) -> Option<String> {
        let max = opts["max_seconds"].as_f64().unwrap_or(SIM_MAX_SECONDS);
        let s = factor * sim_seconds(job, tps, mesh, opts).ok()?;
        if s <= max {
            return None;
        }
        let at = |res: &str| {
            let mut o = opts.clone();
            if let Some(m) = o.as_object_mut() {
                m.remove("dx");
                m.remove("na");
                m.remove("cell");
                m.insert("res".into(), json!(res));
            }
            sim_seconds(job, tps, mesh, &o).ok().map(|t| factor * t)
        };
        let fits = ["ultra", "fine", "normal", "coarse"]
            .into_iter()
            .find_map(|r| at(r).filter(|&t| t <= max).map(|t| (r, t)));
        let what = opts["res"]
            .as_str()
            .filter(|_| opts["dx"].is_null() && opts["cell"].is_null())
            .unwrap_or("this resolution");
        Some(match fits {
            Some((r, t)) => format!(
                "simulating this job at {what} would take about {} (longer than {}): choose {r} (about {})",
                fmt_seconds(s), fmt_seconds(max), fmt_seconds(t)
            ),
            None => format!(
                "simulating this job would take about {} even at coarse (longer than {}): it has too many moves to simulate",
                fmt_seconds(at("coarse").unwrap_or(s)), fmt_seconds(max)
            ),
        })
    }

    /// The simulation grid a document gets at a resolution, without running it: cells and
    /// rough memory (engine and 3D display), so hosts can warn before very fine grids.
    pub fn sim_grid(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mb = |b: f64| (b / 1048576.0 * 10.0).round() / 10.0;
        // `estimate`: also how long it would take (it plans the job, from the plan cache when
        // planned already), and at each preset
        let timing = |job: &Job, mesh: Option<&Mesh>| -> Value {
            if opts["estimate"] != true {
                return Value::Null;
            }
            let Ok(tps) = plan_for_sim(job, mesh, &opts) else {
                return Value::Null;
            };
            let at = |res: &str| {
                let mut o = opts.clone();
                if let Some(m) = o.as_object_mut() {
                    m.remove("dx");
                    m.remove("na");
                    m.remove("cell");
                    m.insert("res".into(), json!(res));
                }
                sim_seconds(job, &tps, mesh, &o).ok()
            };
            json!({
                "seconds": sim_seconds(job, &tps, mesh, &opts).ok(),
                "max_seconds": SIM_MAX_SECONDS,
                "batch_factor": BATCH_FACTOR,
                "presets": {"coarse": at("coarse"), "normal": at("normal"), "fine": at("fine"), "ultra": at("ultra")},
            })
        };
        if let Some(sb) = job.stock_box {
            let cell = cell_for(&sb, &opts);
            let nx = (((sb.max[0] - sb.min[0]) / cell).ceil() as usize).max(2);
            let ny = (((sb.max[1] - sb.min[1]) / cell).ceil() as usize).max(2);
            let cells = nx * ny;
            let mesh = parse_mesh(&job, mesh).ok().flatten();
            return json!({
                "kind": "xyz", "cell": cell, "nx": nx, "ny": ny, "cells": cells,
                "engine_mb": mb(cells as f64 * 18.0), "display_mb": mb(cells as f64 * 48.0),
                "too_large": cells > sim::MAX_CELLS, "max_cells": sim::MAX_CELLS,
                "time": timing(&job, mesh.as_ref()),
            });
        }
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let (dx, na) = rotary_res(&opts);
        match marcam::sim_grid(&job, mesh.as_ref(), dx, na) {
            Ok(g) => json!({
                "kind": "rotary", "dx": g.dx, "na": g.na, "nx": g.nx, "cells": g.len(),
                "engine_mb": mb(g.len() as f64 * 18.0), "display_mb": mb(g.len() as f64 * 48.0),
                "too_large": g.len() > sim::MAX_CELLS, "max_cells": sim::MAX_CELLS,
                "time": timing(&job, mesh.as_ref()),
            }),
            Err(e) => err(e),
        }
    }

    fn grid_xyz(hm: &sim3::Heightmap3) -> Value {
        json!({"x0": hm.x0, "y0": hm.y0, "cell": hm.cell, "nx": hm.nx, "ny": hm.ny})
    }

    /// The operation markers of planned programs, as the playback legend lists them.
    fn ops_of(tps: &[Toolpath]) -> Vec<Value> {
        let mut ops = Vec::new();
        for (p, tp) in tps.iter().enumerate() {
            for m in &tp.moves {
                if let marcam::Move::Operation { id, kind, .. } = m {
                    ops.push(json!({"id": id, "tag": id + 1, "kind": kind, "program": tp.name, "program_index": p}));
                }
            }
        }
        ops
    }

    fn cutters_of(job: &Job) -> impl Fn(u32) -> Option<marcam::dropcutter::Cutter> + '_ {
        move |t| marcam::tool_cutter(job, t)
    }

    /// Batch simulation of a 3-axis (box stock) job: the block after each program.
    fn simulate_xyz(
        job: &Job,
        tps: &[Toolpath],
        mesh: Option<&Mesh>,
        sb: &StockBox,
        opts: &Value,
    ) -> Value {
        // (the engine's, shared with the command line's `simulate`)
        let res = match marcam::simulate_block_job(
            job,
            tps,
            mesh,
            cell_for(sb, opts),
            marcam::sim::DEVIATION_TOL,
        ) {
            Ok(r) => r,
            Err(e) => return err(e.to_string()),
        };
        let stocks: Vec<Value> = res
            .programs
            .into_iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "collisions": p.collision,
                    "samples": p.stats.samples,
                    "cells_cut": p.stats.cells_cut,
                    "rapid_hits": p.stats.rapid_hits.len(),
                    "rapid_grazes": p.stats.rapid_grazes.len(),
                    // (which moves, as `simulate`'s: the results' entries go to them in the
                    // playback, and the status line and a download's question count them)
                    "rapid_moves": p.stats.rapid_hits.iter().take(200).collect::<Vec<_>>(),
                    "graze_moves": p.stats.rapid_grazes.iter().take(200).collect::<Vec<_>>(),
                    "max_left": p.deviation.max_left,
                    "mean_left": p.deviation.mean_left,
                    "max_gouge": p.deviation.max_gouge,
                    "gouge_cells": p.deviation.gouge_cells,
                    "feature_cells": p.deviation.feature_cells,
                    "z": p.z,
                })
            })
            .collect();
        let (hm, part) = (res.stock, res.part);
        json!({
            "kind": "xyz",
            "grid": grid_xyz(&hm),
            "stock_box": sb,
            "part": part.iter().map(|p| p.map(|v| v as f32)).collect::<Vec<_>>(),
            "stocks": stocks,
        })
    }

    /// A playback path point: machine tip [x, y, z], A, rapid, tool, operation tag. Rotary
    /// moves have the tool on the centreline (y 0, z = radius).
    fn path_point(sg: &sim::Segment) -> [f32; 7] {
        let (y, z, a) = match sg.index_a {
            Some(a) => (sg.to[1], sg.to[2], a),
            None => (0.0, sg.to[1], sg.to[2]),
        };
        [
            sg.to[0] as f32,
            y as f32,
            z as f32,
            a as f32,
            f32::from(u8::from(sg.rapid)),
            sg.tool.unwrap_or(0) as f32,
            sg.op as f32,
        ]
    }

    /// Machine time (seconds, from the start of the job) at the end of each segment: each
    /// program posted for `machine` and estimated line by line (the post's line of each move),
    /// the programs one after the other. Tool changes, dwells and the like go with the move
    /// after them.
    fn segment_times(
        tps: &[Toolpath],
        segs: &[sim::Segment],
        machine: &MachineProfile,
    ) -> Vec<f32> {
        let dy = marcam::estimate::Dynamics::from_profile(machine);
        let mut offset = 0.0;
        // per program: the time up to and including each move, and its total
        let mut upto: Vec<Vec<f64>> = Vec::with_capacity(tps.len());
        let mut start: Vec<f64> = Vec::with_capacity(tps.len());
        for tp in tps {
            let (text, _, lines) = marcam::post::post_lines(tp, &machine.post);
            let est = marcam::estimate::estimate_gcode(&text, &dy);
            let mut cum = vec![0.0; est.per_line.len() + 1];
            for (i, t) in est.per_line.iter().enumerate() {
                cum[i + 1] = cum[i] + t;
            }
            upto.push(lines.iter().map(|&l| cum[l.min(cum.len() - 1)]).collect());
            start.push(offset);
            offset += est.total_s;
        }
        segs.iter()
            .map(|sg| {
                let p = sg.program as usize;
                let t = upto
                    .get(p)
                    .and_then(|u| u.get(sg.move_index))
                    .copied()
                    .unwrap_or(0.0);
                (start.get(p).copied().unwrap_or(0.0) + t) as f32
            })
            .collect()
    }

    /// The machine a playback is timed for: `opts.machine` (an id or a profile), else the
    /// job's, else the Z1.
    fn playback_machine(opts: &Value, job: &Job) -> MachineProfile {
        let text = match &opts["machine"] {
            Value::String(s) => s.clone(),
            Value::Object(_) => opts["machine"].to_string(),
            _ => String::new(),
        };
        parse_machine(&text, Some(job))
            .or_else(|_| parse_machine("", Some(job)))
            .unwrap_or_else(|_| profiles::builtin_machine("makera-z1-4axis").expect("built in"))
    }

    /// Open a 3-axis playback: like [`sim_open`], on the block.
    fn sim_open_xyz(
        job: &Job,
        tps: &[Toolpath],
        sb: &StockBox,
        opts: &Value,
        job_json: &str,
        machine: &MachineProfile,
    ) -> Value {
        let hm = sim3::Heightmap3::of_job(job, sb, cell_for(sb, opts));
        if hm.z.len() > sim::MAX_CELLS {
            return err(format!(
                "simulation grid too fine: {} cells (limit {})",
                hm.z.len(),
                sim::MAX_CELLS
            ));
        }
        let grid = grid_xyz(&hm);
        // a bar lying in the vise: each row's top to start from (the page's mirror too)
        let rows: Option<Vec<f64>> = job
            .stock_axis
            .map(|_| (0..hm.ny).map(|j| hm.z[j * hm.nx]).collect());
        // (a bar standing up, or a cut piece carried in: rows are not enough) every cell's top
        // to start from
        let stock_start = (job.carried.is_some() || job.stock_axis.is_some())
            .then(|| f32s(&hm.z.iter().map(|&v| v as f32).collect::<Vec<f32>>()));
        let step = (hm.cell * 0.5).min(0.1);
        let pb = sim3::Playback3::new(hm, tps, &cutters_of(job), step);
        let mut path = Vec::with_capacity(pb.len() * 7);
        for sg in &pb.segments {
            path.extend_from_slice(&path_point(sg));
        }
        let first_seg_of_program: Vec<usize> = (0..tps.len())
            .map(|p| {
                pb.segments
                    .iter()
                    .position(|s| s.program as usize == p)
                    .unwrap_or(pb.len())
            })
            .collect();
        let out = json!({
            "kind": "xyz",
            "grid": grid,
            "stock_box": sb,
            "stock_rows": rows,
            "stock_start": stock_start,
            "segments": pb.len(),
            "program_starts": first_seg_of_program,
            "path": f32s(&path),
            "moves": f32s(&pb.segments.iter().map(|s| s.move_index as f32).collect::<Vec<f32>>()),
            "times": f32s(&segment_times(tps, &pb.segments, machine)),
            "ops": ops_of(tps),
            "project_ops": with_setup(opts, || op_ids_and_colors(job_json)).map(|(ids, colors)| visible_ops(ids, colors, opts)),
            "tools": job.tools,
        });
        SESSION.with(|s| *s.borrow_mut() = Some(Session::Xyz(pb)));
        out
    }

    thread_local! {
        static SESSION: std::cell::RefCell<Option<Session>> = const { std::cell::RefCell::new(None) };
        static GPU_SESSION: std::cell::RefCell<Option<GpuSession>> = const { std::cell::RefCell::new(None) };
    }

    /// What `gpu_stats` needs to turn the browser's GPU keys into a report.
    #[allow(clippy::large_enum_variant)]
    enum GpuSession {
        Rotary {
            start: sim::RadialMap,
            part: sim::Part,
            x_range: (f64, f64),
            intended: std::collections::HashSet<u16>,
        },
        Block {
            start: sim3::Heightmap3,
            zbase: f64,
            part: Vec<Option<f64>>,
            intended: std::collections::HashSet<u16>,
        },
    }

    fn u32s(v: &[u32]) -> String {
        b64(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
    }

    /// Inputs for the browser's WebGPU stock simulation (web/gpu/stamp.wgsl) at the asked-for
    /// resolution: the tool positions (`words`, 16 u32 each), where each segment's and each
    /// program's positions start, which segments are rapids, the starting keys, the grid and
    /// the part map. An error means "use the CPU" (indexed 3+1 moves, more than 255
    /// operations, too large a grid).
    pub fn gpu_open(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let cutters = cutters_of(&job);
        let intended = marcam::intended_tags(&job, &tps);
        let names: Vec<&str> = tps.iter().map(|t| t.name.as_str()).collect();
        let pack = |input: &marcam::gpu_input::GpuInput| {
            json!({
                "words": u32s(&input.words),
                "positions": input.len(),
                "seg_start": u32s(&input.seg_start),
                "seg_rapid": b64(&input.seg_rapid.iter().map(|&r| u8::from(r)).collect::<Vec<u8>>()),
                "prog_seg": input.prog_seg,
            })
        };
        if let Some(sb) = job.stock_box {
            let hm = sim3::Heightmap3::of_job(&job, &sb, cell_for(&sb, &opts));
            if hm.z.len() > sim::MAX_CELLS {
                return err("simulation grid too fine");
            }
            let step = (hm.cell * 0.5).min(0.1);
            let input = match marcam::gpu_input::block(&hm, &tps, &cutters, step) {
                Ok(i) => i,
                Err(e) => return err(e),
            };
            let part = mesh
                .as_ref()
                .map(|m| sim3::part_top(&hm, m))
                .unwrap_or_else(|| vec![None; hm.z.len()]);
            let keys = marcam::gpu_input::block_keys(&hm, input.zbase);
            let out = json!({
                "kind": "xyz",
                "grid": grid_xyz(&hm),
                "zbase": input.zbase,
                "stock_box": sb,
                "keys": u32s(&keys),
                "input": pack(&input),
                "programs": names,
                "part": part.iter().map(|p| p.map(|v| v as f32)).collect::<Vec<_>>(),
            });
            GPU_SESSION.with(|g| {
                *g.borrow_mut() = Some(GpuSession::Block {
                    start: hm,
                    zbase: input.zbase,
                    part,
                    intended,
                })
            });
            return out;
        }
        let (dx, na) = rotary_res(&opts);
        let res = match simulate_job(&job, &[], mesh.as_ref(), dx, na, marcam::sim::DEVIATION_TOL) {
            Ok(r) => r,
            Err(e) => return err(e),
        };
        let grid = res.stock.grid;
        let input = match marcam::gpu_input::rotary(grid, &tps, &cutters, (dx * 2.0).min(0.1)) {
            Ok(i) => i,
            Err(e) => return err(e),
        };
        let start = sim::RadialMap::of_job(grid, &job);
        let keys = marcam::gpu_input::rotary_keys(&start);
        let x_range = match (mesh.as_ref().and_then(|m| m.bounds()), &job.part.profile) {
            (Some((lo, hi)), _) => (lo[0], hi[0]),
            (None, Some(p)) => {
                let g = marcam::geom::RevolvedProfile::new(p, job.stock.radius);
                (g.x_min(), g.x_max())
            }
            _ => (grid.x0, grid.x0 + grid.dx * grid.nx as f64),
        };
        let out = json!({
            "kind": "rotary",
            "grid": {"x0": grid.x0, "dx": grid.dx, "nx": grid.nx, "na": grid.na},
            "stock_radius": job.stock.radius,
            "keys": u32s(&keys),
            "input": pack(&input),
            "programs": names,
            "part": res.part.center.r,
        });
        GPU_SESSION.with(|g| {
            *g.borrow_mut() = Some(GpuSession::Rotary {
                start,
                part: res.part,
                x_range,
                intended,
            })
        });
        out
    }

    /// The report for one program's stock as the GPU left it: `keys` (u32 little-endian, as
    /// read back) after the program; `opts` {rapid_hits}.
    pub fn gpu_stats(opts: &str, keys: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let keys: Vec<u32> = keys
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        GPU_SESSION.with(|g| {
            let g = g.borrow();
            let Some(sess) = g.as_ref() else {
                return err("no GPU session (call gpu_open)");
            };
            let dev = match sess {
                GpuSession::Rotary {
                    start,
                    part,
                    x_range,
                    intended,
                } => {
                    if keys.len() != start.r.len() {
                        return err("keys do not match the grid");
                    }
                    let mut st = start.clone();
                    marcam::gpu_input::rotary_from_keys(
                        &mut st,
                        &marcam::gpu_input::rotary_keys(start),
                        &keys,
                    );
                    sim::deviation_with(
                        &st,
                        part,
                        x_range.0,
                        x_range.1,
                        marcam::sim::DEVIATION_TOL,
                        &|t| intended.contains(&t),
                    )
                }
                GpuSession::Block {
                    start,
                    zbase,
                    part,
                    intended,
                } => {
                    if keys.len() != start.z.len() {
                        return err("keys do not match the grid");
                    }
                    let mut hm = start.clone();
                    marcam::gpu_input::block_from_keys(
                        &mut hm,
                        *zbase,
                        &marcam::gpu_input::block_keys(start, *zbase),
                        &keys,
                    );
                    sim3::deviation3_with(&hm, part, marcam::sim::DEVIATION_TOL, &|t| {
                        intended.contains(&t)
                    })
                }
            };
            json!({
                "max_left": dev.max_left,
                "mean_left": dev.mean_left,
                "max_gouge": dev.max_gouge,
                "gouge_cells": dev.gouge_cells,
                "feature_cells": dev.feature_cells,
                "rapid_hits": opts["rapid_hits"].as_u64().unwrap_or(0),
                "rapid_grazes": opts["rapid_grazes"].as_u64().unwrap_or(0),
            })
        })
    }

    /// Standard base64 of raw bytes (typed arrays travel this way: 4/3 the size of the data).
    pub fn b64(bytes: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for c in bytes.chunks(3) {
            let n = (c[0] as u32) << 16
                | (*c.get(1).unwrap_or(&0) as u32) << 8
                | *c.get(2).unwrap_or(&0) as u32;
            for k in 0..4 {
                if k <= c.len() {
                    out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    fn f32s(v: &[f32]) -> String {
        b64(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
    }

    fn u16s(v: &[u16]) -> String {
        b64(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
    }

    /// Open a material-removal playback of the whole job. `opts`: `{"dx", "na", "libraries"}`.
    /// Returns the grid, the part map, the operations, the tools and every segment's end point
    /// (`path`: f32 [x, y, z, a, rapid, tool, op] per segment, base64: machine tool tip and A).
    pub fn sim_open(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let (dx, na) = rotary_res(&opts);
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let machine = playback_machine(&opts, &job);
        // `path_only`: the moves and their times, no stock (a playback of the toolpath alone)
        if opts["path_only"] == true {
            // (a stock playback open before is not needed any more)
            SESSION.with(|s| *s.borrow_mut() = None);
            let segs = if job.stock_box.is_some() {
                sim3::segments3(&tps)
            } else {
                sim::segments(&tps)
            };
            let mut path = Vec::with_capacity(segs.len() * 7);
            for sg in &segs {
                path.extend_from_slice(&path_point(sg));
            }
            let starts: Vec<usize> = (0..tps.len())
                .map(|p| {
                    segs.iter()
                        .position(|s| s.program as usize == p)
                        .unwrap_or(segs.len())
                })
                .collect();
            return json!({
                "kind": if job.stock_box.is_some() { "xyz" } else { "rotary" },
                "path_only": true,
                "stock_radius": job.stock.radius,
                "stock_box": job.stock_box,
                "segments": segs.len(),
                "program_starts": starts,
                "path": f32s(&path),
                "moves": f32s(&segs.iter().map(|s| s.move_index as f32).collect::<Vec<f32>>()),
                "times": f32s(&segment_times(&tps, &segs, &machine)),
                "ops": ops_of(&tps),
                "project_ops": with_setup(&opts, || op_ids_and_colors(job_json)).map(|(ids, colors)| visible_ops(ids, colors, &opts)),
                "tools": job.tools,
            });
        }
        if let Some(why) = too_slow(&job, &tps, mesh.as_ref(), &opts, PLAYBACK) {
            return json!({"error": why, "too_slow": true});
        }
        if let Some(sb) = job.stock_box {
            return sim_open_xyz(&job, &tps, &sb, &opts, job_json, &machine);
        }
        // (the stock in 3D: a bar's own, not one carried in)
        if opts["solid"] == true && job.carried.is_none() {
            let r = job.stock.radius;
            let cells = (2.0 * r) * (2.0 * r) * job.stock.length.max(1.0);
            // (the rays' spacing by the simulation grid chosen: Normal by the bar's size, at
            // least 0.3 mm; Coarse 0.6, Fine 0.25, Ultra 0.2; a custom grid its X cell's
            // spacing, at least 0.15)
            let auto = (cells / 3.0e6).cbrt().max(0.3);
            let h = opts["solid_h"]
                .as_f64()
                .unwrap_or_else(|| match opts["res"].as_str() {
                    Some("coarse") => auto.max(0.6),
                    Some("fine") => auto.min(0.25).max((cells / 12.0e6).cbrt()),
                    Some("ultra") => auto.min(0.2).max((cells / 24.0e6).cbrt()),
                    Some(_) => auto,
                    None => opts["dx"].as_f64().map_or(auto, |dx| dx.max(0.15)),
                });
            let mut pb = marcam::solid_play::SolidPlayback::new(&job, &tps, h, &|t| {
                marcam::left3d::solid(&job, t)
            });
            // (the memory its snapshots may hold: the page's, by the device's memory)
            if let Some(mb) = opts["snapshot_mb"].as_f64() {
                pb.set_cap((mb.max(0.0) * 1048576.0) as usize);
            }
            let mut path = Vec::with_capacity(pb.segments.len() * 7);
            for sg in &pb.segments {
                path.extend_from_slice(&path_point(sg));
            }
            let starts: Vec<usize> = (0..tps.len())
                .map(|p| {
                    pb.segments
                        .iter()
                        .position(|s| s.program as usize == p)
                        .unwrap_or(pb.segments.len())
                })
                .collect();
            let tiles = tiles_json(pb.take_dirty());
            let out = json!({
                "kind": "rotary",
                "solid": { "h": pb.h(), "tiles": tiles, "cost": pb.total_cost(), "snapshots_wanted": pb.snapshots_wanted() },
                "stock_radius": job.stock.radius,
                "segments": pb.segments.len(),
                "program_starts": starts,
                "path": f32s(&path),
                "moves": f32s(&pb.segments.iter().map(|s| s.move_index as f32).collect::<Vec<f32>>()),
                "times": f32s(&segment_times(&tps, &pb.segments, &machine)),
                "ops": ops_of(&tps),
                "project_ops": with_setup(&opts, || op_ids_and_colors(job_json)).map(|(ids, colors)| visible_ops(ids, colors, &opts)),
                "tools": job.tools,
            });
            SESSION.with(|s| *s.borrow_mut() = Some(Session::Solid(Box::new(pb))));
            return out;
        }
        // grid and part map exactly as the batch simulation builds them
        let res = match simulate_job(&job, &[], mesh.as_ref(), dx, na, marcam::sim::DEVIATION_TOL) {
            Ok(r) => r,
            Err(e) => return err(e),
        };
        let grid = res.stock.grid;
        let cutters = |t: u32| {
            job.tool(t)
                .and_then(|d| marcam::cutter_for(t, d.shape).ok())
        };
        let start = sim::RadialMap::of_job(grid, &job);
        // (Mar's carry-through: the playback of a setup taking the cut piece of the one before
        // started from a fresh bar on screen) what it starts from, when not the bar as it
        // comes: the page's mirror starts from it
        let stock_start = job.carried.is_some().then(|| f32s(&start.r));
        let pb = sim::Playback::new(start, &tps, &cutters, (dx * 2.0).min(0.1));
        let mut path = Vec::with_capacity(pb.len() * 7);
        for sg in &pb.segments {
            path.extend_from_slice(&path_point(sg));
        }
        let mut ops = Vec::new();
        for (p, tp) in tps.iter().enumerate() {
            for m in &tp.moves {
                if let marcam::Move::Operation { id, kind, .. } = m {
                    ops.push(json!({"id": id, "tag": id + 1, "kind": kind, "program": tp.name, "program_index": p}));
                }
            }
        }
        let first_seg_of_program: Vec<usize> = (0..tps.len())
            .map(|p| {
                pb.segments
                    .iter()
                    .position(|s| s.program as usize == p)
                    .unwrap_or(pb.len())
            })
            .collect();
        // a bar that is not round: its radius at each cell's angle (the page's mirror starts
        // from it)
        let ring = job.stock.section.map(|_| {
            (0..grid.na)
                .map(|j| {
                    job.stock
                        .radius_at((j as f64 + 0.5) * std::f64::consts::TAU / grid.na as f64)
                })
                .collect::<Vec<f64>>()
        });
        let out = json!({
            "grid": {"x0": grid.x0, "dx": grid.dx, "nx": grid.nx, "na": grid.na},
            "stock_radius": job.stock.radius,
            "stock_ring": ring,
            "stock_start": stock_start,
            "part": f32s(&res.part.center.r),
            "segments": pb.len(),
            "program_starts": first_seg_of_program,
            "path": f32s(&path),
            "moves": f32s(&pb.segments.iter().map(|s| s.move_index as f32).collect::<Vec<f32>>()),
            "times": f32s(&segment_times(&tps, &pb.segments, &machine)),
            "ops": ops,
            "project_ops": with_setup(&opts, || op_ids_and_colors(job_json)).map(|(ids, colors)| visible_ops(ids, colors, &opts)),
            "tools": job.tools,
        });
        SESSION.with(|s| *s.borrow_mut() = Some(Session::Rotary(pb)));
        out
    }

    /// The simulated stock's surface in 3D, for the view (rotary: see
    /// [`marcam::left3d::stock_surface`]): its vertices, triangles, and the material left at
    /// each vertex (NaN past the part's ends; negative inside the part, overcut). `opts`: as [`simulate`]'s, and `h` (mm, the
    /// rays' spacing; by default the finest that keeps the bar under 6 million cells, at
    /// least 0.25).
    pub fn sim_surface(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        if job.stock_box.is_some() || job.carried.is_some() {
            return json!({"error": "the 3D stock is for a bar on the rotary axis", "unsupported": true});
        }
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let r = job.stock.radius;
        let cells = (2.0 * r) * (2.0 * r) * job.stock.length.max(1.0);
        let h = opts["h"]
            .as_f64()
            .unwrap_or_else(|| (cells / 6.0e6).cbrt().max(0.25));
        let s = marcam::left3d::stock_surface(&job, &tps, mesh.as_ref(), h);
        let idx: Vec<u8> = s
            .mesh
            .indices
            .iter()
            .flat_map(|i| i.to_le_bytes())
            .collect();
        json!({
            "h": s.h,
            "positions": f32s(&s.mesh.positions),
            "indices": b64(&idx),
            "left": f32s(&s.left),
            "vertices": s.mesh.positions.len() / 3,
            "triangles": s.mesh.indices.len() / 3,
        })
    }

    /// The operations that take more than twice their tool's normal bite, by program (`{heavy:
    /// [[...], ...]}`): for the GPU's simulation, which has no 3D replay to say so.
    pub fn sim_heavy(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        // (the GPU's flagged rapids, [segment, 2 through | 1 grazing]: confirmed on the 3D
        // stock as the CPU's are, with their moves, and the overloads from the same replay)
        let flagged: Vec<(usize, u8)> = opts["flagged"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| Some((v[0].as_u64()? as usize, v[1].as_u64()? as u8)))
                    .collect()
            })
            .unwrap_or_default();
        // (a block in the vise: its heightmap is the stock as it is, nothing to confirm; the
        // flagged rapids' moves only)
        if job.stock_box.is_some() {
            let segs = marcam::sim3::segments3(&tps);
            let mut per: Vec<(Vec<usize>, Vec<usize>)> = vec![(Vec::new(), Vec::new()); tps.len()];
            for &(k, level) in &flagged {
                if let Some(seg) = segs.get(k) {
                    let p = &mut per[seg.program as usize];
                    if level >= 2 {
                        p.0.push(seg.move_index);
                    } else {
                        p.1.push(seg.move_index);
                    }
                }
            }
            return json!({
                "heavy": vec![Vec::<marcam::dexel::Heavy>::new(); tps.len()],
                "rapids": per.iter().map(|o| json!({"hits": o.0, "grazes": o.1})).collect::<Vec<_>>(),
            });
        }
        let out = marcam::confirm_gpu(&job, &tps, &flagged);
        json!({
            "heavy": out.iter().map(|o| &o.2).collect::<Vec<_>>(),
            "rapids": out.iter().map(|o| json!({"hits": o.0, "grazes": o.1})).collect::<Vec<_>>(),
        })
    }

    /// The exact view's stock for a job straight from its plan (see [`sim_exact`]: the
    /// same pieces, in the playback's segments' order), with no playback open and no
    /// simulation: the stock shown at rest the moment the plan is there. With the part's
    /// triangles and a hierarchy over them (`part_nodes`, `part_tris`, `part_x`: its X range),
    /// for the material left on it. `opts`: as [`sim_open`]'s. An error for a job the exact view
    /// does not draw (a vise's block, a carried piece).
    pub fn exact_job(job_json: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let libs = match libraries(&opts) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let job = match with_setup(&opts, || job_any_mesh(job_json, &libs, mesh)) {
            Ok(j) => j,
            Err(e) => return err(e),
        };
        let mesh = match parse_mesh(&job, mesh) {
            Ok(m) => m,
            Err(e) => return err(e),
        };
        let tps = match plan_for_sim(&job, mesh.as_ref(), &opts) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let segments = if job.stock_box.is_some() {
            sim3::segments3(&tps).len()
        } else {
            sim::segments(&tps).len()
        };
        let sc = match marcam::exact::Scene::of_job(&job, &tps) {
            Ok(s) => s,
            Err(e) => return err(e),
        };
        let (pieces, nodes, prims) = sc.packed();
        let tools = exact_tools(&sc);
        // (a revolved profile's part, no mesh sent: revolved here, as the planner does, for the
        // material left measured on it)
        let revolved = match (&mesh, job.part.profile.as_ref()) {
            (None, Some(p)) => Some(Mesh::revolve(p, 360)),
            _ => None,
        };
        let (pn, pt, px, sign) = match mesh
            .as_ref()
            .or(revolved.as_ref())
            .filter(|m| !m.triangles.is_empty())
        {
            Some(m) => {
                let (pn, pt) = marcam::exact::part_bvh(&m.triangles);
                let b = m.bounds().map(|(lo, hi)| [lo[0], hi[0]]);
                // (its triangles' winding: outward normals, or inward; an open relief in a vise's
                // block by the volume under it, wherever it is placed)
                let sign = marcam::left3d::out_sign_for(&job, m);
                (pn, pt, b, sign)
            }
            None => (Vec::new(), Vec::new(), None, 1.0),
        };
        let mut intended: Vec<u16> = marcam::intended_tags(&job, &tps).into_iter().collect();
        intended.sort_unstable();
        json!({
            "stock": sc.stock_json(),
            "tools": tools,
            "count": sc.pieces.len(),
            "node_count": sc.nodes.len(),
            "segments": segments,
            // (a vise's block: material left only where the part is under it)
            "left_under": job.stock_box.is_some(),
            // (the operations whose cuts into the part are intended, a knurl's, an engraving's: their
            // tags, never drawn as an overcut)
            "intended": intended,
            "pieces": f32s(&pieces),
            "nodes": f32s(&nodes),
            "prims": f32s(&prims),
            "part_nodes": f32s(&pn),
            "part_tris": f32s(&pt),
            "part_x": px,
            "part_sign": sign,
            "seg_boxes": f32s(&sc.seg_boxes(segments)),
        })
    }

    /// A scene's tools as the page takes them: radius, 1 for a ball, the cone's slope and a tapered
    /// ball's tip radius.
    fn exact_tools(sc: &marcam::exact::Scene) -> Vec<[f64; 4]> {
        sc.tools
            .iter()
            .map(|t| [t.radius, if t.ball { 1.0 } else { 0.0 }, t.cone, t.tip])
            .collect()
    }

    /// The cells of the stock known empty (see [`marcam::exact::Grid`]) for the pieces `exact_job` sent
    /// (`pieces`, f32 little-endian; `opts`: {stock, tools}): X fastest, as a 3D texture has
    /// them. Asked for once the exact view is drawn, of a worker with nothing else to do.
    pub fn exact_grid(opts: &str, pieces: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let corner = |k: &str| -> [f64; 3] {
            serde_json::from_value(opts["stock"][k].clone()).unwrap_or_default()
        };
        let tools: Vec<[f64; 4]> =
            serde_json::from_value(opts["tools"].clone()).unwrap_or_default();
        let frames: Vec<[f64; 12]> =
            serde_json::from_value(opts["stock"]["frames"].clone()).unwrap_or_default();
        let frames = frames
            .iter()
            .map(|f| marcam::exact::Frame {
                r: [0, 1, 2].map(|i| [f[3 * i], f[3 * i + 1], f[3 * i + 2]]),
                t: [f[9], f[10], f[11]],
            })
            .collect();
        let floats: Vec<f32> = pieces
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        let sc =
            marcam::exact::Scene::of_packed(corner("lo"), corner("hi"), frames, &tools, &floats);
        let g = sc.grid(marcam::exact::GRID_H);
        json!({"grid": f32s(&g.texture()), "n": g.n, "lo": g.lo, "h": g.h})
    }

    thread_local! {
        /// The scene this worker meshes, by its key ([`exact_mesh`]).
        static MESH_SCENE: std::cell::RefCell<Option<(String, marcam::exact::Scene)>> =
            const { std::cell::RefCell::new(None) };
    }

    /// The scene of `key` held, made of `o`'s stock and tools and `pieces` if it is not (what to answer
    /// when it cannot be).
    fn mesh_scene(
        held: &mut Option<(String, marcam::exact::Scene)>,
        key: &str,
        o: &Value,
        pieces: &[u8],
    ) -> Option<Value> {
        if held.as_ref().is_some_and(|(k, _)| k == key) {
            return None;
        }
        if pieces.is_empty() && o["stock"].is_null() {
            return Some(json!({"missing": true}));
        }
        let tools: Vec<[f64; 4]> = serde_json::from_value(o["tools"].clone()).unwrap_or_default();
        let floats: Vec<f32> = pieces
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        match marcam::exact::Scene::of_packed_stock(&o["stock"], &tools, &floats) {
            Ok(sc) => *held = Some((key.to_string(), sc)),
            Err(e) => return Some(err(e)),
        }
        None
    }

    thread_local! {
        /// The scene this worker casts the slowest rays of (see [`exact_cast`]), with its empty-cell grid.
        static CAST_SCENE: std::cell::RefCell<Option<(String, marcam::exact::Scene, marcam::exact::Grid)>> =
            const { std::cell::RefCell::new(None) };
    }

    /// Rays cast to the end on the CPU (eval: the GPU's slowest rays handed over, see
    /// docs/gpu.md). `opts`: {key, cut, rays} and, the first time a worker is asked for `key`,
    /// {stock, tools} with exactJob's pieces. `rays`: 6 numbers each (origin, unit direction, in the
    /// stock's frame). Answered, 8 numbers a ray in `hits`: 1 or 0 (nothing: out of the stock), t, the
    /// piece (-1: the bar's own), the piece colouring it (-1: none), the normal; `ms` the time taken
    /// (`missing` when the worker has not got the scene).
    pub fn exact_cast(opts: &str, pieces: &[u8]) -> Value {
        let o: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let key = o["key"].as_str().unwrap_or("").to_string();
        CAST_SCENE.with(|held| {
            let mut held = held.borrow_mut();
            if !held.as_ref().is_some_and(|(k, _, _)| *k == key) {
                if pieces.is_empty() && o["stock"].is_null() {
                    return json!({"missing": true});
                }
                let tools: Vec<[f64; 4]> =
                    serde_json::from_value(o["tools"].clone()).unwrap_or_default();
                let floats: Vec<f32> = pieces
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes(*c))
                    .collect();
                match marcam::exact::Scene::of_packed_stock(&o["stock"], &tools, &floats) {
                    Ok(sc) => {
                        let g = sc.grid(marcam::exact::GRID_H);
                        *held = Some((key.clone(), sc, g));
                    }
                    Err(e) => return err(e),
                }
            }
            let (_, sc, grid) = held.as_ref().expect("set above");
            let cut = o["cut"]
                .as_u64()
                .unwrap_or(u32::MAX as u64)
                .min(u32::MAX as u64) as u32;
            let rays: Vec<f64> = serde_json::from_value(o["rays"].clone()).unwrap_or_default();
            let t0 = crate::now_ms();
            let mut hits: Vec<f64> = Vec::with_capacity(rays.len() / 6 * 8);
            for r in rays.as_chunks::<6>().0 {
                let hit = sc.cast_through(Some(grid), [r[0], r[1], r[2]], [r[3], r[4], r[5]], cut);
                match hit {
                    Some(h) => hits.extend([
                        1.0,
                        h.t,
                        h.piece.map_or(-1.0, |p| p as f64),
                        h.colour.map_or(-1.0, |p| p as f64),
                        h.normal[0],
                        h.normal[1],
                        h.normal[2],
                        0.0,
                    ]),
                    None => hits.extend([0.0; 8]),
                }
            }
            json!({"hits": hits, "ms": crate::now_ms() - t0})
        })
    }

    type Patching = (String, f64, marcam::exact_patch::Patcher);
    thread_local! {
        /// The shares of a scene's meshes this worker keeps for a playback, by the scene's key and grid
        /// ([`exact_patch`]).
        static PATCHERS: std::cell::RefCell<Vec<Patching>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    /// The exact stock's mesh kept for a playback ([`marcam::exact_patch`]): this worker's share of it.
    /// `opts`: {key, h, share, of} and, as [`exact_mesh`]'s, {stock, tools} the first time; `snap`: a
    /// snapshot at that cut (`over`: in the place of the last one), or `to`: moved to that cut, its chunks that changed told: their numbers
    /// (`chunks`), each one's vertices and indices (`counts`, 2 a chunk; 0: none any more), the arrays
    /// one behind the other. `fresh`: nothing had been told of it before.
    pub fn exact_patch(opts: &str, pieces: &[u8]) -> Value {
        let o: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let key = o["key"].as_str().unwrap_or("").to_string();
        let int = |k: &str| o[k].as_u64().map(|v| v.min(u32::MAX as u64) as u32);
        MESH_SCENE.with(|held| {
            let mut held = held.borrow_mut();
            if let Some(e) = mesh_scene(&mut held, &key, &o, pieces) {
                return e;
            }
            let (_, sc) = held.as_ref().expect("set above");
            PATCHERS.with(|ps| {
                let mut ps = ps.borrow_mut();
                ps.retain(|p| p.0 == key);
                let h = o["h"].as_f64().unwrap_or(0.2).max(0.02);
                let at = ps.iter().position(|p| p.1 == h);
                let fresh = at.is_none();
                let at = at.unwrap_or_else(|| {
                    let of = int("of").unwrap_or(1).max(1) as usize;
                    let share = int("share").unwrap_or(0) as usize;
                    let p = match ps.first() {
                        Some(other) => other.2.beside(sc, h, share, of),
                        None => marcam::exact_patch::Patcher::new(sc, h, share, of),
                    };
                    ps.push((key, h, p));
                    ps.len() - 1
                });
                let p = &mut ps[at].2;
                if let Some(cut) = int("snap") {
                    p.snapshot(sc, cut, o["over"].as_bool() == Some(true));
                    return json!({"cut": p.cut(), "snaps": p.snapshots().len(), "bytes": p.bytes()});
                }
                let mut left = 0;
                let told = if let Some(to) = int("to") {
                    if o["all"].as_bool() == Some(true) {
                        p.forget();
                    }
                    p.go(sc, to);
                    p.changed(sc)
                } else if o["refine"].as_bool() == Some(true) && !fresh {
                    let (t, more) = p.refine(sc);
                    left = more;
                    t.into_iter().collect()
                } else {
                    Vec::new()
                };
                let (mut pos, mut nrm, mut op, mut idx) =
                    (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                let (mut chunks, mut counts) = (Vec::new(), Vec::new());
                for (c, t) in told {
                    chunks.push(c);
                    let t = t.unwrap_or_default();
                    counts.push(t.op.len());
                    counts.push(t.idx.len());
                    for n in t.nrm.as_chunks::<3>().0 {
                        nrm.extend(n.map(|v| (v * 127.0).round() as i8 as u8));
                        nrm.push(0);
                    }
                    pos.extend(t.pos);
                    op.extend(t.op);
                    idx.extend(t.idx);
                }
                json!({
                    "cut": p.cut(),
                    "left": left,
                    "fresh": fresh,
                    "chunks": chunks,
                    "counts": counts,
                    "pos": f32s(&pos),
                    "nrm": b64(&nrm),
                    "op": u16s(&op),
                    "idx": b64(&idx.iter().flat_map(|x: &u32| x.to_le_bytes()).collect::<Vec<u8>>()),
                })
            })
        })
    }

    /// Chunks `from` to `to` of the exact stock's mesh ([`marcam::exact_mesh`]) on a grid `h` apart,
    /// cut up to segment `cut`. `opts`: {key, cut, h, foils, from, to}, and the first time a worker is asked
    /// for `key` {stock, tools} with exactJob's pieces (`missing` when it has not got them). Their
    /// positions (f32), normals (i8, 4), operations (u16) and indices (u32), one chunk behind the
    /// other, their box, and how many chunks there are in all.
    pub fn exact_mesh(opts: &str, pieces: &[u8]) -> Value {
        let o: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let key = o["key"].as_str().unwrap_or("").to_string();
        MESH_SCENE.with(|held| {
            let mut held = held.borrow_mut();
            if let Some(e) = mesh_scene(&mut held, &key, &o, pieces) {
                return e;
            }
            let (_, sc) = held.as_ref().expect("set above");
            let cut = o["cut"]
                .as_u64()
                .unwrap_or(u32::MAX as u64)
                .min(u32::MAX as u64) as u32;
            let h = o["h"].as_f64().unwrap_or(0.4).max(0.01);
            let mut m = marcam::exact_mesh::Mesher::new(sc, cut, h);
            m.foils = o["foils"].as_bool().unwrap_or(true);
            let at = |k: &str| o[k].as_u64().unwrap_or(0) as usize;
            let (mut pos, mut nrm, mut op, mut idx) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for c in (at("from")..at("to").min(m.chunks())).filter_map(|c| m.chunk(c)) {
                let first = op.len() as u32;
                for p in c.pos.as_chunks::<3>().0 {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                for n in c.nrm.as_chunks::<3>().0 {
                    nrm.extend(n.map(|v| (v * 127.0).round() as i8 as u8));
                    nrm.push(0);
                }
                pos.extend(c.pos);
                op.extend(c.op);
                idx.extend(c.idx.iter().map(|i| i + first));
            }
            json!({
                "chunks": m.chunks(),
                "count": op.len(),
                "pos": f32s(&pos),
                "nrm": b64(&nrm),
                "op": u16s(&op),
                "idx": b64(&idx.iter().flat_map(|x: &u32| x.to_le_bytes()).collect::<Vec<u8>>()),
                "lo": if op.is_empty() { [0.0; 3] } else { lo },
                "hi": if op.is_empty() { [0.0; 3] } else { hi },
            })
        })
    }

    /// The open 3D playback's stock for the exact view (see [`marcam::exact`]): the bar
    /// (`radius`, `length`), its tools (`[radius, ball, cone]` each), the tool's swept pieces
    /// (`pieces`: base64 f32, 16 a piece) and the hierarchy over them (`nodes`: base64 f32, 12
    /// a node) whose leaves name pieces through `prims` (base64 f32: a piece's index each, its
    /// tool's stretches boxed apart). A piece: tip (or a turning one's machine tip), the tool's reach; its move (the
    /// machine's), its segment; its axis (a turning one's A from, A by, speed: radians, from
    /// within one turn), tool * 65536 + operation; its poses, 1 if it turns. A node: its box
    /// low corner, its first child or prim; high corner, its prims' count (0: two children);
    /// the first segment under it.
    pub fn sim_exact() -> Value {
        SESSION.with(|s| {
            let s = s.borrow();
            let Some(Session::Solid(pb)) = s.as_ref() else {
                return err("no 3D playback open");
            };
            let sc = pb.exact_scene();
            let (pieces, nodes, prims) = sc.packed();
            json!({
                "stock": sc.stock_json(),
                "tools": exact_tools(&sc),
                "count": sc.pieces.len(),
                "node_count": sc.nodes.len(),
                "pieces": f32s(&pieces),
                "nodes": f32s(&nodes),
                "prims": f32s(&prims),
            })
        })
    }

    /// Drop the open playback and GPU sessions (their stock grids): a new project starts clean.
    pub fn sim_close() -> Value {
        let had = SESSION.with(|s| s.borrow_mut().take().is_some());
        let had_gpu = GPU_SESSION.with(|s| s.borrow_mut().take().is_some());
        json!({"closed": had, "gpu_closed": had_gpu})
    }

    /// Move the open playback to segment `n`; returns the rows that changed (radii and
    /// cut-by tags, base64) so the display can update in place.
    pub fn sim_seek(n: usize) -> Value {
        SESSION.with(|s| {
            let mut s = s.borrow_mut();
            let Some(sess) = s.as_mut() else {
                return err("no playback open (call sim_open)");
            };
            match sess {
                Session::Rotary(pb) => {
                    let rows = pb.seek(n);
                    let pos = pb.position();
                    match rows {
                        None => json!({"pos": pos, "rows": null}),
                        Some((i0, i1)) => {
                            let na = pb.stock.grid.na;
                            let (a, b) = (i0 * na, (i1 + 1) * na);
                            json!({"pos": pos, "rows": [i0, i1],
                                   "r": f32s(&pb.stock.r[a..b]), "op": u16s(&pb.stock.op[a..b])})
                        }
                    }
                }
                // the stock in 3D: the tiles the tool went through, made again
                Session::Solid(pb) => {
                    pb.seek(n);
                    json!({"pos": pb.position(), "tiles": tiles_json(pb.take_dirty()), "snapshots": pb.snapshot_positions()})
                }
                // 3-axis: rows are Y indices of nx cells; "z" holds the tops
                Session::Xyz(pb) => {
                    let rows = pb.seek(n);
                    let pos = pb.position();
                    match rows {
                        None => json!({"pos": pos, "rows": null}),
                        Some((j0, j1)) => {
                            let nx = pb.stock.nx;
                            let (a, b) = (j0 * nx, (j1 + 1) * nx);
                            let z: Vec<f32> = pb.stock.z[a..b].iter().map(|&v| v as f32).collect();
                            json!({"pos": pos, "rows": [j0, j1],
                                   "z": f32s(&z), "op": u16s(&pb.stock.op[a..b])})
                        }
                    }
                }
            }
        })
    }

    /// The open 3D playback's snapshots built on in the background: about `budget` of its
    /// replay's cost played (its `solid.cost` the whole job's) on a stock of their own, the
    /// playback's untouched. `opts.min_spacing`: the least replay cost between two snapshots
    /// (the page's, from how fast the calls go: a short job wants none). {more, snapshots,
    /// wanted, mb}; nothing to do for another playback.
    pub fn sim_warm(budget: f64, opts: &str) -> Value {
        let opts: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        SESSION.with(|s| {
            let mut s = s.borrow_mut();
            match s.as_mut() {
                Some(Session::Solid(pb)) => {
                    if let Some(c) = opts["min_spacing"].as_f64() {
                        pb.set_min_spacing(c);
                    }
                    let more = pb.warm(budget);
                    json!({
                        "more": more,
                        "snapshots": pb.snapshot_positions(),
                        "wanted": pb.snapshots_wanted(),
                        "mb": pb.snapshot_bytes() as f64 / 1048576.0,
                    })
                }
                Some(_) => json!({"more": false}),
                None => err("no playback open (call sim_open)"),
            }
        })
    }

    /// Polylines from an SVG document: `opts` {at: [x, y], height (mm, 0 keeps the size),
    /// tolerance}; returns {paths, count}.
    pub fn svg_paths(svg: &str, opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let tol = o["tolerance"].as_f64().unwrap_or(0.02).max(0.001);
        let paths = match marcam::engrave::svg_paths(svg, tol) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let at = [
            o["at"][0].as_f64().unwrap_or(0.0),
            o["at"][1].as_f64().unwrap_or(0.0),
        ];
        let placed = marcam::engrave::place(&paths, at, o["height"].as_f64().unwrap_or(0.0));
        // 3 decimals keep documents readable
        let round: Vec<Vec<[f64; 2]>> = placed
            .iter()
            .map(|p| {
                p.iter()
                    .map(|q| {
                        [
                            (q[0] * 1000.0).round() / 1000.0,
                            (q[1] * 1000.0).round() / 1000.0,
                        ]
                    })
                    .collect()
            })
            .collect();
        json!({"count": round.len(), "paths": round})
    }

    /// (survey item 44) Text in a TrueType/OpenType font (`font`: its bytes) as closed
    /// outlines: `opts` {text, height (cap height, mm), at: [x, y], rotate (degrees),
    /// tolerance}; returns {paths, count}, for a V-carve's or an engraving's `paths`.
    pub fn font_paths(font: &[u8], opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let at = [
            o["at"][0].as_f64().unwrap_or(0.0),
            o["at"][1].as_f64().unwrap_or(0.0),
        ];
        match marcam::engrave::font_text(
            font,
            o["text"].as_str().unwrap_or(""),
            o["height"].as_f64().unwrap_or(5.0),
            at,
            o["rotate"].as_f64().unwrap_or(0.0),
            o["tolerance"].as_f64().unwrap_or(0.01),
        ) {
            Ok(paths) => {
                let round: Vec<Vec<[f64; 2]>> = paths
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|q| {
                                [
                                    (q[0] * 1000.0).round() / 1000.0,
                                    (q[1] * 1000.0).round() / 1000.0,
                                ]
                            })
                            .collect()
                    })
                    .collect();
                json!({"count": round.len(), "paths": round})
            }
            Err(e) => err(e),
        }
    }

    /// Face regions of a model (`model` id; the mesh bytes for mesh models), plus each
    /// triangle's region index and the triangles themselves (f32 base64) for picking.
    /// (`model` may be `{"model": id, "setup": id}`: the part where that setup holds it, a
    /// carried one turned and moved with its stock.)
    pub fn face_regions(doc: &str, model: &str, mesh: &[u8]) -> Value {
        let (p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        // (and the person's libraries, `{"libraries": [...]}`: a project with one of their tools)
        let (model, setup, libs) = match serde_json::from_str::<Value>(model.trim()) {
            Ok(o @ Value::Object(_)) => (
                o.get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                o.get("setup").and_then(Value::as_str).map(str::to_string),
                libraries(&o),
            ),
            _ => (model.trim().to_string(), None, libraries(&json!({}))),
        };
        let Some(m) = p.models.iter().find(|m| m.id == model) else {
            // a carried piece with no model: its faces
            if let Some(s) = model
                .is_empty()
                .then(|| carried_only(&p, setup.as_deref()))
                .flatten()
            {
                let piece = match libs.and_then(|l| carried_piece(doc, &s.id, mesh, &l)) {
                    Ok(m) => m,
                    Err(e) => return err(e),
                };
                let (regions, of) = marcam::geometry::face_regions(&piece, 30.0);
                let tri: Vec<f32> = piece
                    .triangles
                    .iter()
                    .flat_map(|t| t.iter().flat_map(|p| p.iter().map(|&c| c as f32)))
                    .collect();
                let idx: Vec<u16> = of.iter().map(|&k| k as u16).collect();
                return json!({"regions": regions, "triangles": f32s(&tri), "region_of": u16s(&idx), "carried": true});
            }
            return err(format!("no model {model:?}"));
        };
        let held = setup
            .and_then(|id| p.setups.iter().find(|x| x.id == id))
            .and_then(|x| p.model_source_in(x, &model));
        let mesh = match &m.kind {
            marcam::project::ModelKind::Profile(prof) => Mesh::revolve(prof, 360),
            marcam::project::ModelKind::Mesh(src) => {
                match held.as_ref().unwrap_or(src).mesh(mesh) {
                    Ok(x) => x,
                    Err(e) => return err(e),
                }
            }
        };
        let (regions, of) = marcam::geometry::face_regions(&mesh, 30.0);
        let tri: Vec<f32> = mesh
            .triangles
            .iter()
            .flat_map(|t| t.iter().flat_map(|p| p.iter().map(|&c| c as f32)))
            .collect();
        let idx: Vec<u16> = of.iter().map(|&k| k as u16).collect();
        json!({"regions": regions, "triangles": f32s(&tri), "region_of": u16s(&idx)})
    }

    /// For picking finer than faces: each triangle's neighbours (`next`, i32 base64) and how much
    /// the part turns over each of its edges (`turn`, f32 base64, degrees), and, with
    /// `{"edge", "spread"}` in `opts`, its patches (`patch_of`, u32 base64; `patches`, how many).
    /// The triangles are those of [`face_regions`], in its order.
    pub fn surface_patches(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let opts: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let (p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let model = opts.get("model").and_then(Value::as_str).unwrap_or("");
        let setup = opts.get("setup").and_then(Value::as_str);
        let Some(m) = p.models.iter().find(|m| m.id == model) else {
            return err(format!("no model {model:?}"));
        };
        let held = setup
            .and_then(|id| p.setups.iter().find(|x| x.id == id))
            .and_then(|x| p.model_source_in(x, model));
        let mesh = match &m.kind {
            marcam::project::ModelKind::Profile(prof) => Mesh::revolve(prof, 360),
            marcam::project::ModelKind::Mesh(src) => {
                match held.as_ref().unwrap_or(src).mesh(mesh) {
                    Ok(x) => x,
                    Err(e) => return err(e),
                }
            }
        };
        let s = marcam::surface::Surface::of(&mesh);
        let mut out = json!({
            "next": u32s(&s.next.iter().map(|&k| k as u32).collect::<Vec<u32>>()),
            "turn": f32s(&s.turn),
        });
        let num = |k: &str| opts.get(k).and_then(Value::as_f64);
        if let (Some(edge), Some(spread)) = (num("edge"), num("spread")) {
            let (of, n) = s.patches(&mesh, edge, spread);
            out["patch_of"] = json!(u32s(&of));
            out["patches"] = json!(n);
        }
        out
    }

    /// (a setup that takes what a setup before left, with no model of its own) the cut piece
    /// it takes, as a mesh in its frame: what is picked on there.
    fn carried_piece(
        doc: &str,
        setup: &str,
        mesh: &[u8],
        libs: &[ToolLibrary],
    ) -> Result<Mesh, String> {
        let job = with_setup(&json!({ "setup": setup }), || job_any_mesh(doc, libs, mesh))?;
        let c = job
            .carried
            .as_deref()
            .ok_or("the setup has no part model")?;
        Ok(match c {
            marcam::carry::Carried::Block {
                x0,
                y0,
                cell,
                nx,
                ny,
                top,
                bot,
            } => marcam::carry_mesh::block_mesh(*x0, *y0, *cell, *nx, *ny, top, bot),
            marcam::carry::Carried::Bar(map) => marcam::carry_mesh::bar_mesh(map),
        })
    }

    /// The setup's carried piece when it has no model of its own (None: it has one, or takes
    /// no piece).
    fn carried_only<'a>(
        p: &'a marcam::project::Project,
        setup: Option<&str>,
    ) -> Option<&'a marcam::project::Setup> {
        let s = match setup {
            Some(id) => p.setups.iter().find(|s| s.id == id)?,
            None => p.setups.first()?,
        };
        (s.part.is_empty() && matches!(s.stock, marcam::project::StockDef::FromPrevious { .. }))
            .then_some(s)
    }

    /// The setup, its part model as a mesh in the setup's frame, and the recognition frame:
    /// `opts` = {setup?, model?, index_a?}.
    fn pick_context(
        doc: &str,
        o: &Value,
        mesh: &[u8],
    ) -> Result<(marcam::project::Project, String, Mesh, pickables::Frame), String> {
        let (p, _) = marcam::project::Project::from_json_any(doc)?;
        // (Mar: "picking ... says no model") a carried piece with no model: picked on itself
        if let Some(s) = carried_only(&p, o["setup"].as_str())
            .filter(|_| o["model"].as_str().is_none_or(str::is_empty))
        {
            // (the person's libraries: a project with one of their tools)
            let part = carried_piece(doc, &s.id, mesh, &libraries(o)?)?;
            let kind = s.kind.clone().unwrap_or_else(|| "rotary".into());
            let frame = if kind == "rotary" {
                pickables::Frame::Rotary
            } else {
                pickables::Frame::Xyz {
                    index_a: o["index_a"].as_f64().unwrap_or(0.0),
                    sides: kind == "indexed",
                    more: false,
                }
            };
            let id = s.id.clone();
            return Ok((p, id, part, frame));
        }
        let (setup, part, frame) = pickables::setup_part(
            &p,
            o["setup"].as_str(),
            o["model"].as_str(),
            o["index_a"].as_f64().unwrap_or(0.0),
            &|src| src.mesh(mesh).map_err(|e| e.to_string()),
        )?;
        Ok((p, setup, part, frame))
    }

    /// The features of the setup's part an operation can be pointed at, and which kinds each
    /// operation type takes: `opts` = {setup?, model?, index_a?}.
    pub fn pickables(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let (_, setup, part, frame) = match pick_context(doc, &o, mesh) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let list = pickables::pickables(&part, frame);
        let accepts: serde_json::Map<String, Value> = marcam::ops::registry()
            .iter()
            .map(|t| (t.kind.to_string(), json!(pickables::accepts(t.kind))))
            .collect();
        json!({
            "setup": setup,
            "frame": match frame { pickables::Frame::Rotary => "rotary", _ => "xyz" },
            "pickables": list,
            "accepts": accepts,
        })
    }

    /// A project tool's diameter: inline, or from its library.
    fn tool_diameter_in(p: &marcam::project::Project, n: u32, libs: &[ToolLibrary]) -> Option<f64> {
        p.tools
            .iter()
            .find(|t| t.number() == n)
            .and_then(|t| match t {
                marcam::project::ToolEntry::Inline(_) => {
                    marcam::replace::inline_tool_diameter(p, n)
                }
                marcam::project::ToolEntry::Library { library, tool, .. } => libs
                    .iter()
                    .find(|l| &l.id == library)
                    .and_then(|l| l.tool(tool))
                    .map(|t| t.shape.diameter()),
            })
    }

    /// Replace a mesh model with a new part (`mesh`: its bytes; `opts` = {model?, file,
    /// libraries?, names?, solidcraft?}; the model defaults to the project's first mesh model): its
    /// placement, setups, tools and operations kept, the picks of every operation on it found again (setups whose part is
    /// another file stay as they are)
    /// (`names`: {face_names, inferred} of a part built from a CAD design, picks that kept their
    /// faces' names found by them first; `solidcraft`: {file, values, configuration?}, the design
    /// and values it was built at, kept in the model). Returns {project, operations: [{setup, op,
    /// ok, picks, error?, by_shape?}]}.
    pub fn replace_model(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let project: Value = match serde_json::from_str(doc) {
            Ok(v) => v,
            Err(e) => return err(format!("not JSON: {e}")),
        };
        let model = match o["model"].as_str() {
            Some(m) => m.to_string(),
            None => match project["models"]
                .as_array()
                .and_then(|ms| ms.iter().find(|m| m["kind"] == "mesh"))
            {
                Some(m) => m["id"].as_str().unwrap_or("").to_string(),
                None => return err("the project has no mesh model to replace"),
            },
        };
        let Some(file) = o["file"].as_str() else {
            return err("replace_model needs the new file's name");
        };
        let libs = libraries(&o).unwrap_or_default();
        // (a part built from a CAD design: its faces' names, picks found by them first)
        let names: Option<marcam::replace::FaceNames> =
            serde_json::from_value(o["names"].clone()).ok();
        // (`mesh` is the new part's bytes, whatever file is asked for)
        match marcam::replace::replace_model_alone(
            &project,
            &model,
            file,
            &|src| src.mesh(mesh).map_err(|e| e.to_string()),
            &|p, n| tool_diameter_in(p, n, &libs),
            names.as_ref().filter(|n| !n.names.is_empty()),
        ) {
            Ok((mut project, report)) => {
                // (a part built from a design: the design and values it was built at)
                if let Some(sc) = o.get("solidcraft").filter(|v| v.is_object()) {
                    if let Some(m) = project["models"]
                        .as_array_mut()
                        .and_then(|ms| ms.iter_mut().find(|m| m["id"] == model.as_str()))
                    {
                        m["solidcraft"] = sc.clone();
                    }
                }
                json!({"model": model, "project": project, "operations": report})
            }
            Err(e) => err(e),
        }
    }

    /// The part moved or turned in its setups (`before` the project as it was, `opts.after` as it is
    /// now): every operation's picks found again where the part is now (see marcam::replace::moved).
    /// `opts.given`: the setups given another part file (`before` has it already): their picks are
    /// looked for on it also where it did not move.
    /// Returns {project, operations: [{setup, op, ok, picks, error?}]}.
    pub fn picks_moved(before: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let before: Value = match serde_json::from_str(before) {
            Ok(v) => v,
            Err(e) => return err(format!("not JSON: {e}")),
        };
        let libs = libraries(&o).unwrap_or_default();
        match marcam::replace::moved_given(
            &before,
            &o["after"],
            &o["given"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>(),
            &|src| src.mesh(mesh).map_err(|e| e.to_string()),
            &|p, n| tool_diameter_in(p, n, &libs),
        ) {
            Ok((project, report)) => json!({"project": project, "operations": report}),
            Err(e) => err(e),
        }
    }

    /// The features an operation's picks are on the part as it is: `opts` = {setup?, model?,
    /// index_a?, signatures: [...]}. Returns {picks: [{id, faces, label} | {error}]}.
    pub fn resolve_picks(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let (_, _, part, frame) = match pick_context(doc, &o, mesh) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let list = pickables::pickables(&part, frame);
        let picks: Vec<Value> = o["signatures"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| match marcam::replace::find(s, &list) {
                Ok(p) => {
                    json!({"id": p.id, "faces": p.faces, "label": p.label, "lit": p.data["lit"]})
                }
                Err(e) => json!({"error": e, "label": s["label"]}),
            })
            .collect();
        json!({ "picks": picks })
    }

    /// The parameters picked features set on an operation: `opts` = {type, ids, setup?,
    /// model?, index_a?, tool?}. Returns {params, notes}.
    pub fn apply_picks(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let Some(kind) = o["type"].as_str() else {
            return err("apply_picks needs a type");
        };
        let (p, setup, part, frame) = match pick_context(doc, &o, mesh) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let list = pickables::pickables(&part, frame);
        let ids: Vec<&str> = o["ids"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut picks = Vec::new();
        for id in &ids {
            match list.iter().find(|x| x.id == *id) {
                Some(x) => picks.push(x),
                None => return err(format!("the part has no pickable {id:?}")),
            }
        }
        let stock_top = pickables::stock_top(&p, &setup);
        let libs = libraries(&o).unwrap_or_default();
        let tool_diameter = o["tool"]
            .as_u64()
            .and_then(|n| tool_diameter_in(&p, n as u32, &libs));
        let cx = pickables::ApplyContext {
            stock_top,
            tool_diameter,
            model: o["model"].as_str().unwrap_or("").to_string(),
            op: (!o["op"].is_null()).then(|| o["op"].clone()),
        };
        match pickables::apply(kind, &picks, &cx) {
            Ok((mut params, mut notes)) => {
                // (Mar's carried part: the OD picked to knurl ran into the chuck's jaws) a
                // knurl's body kept clear of them, as its defaults are
                if kind == "helical_knurl" {
                    let job = p
                        .setups
                        .iter()
                        .find(|s| s.id == setup)
                        .and_then(|s| p.setup_job(s, &libs).ok());
                    if let (Some(job), Some(back), Some(front)) = (
                        job,
                        params["body_back"].as_array().cloned(),
                        params["body_front"].as_array().cloned(),
                    ) {
                        let clear = marcam::ops::chuck_clear(&job);
                        let (x0, r0) = (
                            back[0].as_f64().unwrap_or(0.0),
                            back[1].as_f64().unwrap_or(0.0),
                        );
                        let (x1, r1) = (
                            front[0].as_f64().unwrap_or(0.0),
                            front[1].as_f64().unwrap_or(0.0),
                        );
                        if x0 < clear && x1 - clear >= 1.0 {
                            let r = r0 + (r1 - r0) * (clear - x0) / (x1 - x0);
                            let um = |v: f64| (v * 1000.0).round() / 1000.0;
                            params["body_back"] = json!([um(clear), um(r)]);
                            notes.push(format!(
                                "the knurl starts at X{clear:.2}, 2 mm clear of the chuck's jaws"
                            ));
                        } else if x1 - clear < 1.0 {
                            notes.push(
                                "the band picked is in the chuck's jaws: nothing of it to knurl"
                                    .into(),
                            );
                        }
                    }
                }
                // a thread on a diameter that runs into the chuck: kept 2 mm clear of its jaws
                if kind == "rotary_thread" {
                    let job = p
                        .setups
                        .iter()
                        .find(|s| s.id == setup)
                        .and_then(|s| p.setup_job(s, &libs).ok());
                    if let (Some(job), Some(a), Some(b)) =
                        (job, params["x_start"].as_f64(), params["x_end"].as_f64())
                    {
                        let clear = marcam::ops::chuck_clear(&job);
                        let um = |v: f64| (v * 1000.0).round() / 1000.0;
                        let key = if a < b { "x_start" } else { "x_end" };
                        if a.min(b) < clear && a.max(b) - clear >= 1.0 {
                            params[key] = json!(um(clear));
                            notes.push(format!(
                                "the thread ends at X{clear:.2}, 2 mm clear of the chuck's jaws"
                            ));
                        } else if a.max(b) - clear < 1.0 {
                            notes.push(
                                "the diameter picked is in the chuck's jaws: nothing of it to thread"
                                    .into(),
                            );
                        }
                    }
                }
                json!({"params": params, "notes": notes})
            }
            Err(e) => err(e),
        }
    }

    /// Defaults for a new operation: `opts` = {type, setup?, tool?, geometry?, machine?,
    /// libraries?}. Every parameter comes back filled.
    /// Feeds and speeds ([`marcam::feeds`]): opts are a [`marcam::feeds::FeedsInput`] and
    /// `machine` (an id or a profile) for its spindle range, power and feed cap. Returns
    /// the values with `preset`, the row they make for the material and operation.
    pub fn feeds_calc(opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let machine = match &o["machine"] {
            Value::String(id) => profiles::builtin_machine(id),
            Value::Object(_) => serde_json::from_value(o["machine"].clone()).ok(),
            _ => None,
        };
        let mut input: marcam::feeds::FeedsInput = match serde_json::from_value(o.clone()) {
            Ok(i) => i,
            Err(e) => return err(e),
        };
        if let Some(m) = &machine {
            if let Some(sp) = m.spindle {
                input.min_rpm = sp.min_rpm;
                input.max_rpm = sp.max_rpm;
                input.power_w = sp.power_w.unwrap_or(0.0);
            }
            if let Some(f) = m.max_feed {
                // (new operations' feeds stay within three quarters of the cap)
                input.feed_cap = 0.75 * f;
            }
        }
        match marcam::feeds::calculate(&input) {
            Ok(f) => {
                let preset = marcam::feeds::preset(&f, &input.material, input.op.as_deref());
                let mut v = serde_json::to_value(&f).unwrap_or(Value::Null);
                v["preset"] = serde_json::to_value(preset).unwrap_or(Value::Null);
                v
            }
            Err(e) => err(e),
        }
    }

    pub fn op_defaults(doc: &str, opts: &str, mesh: &[u8]) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let (p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let libs = match libraries(&o) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let Some(kind) = o["type"].as_str() else {
            return err("op_defaults needs a type");
        };
        let setup = o["setup"]
            .as_str()
            .map(str::to_string)
            .or_else(|| p.setups.first().map(|s| s.id.clone()));
        let Some(setup) = setup else {
            return err("the project has no setups");
        };
        let geometry: Vec<marcam::geometry::Selection> =
            serde_json::from_value(o["geometry"].clone()).unwrap_or_default();
        let machine = match &o["machine"] {
            Value::String(id) => profiles::builtin_machine(id),
            Value::Object(_) => serde_json::from_value(o["machine"].clone()).ok(),
            _ => None,
        };
        // (a carried part where the setup holds it)
        let held = p.setups.iter().find(|x| x.id == setup).cloned();
        let meshes = |id: &str| {
            let src = match &held {
                Some(x) => p.model_source_in(x, id)?,
                None => match &p.models.iter().find(|m| m.id == id)?.kind {
                    marcam::project::ModelKind::Mesh(src) => src.clone(),
                    _ => return None,
                },
            };
            (!mesh.is_empty()).then(|| src.mesh(mesh).ok()).flatten()
        };
        let tool = o["tool"].as_u64().map(|t| t as u32);
        // (Mar's carry-through) a setup taking the cut piece of the one before, with no model:
        // that piece (the setups before planned and simulated; memoized) for its defaults
        let carried = held
            .as_ref()
            .filter(|x| {
                x.part.is_empty()
                    && matches!(x.stock, marcam::project::StockDef::FromPrevious { .. })
            })
            .and_then(|_| {
                let opts = json!({ "setup": setup });
                with_setup(&opts, || job_any_mesh(doc, &libs, mesh)).ok()
            })
            .and_then(|j| j.carried);
        match p.op_defaults_with(
            kind,
            &setup,
            tool,
            &geometry,
            &libs,
            machine.as_ref(),
            &meshes,
            carried,
        ) {
            Ok(mut v) => {
                // (a Rotary parallel that was a line, given its defaults again: still a line)
                if kind == "rotary_parallel" && o["pattern"] == "line" {
                    marcam::ops::line_form(&mut v);
                }
                v
            }
            Err(e) => err(e),
        }
    }

    /// Change a setup's stock material: `opts` = {setup?, material (null or "": not set),
    /// machine?, libraries?}. Cutting parameters still at the old material's values take the
    /// new one's; typed ones are kept. Returns {project, changed: ["<op id>: <param>"]}.
    pub fn set_material(doc: &str, opts: &str) -> Value {
        let o: Value = serde_json::from_str(if opts.trim().is_empty() { "{}" } else { opts })
            .unwrap_or(Value::Null);
        let (mut p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let libs = match libraries(&o) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let Some(setup) = o["setup"]
            .as_str()
            .map(str::to_string)
            .or_else(|| p.setups.first().map(|s| s.id.clone()))
        else {
            return err("the project has no setups");
        };
        let machine = match &o["machine"] {
            Value::String(id) => profiles::builtin_machine(id),
            Value::Object(_) => serde_json::from_value(o["machine"].clone()).ok(),
            _ => None,
        };
        let material = o["material"].as_str().map(str::to_string);
        match p.set_material(&setup, material, &libs, machine.as_ref()) {
            Ok(changed) => json!({"project": p, "changed": changed}),
            Err(e) => err(e),
        }
    }

    /// Run the knurl wizard on a document (params JSON, mesh bytes for mesh models); returns
    /// the updated 0.2 project and what was added.
    pub fn wizard_knurl(doc: &str, params: &str, mesh: &[u8]) -> Value {
        let (mut p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let w: marcam::wizards::KnurlWizard =
            match serde_json::from_str(if params.trim().is_empty() {
                "{}"
            } else {
                params
            }) {
                Ok(w) => w,
                Err(e) => return err(format!("wizard params: {e}")),
            };
        let models = p.models.clone();
        let meshes = |id: &str| match &models.iter().find(|m| m.id == id)?.kind {
            marcam::project::ModelKind::Mesh(src) => {
                (!mesh.is_empty()).then(|| src.mesh(mesh).ok()).flatten()
            }
            _ => None,
        };
        match w.run(&mut p, &meshes) {
            Ok(res) => json!({"project": p, "added": res}),
            Err(e) => err(e),
        }
    }

    /// The finish test's project for a tool and a material (`marcam::finish_test`): `opts` =
    /// {params, machine?, libraries?} -> {project, file, stl (base64), notes}.
    /// `mesh`: a plate made elsewhere (the page's finish_test_plate.scad rendered), else none.
    pub fn wizard_finish_test(opts: &str, mesh: &[u8]) -> Value {
        let o: Value = match serde_json::from_str(opts) {
            Ok(o) => o,
            Err(e) => return err(e),
        };
        let libs = match libraries(&o) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let machine = match &o["machine"] {
            Value::String(id) => profiles::builtin_machine(id),
            Value::Object(_) => serde_json::from_value(o["machine"].clone()).ok(),
            _ => None,
        };
        let w: marcam::finish_test::FinishTestWizard =
            match serde_json::from_value(o["params"].clone()) {
                Ok(w) => w,
                Err(e) => return err(format!("finish test: {e}")),
            };
        let given = if mesh.is_empty() {
            None
        } else {
            match marcam::Mesh::from_bytes(mesh) {
                Ok(m) => Some(m),
                Err(e) => return err(format!("finish test: the plate: {e}")),
            }
        };
        match w.run_on(&libs, machine.as_ref(), given.as_ref()) {
            Ok(r) => json!({
                "project": r.project,
                "file": r.file,
                "stl": b64(&r.mesh.to_stl()),
                "notes": r.notes,
            }),
            Err(e) => err(e),
        }
    }

    /// The finish profile a test's grades give: {profile, ticks}, with the scale and the zones
    /// they are graded by.
    pub fn finish_derive(test: &str) -> Value {
        use marcam::finish_profile as fp;
        let t: fp::FinishTest = match serde_json::from_str(test) {
            Ok(t) => t,
            Err(e) => return err(format!("finish test: {e}")),
        };
        if let Err(e) = t.validate() {
            return err(e);
        }
        let mut out = json!({
            "graded": t.graded(),
            "scale": fp::SCALE,
            "zones": fp::ZONES,
            "profile": null,
        });
        if t.graded() > 0 {
            match t.derive() {
                Ok(p) => {
                    out["ticks"] = json!(p.ticks());
                    out["profile"] = json!(p);
                }
                Err(e) => return err(e),
            }
        }
        out
    }

    /// What a finish slider gives, in the setup's material: `opts` = {setup, tool, feed?, op?,
    /// libraries?} -> {calibrated, material, ticks: [{at, label}], points: [{at, grade, cusp,
    /// scallop, stepover, feed}]} (101 points). `op`: the operation, when it is not an adaptive
    /// finish (its own spacing as `stepover`; a ball only).
    pub fn finish_info(doc: &str, opts: &str) -> Value {
        use marcam::finish_profile as fp;
        let o: Value = serde_json::from_str(opts).unwrap_or(Value::Null);
        let (p, _) = match marcam::project::Project::from_json_any(doc) {
            Ok(x) => x,
            Err(e) => return err(e),
        };
        let libs = match libraries(&o) {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let setup = o["setup"].as_str().unwrap_or("");
        let tool = o["tool"].as_u64().unwrap_or(0) as u32;
        let (t, rpm) = match p.tool_in(setup, tool, &libs) {
            Ok(t) => t,
            Err(e) => return err(e),
        };
        let radius = match t.shape {
            marcam::job::ToolShape::Ball { diameter }
            | marcam::job::ToolShape::Flat { diameter } => 0.5 * diameter,
            marcam::job::ToolShape::TaperedBall { tip_diameter, .. } => 0.5 * tip_diameter,
            marcam::job::ToolShape::Vbit { .. } => return err("a V-bit has no finish"),
        };
        let op: Option<marcam::job::Operation> = match o.get("op").filter(|v| !v.is_null()) {
            Some(v) => match serde_json::from_value(v.clone()) {
                Ok(op) => Some(op),
                Err(e) => return err(format!("op: {e}")),
            },
            None => None,
        };
        let op = op.filter(|o| {
            !matches!(
                o,
                marcam::job::Operation::AdaptiveFinish(_)
                    | marcam::job::Operation::RotaryAdaptiveFinish(_)
            )
        });
        if op.is_some() && fp::ball_radius(&t.shape).is_none() {
            return err("the finish slider takes a ball");
        }
        let f = t.finish.as_deref();
        let ticks = f.map_or_else(marcam::strategy::adaptive_finish::grade_ticks, |p| {
            p.ticks()
        });
        let points: Vec<Value> = (0..=100)
            .map(|k| {
                let x = k as f64 / 100.0;
                let at = match op.as_ref().and_then(|op| fp::point_for(op, &t, x)) {
                    Some(at) => at,
                    None => f.map_or_else(|| fp::default_point(x, radius), |p| p.point(x, radius)),
                };
                let mut v = json!(at);
                if let (Some(p), Some(feed)) = (f, o["feed"].as_f64()) {
                    v["feed_mm"] = json!(p.feed_for(at.feed, feed, rpm));
                }
                v
            })
            .collect();
        json!({
            "calibrated": f.is_some(),
            "material": f.map(|p| p.material.clone()),
            "bar": f.is_some_and(|p| p.test.bar),
            "ticks": ticks
                .into_iter()
                .map(|(at, g)| json!({"at": at, "label": g.to_string()}))
                .collect::<Vec<_>>(),
            "points": points,
        })
    }

    /// Dispatch by name (what `fc_call` uses).
    /// A one-setup project around a part mesh, for CAD adapters (`marcam::body`):
    /// `request` is `{"operation": "rotary_parallel", ...inputs and the operation's fields}`,
    /// `mesh` the body's STL/3MF bytes. Returns `{"project", "name"}`; the project's mesh
    /// model names `<name>.stl` (save the same bytes under that name to plan it again).
    pub fn body_project(request: &str, mesh: &[u8]) -> Value {
        let mut req: Value = match serde_json::from_str(if request.trim().is_empty() {
            "{}"
        } else {
            request
        }) {
            Ok(v) => v,
            Err(e) => return err(format!("request: {e}")),
        };
        let Some(kind) = req
            .as_object_mut()
            .and_then(|o| o.remove("operation"))
            .and_then(|v| v.as_str().map(str::to_string))
        else {
            return err("request needs \"operation\": an operation type");
        };
        match marcam::body::body_project(&kind, &req, mesh, &[]) {
            Ok((project, name)) => json!({"project": project, "name": name}),
            Err(marcam::body::BodyError::Input { field, reason }) => {
                json!({"error": format!("{field}: {reason}"), "field": field})
            }
            Err(e) => err(e),
        }
    }

    pub fn call(name: &str, a: &[u8], b: &[u8], c: &[u8]) -> Value {
        let s = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
        // a project or job: TOML or JSON (the functions read JSON)
        let d = |v: &[u8]| {
            let t = String::from_utf8_lossy(v).into_owned();
            match marcam::project_file::to_json_text(&t) {
                Ok(j) => j.into_owned(),
                Err(_) => t,
            }
        };
        match name {
            "version" => version(),
            "example_job" => serde_json::from_str(EXAMPLE_JOB).unwrap_or(Value::Null),
            "machine" => machine(&s(a)),
            "plan_and_post" => plan_and_post(&d(a), &s(b), c, ""),
            "plan_and_post_opts" => {
                // a = job, b = {"machine": ..., "max_points": ...}, c = mesh
                let o: Value = serde_json::from_slice(b).unwrap_or(Value::Null);
                let m = match &o["machine"] {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    v => v.to_string(),
                };
                plan_and_post(&d(a), &m, c, &s(b))
            }
            "post_exports" => post_exports(&d(a), &s(b)),
            "simulate" => simulate(&d(a), &s(b), c),
            "rest_check" => rest_check(&d(a), &s(b), c),
            "sim_surface" => sim_surface(&d(a), &s(b), c),
            "sim_heavy" => sim_heavy(&d(a), &s(b), c),
            "profile_list" => profile_list(),
            "face_regions" => face_regions(&d(a), &s(b), c),
            "surface_patches" => surface_patches(&d(a), &s(b), c),
            "wizard_knurl" => wizard_knurl(&d(a), &s(b), c),
            "wizard_finish_test" => wizard_finish_test(&s(a), c),
            "finish_derive" => finish_derive(&s(a)),
            "finish_info" => finish_info(&d(a), &s(b)),
            "body_project" => body_project(&s(a), b),
            "op_defaults" => op_defaults(&d(a), &s(b), c),
            "setup_frame" => setup_frame(&d(a), &s(b)),
            "work_zero" => work_zero(&d(a), &s(b), c),
            "feeds_calc" => feeds_calc(&s(a)),
            "set_material" => set_material(&d(a), &s(b)),
            "pickables" => pickables(&d(a), &s(b), c),
            "apply_picks" => apply_picks(&d(a), &s(b), c),
            "replace_model" => replace_model(&d(a), &s(b), c),
            "picks_moved" => picks_moved(&d(a), &s(b), c),
            "resolve_picks" => resolve_picks(&d(a), &s(b), c),
            "op_types" => {
                // each type with the pickable kinds it takes (marcam::pickables::accepts)
                let mut v = serde_json::to_value(marcam::ops::registry()).unwrap_or(Value::Null);
                for t in v.as_array_mut().into_iter().flatten() {
                    let kind = t["kind"].as_str().unwrap_or("").to_string();
                    t["picks"] = json!(pickables::accepts(&kind));
                }
                v
            }
            "check_project" => match marcam::project::Project::from_json_any(&d(a)) {
                Ok((p, upgraded)) => {
                    json!({"project": p, "upgraded": upgraded, "problems": p.check_operations()})
                }
                Err(e) => err(e),
            },
            "sim_open" => sim_open(&d(a), &s(b), c),
            "sim_seek" => sim_seek(s(a).trim().parse().unwrap_or(0)),
            "sim_warm" => sim_warm(s(a).trim().parse().unwrap_or(0.0), &s(b)),
            "sim_close" => sim_close(),
            "sim_exact" => sim_exact(),
            "exact_grid" => exact_grid(&s(a), c),
            "exact_mesh" => exact_mesh(&s(a), c),
            "exact_cast" => exact_cast(&s(a), c),
            "exact_patch" => exact_patch(&s(a), c),
            "exact_job" => exact_job(&d(a), &s(b), c),
            "import_profile" => import_profile(a, &s(b)),
            "mesh_triangles" => mesh_triangles(&d(a), &s(b), c),
            "gap_keys" => gap_keys(&s(a)),
            "gap_depths" => gap_depths(&d(a), &s(b), c),
            "gap_pick" => gap_pick(&s(a)),
            "seed_plan" => seed_plan(&s(a), &s(b)),
            "seed_plan_cache" => seed_plan_cache(&s(a)),
            "read_gcode" => read_gcode(&s(a), &s(b)),
            "add_custom" => add_custom(&s(a), &s(b)),
            "gap_fine_keys" => gap_fine_keys(&s(a)),
            "carried_mesh" => carried_mesh(&d(a), &s(b), c),
            "svg_paths" => svg_paths(&s(a), &s(b)),
            "font_paths" => font_paths(a, &s(b)),
            "estimate_gcode" => estimate_gcode(&s(a), &s(b)),
            "sim_grid" => sim_grid(&d(a), &s(b), c),
            "gpu_open" => gpu_open(&d(a), &s(b), c),
            "gpu_stats" => gpu_stats(&s(a), c),
            // project files: TOML text, and the single-file bundle (.marcam)
            "to_toml" => match marcam::project::Project::from_json_any(&d(a)) {
                Ok((p, _)) => match marcam::project_file::project_to_toml(&p) {
                    Ok(t) => json!({ "text": t }),
                    Err(e) => err(e),
                },
                Err(e) => err(e),
            },
            "bundle_write" => {
                // a = the project, b = [[name, length], ...] of the files concatenated in c
                let list: Vec<(String, usize)> = serde_json::from_slice(b).unwrap_or_default();
                let toml = match marcam::project::Project::from_json_any(&d(a)) {
                    Ok((p, _)) => match marcam::project_file::project_to_toml(&p) {
                        Ok(t) => t,
                        Err(e) => return err(e),
                    },
                    Err(e) => return err(e),
                };
                let mut files = Vec::new();
                let mut at = 0;
                for (name, n) in list {
                    let Some(bytes) = c.get(at..at + n) else {
                        return err("bundle_write: the files are shorter than their lengths");
                    };
                    files.push((name, bytes.to_vec()));
                    at += n;
                }
                json!({ "bytes": b64(&marcam::project_file::write_bundle(&toml, &files)) })
            }
            "bundle_read" => match marcam::project_file::read_bundle(c) {
                Ok((text, files)) => match marcam::project_file::to_json_text(&text)
                    .map(|t| serde_json::from_str::<Value>(&t))
                {
                    Ok(Ok(project)) => json!({
                        "project": project,
                        "files": files.iter().map(|(n, b)| json!({"name": n, "bytes": b64(b)})).collect::<Vec<_>>(),
                    }),
                    Ok(Err(e)) => err(format!("project.toml: {e}")),
                    Err(e) => err(e),
                },
                Err(e) => err(e),
            },
            other => err(format!("unknown function {other:?}")),
        }
    }
}

// the page told where a long call is (see marcam::phase): an import the JS wrapper gives
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn marcam_phase(ptr: *const u8, len: usize);
    /// (planning in step with the pool's workers) this engine's answers of set `stage` handed
    /// over; waits for every engine's and returns their length in bytes, read with
    /// `marcam_ahead_read`
    fn marcam_ahead(stage: f64, ptr: *const u8, len: usize) -> usize;
    fn marcam_ahead_read(ptr: *mut u8, len: usize);
}

/// See marcam::prefetch::Pool's sync: through the page (marcam.js's `opts.onAhead`).
fn ahead_sync(stage: u64, mine: &[u8]) -> Vec<u8> {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: `mine` is live for the call, `all` has the room said
    unsafe {
        let n = marcam_ahead(stage as f64, mine.as_ptr(), mine.len());
        let mut all = vec![0u8; n];
        if n > 0 {
            marcam_ahead_read(all.as_mut_ptr(), n);
        }
        all
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = stage;
        mine.to_vec()
    }
}

/// A plan's moves told to the page as they come (`planAndPost` with `stream: true`).
struct Stream {
    /// The project ids of the operations, by planning number.
    ids: Option<Vec<String>>,
    program: String,
    three: bool,
    /// The moves of `program` turned into points so far.
    upto: usize,
    poly: marcam::render::Polyline,
    /// When points were last sent (ms, the page's clock).
    last: f64,
    /// The operation the next points belong to (its planning number).
    op: Option<u32>,
}

impl Stream {
    fn new(ids: Option<Vec<String>>) -> Stream {
        Stream {
            ids,
            program: String::new(),
            three: false,
            upto: 0,
            poly: marcam::render::Polyline::new(false),
            last: f64::NEG_INFINITY,
            op: None,
        }
    }
}

thread_local! {
    static STREAM: std::cell::RefCell<Option<Stream>> = const { std::cell::RefCell::new(None) };
}

/// Points sent at most this often while an operation is planned (ms); each operation's last
/// ones as soon as it is done.
const STREAM_EVERY_MS: f64 = 100.0;
/// Most points in one sending (thinned past it, as the preview is).
const STREAM_MAX_POINTS: usize = 20_000;

/// The moves hook: the new moves of a program, as points `[x, r|y, a|z, kind]` (as
/// `toolpath.points`), sent to the page with which operation each run of them belongs to.
fn stream_moves(m: &marcam::MovesSoFar) {
    STREAM.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else { return };
        if st.program != m.program || st.three != m.three {
            st.program = m.program.to_string();
            st.three = m.three;
            st.upto = 0;
            st.poly = marcam::render::Polyline::new(m.three);
            st.op = None;
        } else if m.moves.len() < st.upto {
            // (moves rewritten shorter, as smoothing does: followed again from the start, nothing
            // sent twice; what was sent stays drawn until the results come)
            st.poly = marcam::render::Polyline::new(m.three);
            let (mut pts, mut marks) = (Vec::new(), Vec::new());
            st.poly.feed(m.moves, &mut pts, &mut marks);
            st.upto = m.moves.len();
            return;
        }
        let now = now_ms();
        if m.send && m.done.is_none() && now - st.last < STREAM_EVERY_MS {
            return;
        }
        let (mut pts, mut marks) = (Vec::new(), Vec::new());
        st.poly.feed(&m.moves[st.upto..], &mut pts, &mut marks);
        st.upto = m.moves.len();
        let first_op = st.op;
        if let Some(&(id, _)) = marks.last() {
            st.op = Some(id);
        }
        if !m.send || pts.is_empty() {
            return;
        }
        st.last = now;
        let kind0 = if m.three { 2u8 } else { 0 };
        let stride = pts.len().div_ceil(STREAM_MAX_POINTS).max(1);
        let mut out: Vec<f32> = Vec::with_capacity(4 * (pts.len() / stride + 8));
        let mut runs = Vec::new();
        let mut next = 0;
        let id_of = |k: u32| st.ids.as_ref().and_then(|v| v.get(k as usize)).cloned();
        if marks.first().is_none_or(|&(_, at)| at > 0) {
            runs.push(serde_json::json!({ "id": first_op.and_then(id_of), "start": 0 }));
        }
        for (i, p) in pts.iter().enumerate() {
            while next < marks.len() && marks[next].1 <= i {
                runs.push(
                    serde_json::json!({ "id": id_of(marks[next].0), "start": out.len() / 4 }),
                );
                next += 1;
            }
            let keep = stride == 1
                || i % stride == 0
                || i + 1 == pts.len()
                || !p.3
                || pts.get(i + 1).is_some_and(|q| !q.3);
            if keep {
                out.extend_from_slice(&[
                    p.0 as f32,
                    p.1 as f32,
                    p.2 as f32,
                    f32::from(kind0 + u8::from(p.3)),
                ]);
            }
        }
        let meta = serde_json::json!({
            "program": m.program,
            "done": m.done.and_then(id_of),
            "ops": runs,
        })
        .to_string();
        moves_to_js(&meta, &out);
    });
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn marcam_moves(meta: *const u8, meta_len: usize, pts: *const f32, n: usize);
    fn marcam_now() -> f64;
    fn marcam_cached(key: *const u8, key_len: usize, op: *const u8, op_len: usize);
}

/// An operation the plan cache kept, told to the host (see plan_and_post's `cache_out`).
fn cached_to_js(key: &str, op: &str) {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: both are live &str for the call
    unsafe {
        marcam_cached(key.as_ptr(), key.len(), op.as_ptr(), op.len())
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (key, op);
}

fn moves_to_js(meta: &str, pts: &[f32]) {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: both are live slices for the call
    unsafe {
        marcam_moves(meta.as_ptr(), meta.len(), pts.as_ptr(), pts.len())
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (meta, pts);
}

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: a plain import with no arguments
    unsafe {
        marcam_now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    0.0
}

fn phase_to_js(what: &str) {
    // (Mar: "the plan generation circles all progress at the same time and finish all at once")
    // which operation "[op i/n]" is, by its project id, so the page fills that one's circle only
    let with_id = what.find("[op ").and_then(|at| {
        let rest = &what[at + 4..];
        let i: usize = rest[..rest.find('/')?].parse().ok()?;
        let id = STREAM.with(|s| {
            s.borrow()
                .as_ref()?
                .ids
                .as_ref()?
                .get(i.checked_sub(1)?)
                .cloned()
        })?;
        Some(format!("{what} [id {id}]"))
    });
    let what = with_id.as_deref().unwrap_or(what);
    #[cfg(target_arch = "wasm32")]
    // SAFETY: the pointer and length are of a live &str for the call
    unsafe {
        marcam_phase(what.as_ptr(), what.len())
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = what;
}

/// Allocate `len` bytes for the host to write into.
#[no_mangle]
pub extern "C" fn fc_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Free memory from [`fc_alloc`] or a result of [`fc_call`] (`len` = its full length).
///
/// # Safety
/// `ptr` and `len` must come from `fc_alloc(len)` or be a result pointer with its length.
#[no_mangle]
pub unsafe extern "C" fn fc_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }
}

unsafe fn slice<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, len)
    }
}

/// The last panic: its message and where it was raised ("file:line:column"), as a 4-byte
/// little-endian length and that many bytes of UTF-8 (what [`fc_panic`] hands the host).
static PANIC: std::sync::Mutex<Option<Box<[u8]>>> = std::sync::Mutex::new(None);

/// What the panic hook keeps of a panic: "message at file:line:column".
fn panic_text(info: &std::panic::PanicHookInfo<'_>) -> String {
    let message = info.payload_as_str().unwrap_or("(no message)");
    match info.location() {
        Some(l) => format!("{message} at {}:{}:{}", l.file(), l.line(), l.column()),
        None => message.to_string(),
    }
}

/// The panic hook, set once: a panic's message and location are kept for [`fc_panic`]. In
/// WebAssembly a panic ends the call as a trap ("unreachable") that says nothing of what failed
/// or where; the host reads it here, and must not call the instance again (js/marcam.js).
pub fn keep_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let text = panic_text(info).into_bytes();
            let mut buf = Vec::with_capacity(4 + text.len());
            buf.extend_from_slice(&(text.len() as u32).to_le_bytes());
            buf.extend_from_slice(&text);
            // (a lock poisoned by a panic while it was held: the text is kept all the same)
            *PANIC.lock().unwrap_or_else(|e| e.into_inner()) = Some(buf.into_boxed_slice());
            before(info);
        }));
    });
}

/// The last panic as text ("message at file:line:column"), if there was one.
pub fn last_panic() -> Option<String> {
    let kept = PANIC.lock().unwrap_or_else(|e| e.into_inner());
    kept.as_ref()
        .map(|b| String::from_utf8_lossy(&b[4..]).into_owned())
}

/// The last panic, for the host after a call trapped: a pointer to a 4-byte little-endian length
/// followed by that many bytes of UTF-8 ("message at file:line:column"), or null when nothing
/// panicked. The memory stays the module's: not freed by the host.
#[no_mangle]
pub extern "C" fn fc_panic() -> *const u8 {
    match PANIC.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(b) => b.as_ptr(),
        None => std::ptr::null(),
    }
}

/// Call `name` with three byte-string arguments. Returns a pointer to a 4-byte little-endian
/// length followed by that many bytes of JSON; free it with `fc_free(ptr, 4 + length)`.
///
/// `name` "test_panic" panics with its first argument as the message (for the tests of what a
/// host does after a panic; nothing else calls it).
///
/// # Safety
/// Each pointer/length pair must describe readable memory (or be null/0).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn fc_call(
    name_ptr: *const u8,
    name_len: usize,
    a_ptr: *const u8,
    a_len: usize,
    b_ptr: *const u8,
    b_len: usize,
    c_ptr: *const u8,
    c_len: usize,
) -> *mut u8 {
    // (where a long call is, told to the page as it goes: set once)
    marcam::set_phase_hook(phase_to_js);
    marcam::set_moves_hook(stream_moves);
    marcam::set_cache_hook(cached_to_js);
    keep_panics();
    let name = String::from_utf8_lossy(slice(name_ptr, name_len)).into_owned();
    if name == "test_panic" {
        panic!("{}", String::from_utf8_lossy(slice(a_ptr, a_len)));
    }
    let out = api::call(
        &name,
        slice(a_ptr, a_len),
        slice(b_ptr, b_len),
        slice(c_ptr, c_len),
    )
    .to_string()
    .into_bytes();
    let mut buf = Vec::with_capacity(4 + out.len());
    buf.extend_from_slice(&(out.len() as u32).to_le_bytes());
    buf.extend_from_slice(&out);
    let mut buf = buf.into_boxed_slice();
    let p = buf.as_mut_ptr();
    std::mem::forget(buf);
    p
}

#[cfg(test)]
mod tests {
    use super::api;

    #[test]
    fn a_panic_is_kept_with_its_message_and_location() {
        // (the hook as `fc_call` sets it; a panic cannot unwind out of `fc_call` itself, an
        // `extern "C"` function, so its "test_panic" is tested in WebAssembly: js/test.mjs)
        super::keep_panics();
        let r = std::panic::catch_unwind(|| panic!("{}", String::from("forced by the test")));
        assert!(r.is_err());
        // (no other test of this binary panics: the last panic is this one)
        let text = super::last_panic().unwrap();
        assert!(text.starts_with("forced by the test at "), "{text}");
        let at = text.rsplit(' ').next().unwrap();
        let mut parts = at.rsplitn(3, ':');
        let (col, line, file) = (parts.next(), parts.next(), parts.next().unwrap());
        assert!(file.ends_with("lib.rs"), "{text}");
        assert!(line.unwrap().parse::<u32>().unwrap() > 0 && col.unwrap().parse::<u32>().is_ok());
        // what the host reads after the trap: the same text behind its length
        let p = super::fc_panic();
        assert!(!p.is_null());
        // SAFETY: fc_panic's pointer is to 4 bytes of length and that many bytes, kept
        let read = unsafe {
            let n = u32::from_le_bytes(*(p as *const [u8; 4])) as usize;
            std::slice::from_raw_parts(p.add(4), n).to_vec()
        };
        assert_eq!(String::from_utf8(read).unwrap(), text);
    }

    #[test]
    fn example_runs_through_the_json_api() {
        let v = api::plan_and_post(api::EXAMPLE_JOB, "", &[], r#"{"max_points": 5000}"#);
        assert!(v.get("error").is_none(), "{v}");
        let progs = v["programs"].as_array().unwrap();
        assert_eq!(progs.len(), 2);
        assert_eq!(progs[0]["lines"], 21789);
        assert_eq!(progs[1]["lines"], 15148);
        for p in progs {
            assert_eq!(p["issues"].as_array().unwrap().len(), 0);
            let pts = p["toolpath"]["points"].as_array().unwrap();
            assert!(pts.len() % 4 == 0 && pts.len() / 4 < 9000, "{}", pts.len());
            assert_eq!(p["toolpath"]["thinned"], true);
        }
        assert!(progs[0]["gouge"]["max_depth"].as_f64().unwrap() < 0.01);
        assert!(progs[0]["gcode"]
            .as_str()
            .unwrap()
            .starts_with("(Knob radial profile"));
    }

    #[test]
    fn machines_errors_and_dispatch() {
        assert_eq!(api::machine("linuxcnc")["feed_mode"], "inverse_time");
        assert!(api::machine("nope").get("error").is_some());
        let v = api::plan_and_post(api::EXAMPLE_JOB, "linuxcnc", &[], "");
        assert!(v["programs"][0]["gcode"].as_str().unwrap().contains("G93"));
        assert!(api::plan_and_post("{", "", &[], "").get("error").is_some());
        let bad = api::EXAMPLE_JOB.replace("\"tool\": 1", "\"tool\": 7");
        let v = api::plan_and_post(&bad, "", &[], "");
        assert!(v["error"].as_str().unwrap().contains("T7"));
        assert!(api::call("nope", &[], &[], &[]).get("error").is_some());
        assert_eq!(api::call("version", &[], &[], &[])["name"], "marcam");
    }

    #[test]
    fn profiles_import_limits_and_library_tools() {
        let l = api::profile_list();
        assert_eq!(l["machines"].as_array().unwrap().len(), 4);
        assert_eq!(l["libraries"][0]["id"], "makera-starter");
        let fixture = include_bytes!("../../../tests/fixtures/fusion-tool-library.json");
        let imp = api::import_profile(fixture, "My Tools.json");
        assert_eq!(imp["kind"], "tools", "{imp}");
        assert_eq!(imp["profile"]["tools"].as_array().unwrap().len(), 3);
        assert!(api::import_profile(b"nope", "x.json")
            .get("error")
            .is_some());
        // the knob on the Z1: limit warning for the 4000 mm/min cap
        let v = api::plan_and_post(api::EXAMPLE_JOB, "makera-z1-4axis", &[], "");
        assert_eq!(v["machine_id"], "makera-z1-4axis");
        let lim = v["limits"].as_array().unwrap();
        assert!(
            lim.iter()
                .any(|i| i["message"].as_str().unwrap().contains("F5209")),
            "{lim:?}"
        );
        // a job using an imported library tool, on the Carvera (alias)
        let mut job: serde_json::Value = serde_json::from_str(api::EXAMPLE_JOB).unwrap();
        job["tools"][0] = serde_json::json!({"number": 1, "library": "my-tools", "tool": "fixture-flat-3.175-12mm"});
        let opts = serde_json::json!({"libraries": [imp["profile"]]}).to_string();
        let v = api::plan_and_post(&job.to_string(), "carvera", &[], &opts);
        assert!(v.get("error").is_none(), "{v}");
        assert_eq!(v["machine_id"], "makera-carvera-4axis");
        assert!(v["programs"][0]["gcode"]
            .as_str()
            .unwrap()
            .contains("(T1 Fixture Flat 3.175*12mm)"));
        // machine given as a profile object
        let z1 = serde_json::to_string(&api::profile_list()["machines"][0]).unwrap();
        assert_eq!(
            api::plan_and_post(api::EXAMPLE_JOB, &z1, &[], "")["machine_id"],
            "makera-z1-4axis"
        );
    }

    #[test]
    fn playback_session_seeks_and_reports_rows() {
        assert_eq!(api::b64(b"Man"), "TWFu");
        assert_eq!(api::b64(b"Ma"), "TWE=");
        assert_eq!(api::b64(b"M"), "TQ==");
        assert!(api::sim_seek(5).get("error").is_some() || api::sim_seek(5)["pos"].is_number());
        let o = api::sim_open(api::EXAMPLE_JOB, r#"{"dx": 0.2, "na": 90}"#, &[]);
        assert!(o.get("error").is_none(), "{o}");
        let n = o["segments"].as_u64().unwrap() as usize;
        assert!(n > 30_000);
        assert_eq!(o["ops"].as_array().unwrap().len(), 3);
        assert_eq!(o["ops"][1]["kind"], "helical_knurl");
        assert_eq!(o["program_starts"][0], 0);
        let s = api::sim_seek(2000);
        assert_eq!(s["pos"], 2000);
        assert!(s["rows"].is_array(), "{s}");
        let s = api::sim_seek(10);
        assert_eq!(s["rows"][0], 0, "jumping back redraws all rows");
        let s = api::sim_seek(n + 100);
        assert_eq!(api::sim_close()["closed"], true);
        assert!(
            api::sim_seek(5).get("error").is_some(),
            "the playback is gone after sim_close"
        );
        assert_eq!(api::sim_close()["closed"], false);
        assert_eq!(s["pos"].as_u64().unwrap() as usize, n);
    }

    /// (review of the download warning, 2026-12-26) a 3-axis block's simulation names its rapids
    /// through the stock by move, as the bar's does: `rapid_moves` and `graze_moves`, not only
    /// the count. A rapid down into a block is planned as a rapid to 0.5 mm over it and a feed
    /// (the descent rule), so the rapid here goes across, at Z-3 after a feed down.
    #[test]
    fn a_block_simulation_names_its_rapids_through_the_stock() {
        let gcode = "G21 G90\nM3 S12000\nG0 X10 Y15 Z5\nG1 Z-3 F60\nG0 X30\nG0 Z5\nM5\n";
        let job = serde_json::json!({
            "schema_version": "0.2", "name": "rapid through a block", "models": [],
            "tools": [{"number": 1, "description": "3.175 mm flat", "kind": "flat", "diameter": 3.175, "flute_length": 12.0}],
            "setups": [{"id": "vise1", "name": "Vise", "machine": "makera-carvera-4axis", "clearance": 3.0, "spindle_rpm": 12000, "part": [],
                "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [40.0, 30.0, 0.0]},
                "holding": {"kind": "vise", "tailstock": false},
                "operations": [{"id": "op1", "name": "Slot", "type": "custom", "tool": 1, "feed": 300.0, "plunge_feed": 60.0, "gcode": gcode}],
                "outputs": [{"name": "slot", "title": "slot", "reset_a": false, "operations": ["op1"]}]}]
        })
        .to_string();
        let s = api::simulate(&job, r#"{"res": "coarse", "setup": "vise1"}"#, &[]);
        assert!(s.get("error").is_none(), "{}", s["error"]);
        assert_eq!(s["kind"], "xyz", "{s}");
        let st = &s["stocks"][0];
        assert_eq!(st["rapid_hits"], 1, "{st}");
        let moves = st["rapid_moves"].as_array().expect("rapid_moves");
        assert_eq!(moves.len(), 1, "{st}");
        assert!(st["graze_moves"].as_array().is_some(), "{st}");
        // the move is the rapid across: the program's moves as the plan numbers them
        let p = api::plan_and_post(&job, "", &[], r#"{"setup": "vise1"}"#);
        let lines = p["programs"][0]["gcode"].as_str().unwrap();
        assert!(lines.contains("G0 X30.000 Y15.000 Z-3.000"), "{lines}");
    }

    #[test]
    fn mesh_job_needs_mesh_and_simulates() {
        let job = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/knob/knob_finish.job.json"
        ))
        .unwrap();
        let stl = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/knob/knob.stl"
        ))
        .unwrap();
        assert!(api::plan_and_post(&job, "", &[], "").get("error").is_some());
        let tri = api::mesh_triangles(&job, r#"{"max_triangles": 1000}"#, &stl);
        assert_eq!(tri["total"], 10080);
        assert!(tri["triangles"].as_array().unwrap().len() <= 1000 * 9);
        assert_eq!(tri["thinned"], true);
        // profile-only job simulates fine at a coarse grid
        let s = api::simulate(api::EXAMPLE_JOB, r#"{"dx": 0.2, "na": 90}"#, &[]);
        assert!(s.get("error").is_none(), "{}", s["error"]);
        let st = s["stocks"].as_array().unwrap();
        assert_eq!(st.len(), 2);
        assert_eq!(st[0]["rapid_hits"], 0);
        assert_eq!(st[0]["gouge_cells"], 0);
        let n = s["grid"]["nx"].as_u64().unwrap() * s["grid"]["na"].as_u64().unwrap();
        assert_eq!(st[0]["r"].as_array().unwrap().len() as u64, n);
    }

    /// (2026-12-28: a stock from a file on the knob, whose part is a profile) the files given with
    /// a job are its part only where the job names one: the stock's bar, or another setup's part,
    /// was taken for the part, and the whole cut was a 10 mm gouge into it.
    #[test]
    fn a_file_that_is_not_the_part_is_not_taken_for_it() {
        // a bar 13 mm in radius, X -60 to 0
        let at = |x: f64, k: usize| {
            let a = std::f64::consts::TAU * k as f64 / 72.0;
            [x, 13.0 * a.cos(), 13.0 * a.sin()]
        };
        let mut triangles = Vec::new();
        for k in 0..72 {
            let (a, b, c, d) = (at(-60.0, k), at(0.0, k), at(0.0, k + 1), at(-60.0, k + 1));
            triangles.push([a, c, b]);
            triangles.push([a, d, c]);
            triangles.push([[0.0; 3], b, c]);
            triangles.push([[-60.0, 0.0, 0.0], d, a]);
        }
        let bar = marcam::Mesh {
            triangles,
            ..Default::default()
        }
        .to_stl();
        let mut files = marcam::mesh::BUNDLE_MAGIC.to_vec();
        files.extend((7u32).to_le_bytes());
        files.extend(b"bar.stl");
        files.extend((bar.len() as u32).to_le_bytes());
        files.extend(&bar);
        let knob = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/knob/knob.marcam.toml"
        ))
        .unwrap()
        .replace("\r\n", "\n");
        let from_file = knob.replace(
            "shape = \"cylinder\"\nradius = 12.5\nlength = 100.0",
            "shape = \"file\"\nfile = \"bar.stl\"",
        );
        assert_ne!(from_file, knob);
        // (the bar its stock, given with others or alone; the bar given, and not the project's at all)
        for (what, job, mesh) in [
            ("its stock", &from_file, &files),
            ("not its own", &knob, &files),
            ("not its own, alone", &knob, &bar),
        ] {
            let p = api::plan_and_post(job, "", mesh, "");
            assert!(p.get("error").is_none(), "{what}: {}", p["error"]);
            for g in p["programs"].as_array().unwrap() {
                let deep = g["gouge"]["max_depth"].as_f64().unwrap_or(0.0);
                assert!(deep < 0.05, "{what}: {} gouges {deep} mm", g["name"]);
            }
            let s = api::simulate(job, r#"{"dx": 0.2, "na": 90}"#, mesh);
            assert!(s.get("error").is_none(), "{what}: {}", s["error"]);
            assert_eq!(s["stocks"][0]["gouge_cells"], 0, "{what}");
        }
    }

    /// (Mar's impeller: its blades' edges ragged where the part was thinned for display) a
    /// cube of 120 000 triangles thinned to 3 000: its corners and edges where they were, every
    /// point on its faces. Merged at their cells' means, corners were cut by up to a cell.
    #[test]
    fn thinning_keeps_sharp_edges() {
        let n = 100;
        let mut tris = Vec::new();
        for axis in 0..3 {
            for side in [0.0, 10.0] {
                for i in 0..n {
                    for j in 0..n {
                        let p = |u: f64, w: f64| {
                            let mut q = [0.0; 3];
                            q[axis] = side;
                            q[(axis + 1) % 3] = u * 10.0 / n as f64;
                            q[(axis + 2) % 3] = w * 10.0 / n as f64;
                            q
                        };
                        let (i, j) = (i as f64, j as f64);
                        tris.push([p(i, j), p(i + 1.0, j), p(i + 1.0, j + 1.0)]);
                        tris.push([p(i, j), p(i + 1.0, j + 1.0), p(i, j + 1.0)]);
                    }
                }
            }
        }
        assert_eq!(tris.len(), 120_000);
        let out = api::thin_for_display(&tris, 3000).unwrap();
        assert!(
            out.len() <= 3000 && out.len() > 500,
            "{} triangles",
            out.len()
        );
        // off the surface: the distance to the nearest face of the cube
        let off = |p: &[f64; 3]| -> f64 {
            let inside = p.iter().all(|&x| (0.0..=10.0).contains(&x));
            let d: f64 = p
                .iter()
                .map(|&x| x.abs().min((x - 10.0).abs()))
                .fold(f64::INFINITY, f64::min);
            let out: f64 = p
                .iter()
                .map(|&x| (-x).max(x - 10.0).max(0.0).powi(2))
                .sum::<f64>()
                .sqrt();
            if inside {
                d
            } else {
                out
            }
        };
        let worst = out.iter().flatten().map(off).fold(0.0, f64::max);
        assert!(worst < 1e-6, "a point {worst} mm off the cube's faces");
        for c in [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 10.0],
            [10.0, 10.0, 10.0],
        ] {
            let near = out
                .iter()
                .flatten()
                .map(|p| {
                    ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            assert!(near < 1e-6, "corner {c:?}: nearest point {near} mm away");
        }
    }
}
