//! `marcam` command-line interface.

use marcam::{
    gouge_check, limits_for, load_mesh, plan_with_mesh, post, render, sim, simulate_job,
    verify_gcode, FeedMode, Job, Limits, Machine, Mesh,
};
use std::io::Write;

mod mcp;
mod profiles_cmd;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
marcam - 4th-axis rotary CAM engine

USAGE:
  marcam run <job.json> [--machine <id|file|url>] [--out <dir>]
      Plan the job, write one .nc file and one .png preview per program, verify
      each program and check it against the machine's limits, the holder and
      shank, gouges and rapids through the stock (as the web app's simulation
      finds them), and first its operations against their types (`ops check`).
      Exits 1 on any of them. The machine is
      --machine, else the job's \"machine\", else makera-z1-4axis. Built in:
      makera-z1-4axis, makera-carvera-4axis, makera-carvera-air-4axis,
      linuxcnc-4axis (see `marcam profiles list`).
  marcam add-custom <project> <setup-id> <file.nc> [--tool <n>] [--verbatim] [--import-nc] [--name <text>]
                    [--out <file>] [--json]
      (--import-nc: as an Import NC operation, whose T/M6 tool changes are the project's tools
      by number, changed in the middle of it; not with --verbatim.)
      Add a custom toolpath to a setup: G-code written elsewhere (a script, another CAM,
      an AI), in the setup's frame (a vise: X Y Z, the tool tip; the 4th axis: X along the
      bar, Z the radius, A degrees). Its tool: --tool, else the program's T word when the
      project has that tool, else the setup's first. What the program can't be read or
      planned with is printed with its line numbers; then it is planned (simulated, checked
      and estimated like the others). Writes the project (--out, else in place).
      --verbatim posts the program's own lines instead of re-posting them.
  marcam replace-model <project.json> <model-id> <new.stl|.3mf|.step|.sc> [--out <file>] [--json]
      Replace a mesh model with a new part (placement, setups, tools and operations
      kept) and find every operation's picks again on it. Operations whose picked
      features are gone (or match ambiguously) are put in error: kept, left out of
      the G-code until picked again. Writes the project (--out, else in place) and
      prints each operation's outcome; exits 1 when some are in error.
  marcam features <project> adopt|list|repick [<feature-id> <pickable-id>...] [--out <file>] [--json]
      Machining features (STEP-NC-style): adopt gives operations that picked the same
      features one shared feature each (found again once when the model is replaced);
      list prints each feature with the operations that cut it (--json: the listing as
      JSON); repick sets a feature to the pickables named (ids from `marcam pickables`)
      and derives its operations again. adopt and repick write the project (--out, else
      in place, as JSON).
  marcam convert <file> [--out <file.marcam.toml>] [--json] [--bundle <file.marcam>]
      A project or job (TOML, JSON, or a .marcam bundle) as a TOML project (the format
      marcam writes); --json writes JSON instead; --bundle writes a single-file bundle with
      the files it names (the parts' and a stock's from a file).
  marcam upgrade <job.json> [--out <project.marcam.toml>] [--json]
      Convert a 0.1 job to a 0.2 project (models, tools, setups, operations).
      run/simulate/toolpath accept either version.
  marcam faces <job-or-project.json> [--model <id>] [--crease <deg>]
      Face regions of each model (split at sharp edges) with their stable ids,
      for an operation's geometry selection (kind faces, with model and ids).
  marcam pickables <project.json> [--setup <id>] [--model <id>] [--index <deg>]
                  [--type <operation>] [--json]
      The features of a setup's part an operation can be pointed at: holes,
      pockets, flat faces, edge loops, walls, surfaces (vise, indexed at --index) or
      cylindrical and revolved bands (rotary). --type: only those it takes.
  marcam check-picks <project> [--setup <id>] [--step <mm>] [--json]
      Whether each operation with picked faces stays on them: every feed move stepped
      along (--step, default 0.2 mm) with the true tool against the part's faces, picked
      and not. Prints each such operation's poses on the part, the poses touching a face
      not picked and none picked (off the picks), how far from the picks the furthest is
      (reach) and the deepest cut under the stock to leave into a face not picked
      (gouge). All setups, or --setup's. Exits 1 when an operation is off its picks.
  marcam work-zero <project> [--setup <id>] [--faces] [--json]
                  [--set <point>] [--offset <x,y,z>] [--wcs <G54..>] [--out <file>]
      A setup's work zero (its WCS): where it is, and the points it can be put at
      (the stock's and the part's corners and centres; --faces: the part's faces'
      centres, holes' and cylinders' axes; on the 4th axis: ends along X). --set
      anchors it to one by its name or face id (\"setup\" takes the anchor off),
      --offset moves it from there (4th axis: X only), --wcs picks the register.
      Writes the project (--out, else in place).
  marcam wizard tool-sequence <project> --setup <id> --op <id> --tools <n,n,..> [--out <file>]
      (Survey item 26) Which of the tools to rough a 3D roughing with, biggest first and
      the rest as rest roughing: every sequence ending with the smallest planned, timed and
      simulated; the fastest that leaves no more than the smallest alone replaces the
      operation. Prints each sequence tried; writes the project (--out .toml or .json).
  marcam wizard knurl <job-or-project.json> [--params <p.json>] [--out <file>]
      Add turning, a diamond knurl on the body face and a V-bit front chamfer,
      derived from the model's faces (defaults: the Z1 knob).
  marcam wizard flip <project> --setup <id> [--params <p.json>] [--out <file>]
      (survey item 36) The setup's cut-outs stop at the part's bottom; a setup after it takes
      the block turned over about X and faces it down to the part's old bottom. Params
      register = dowels (in --params): two holes through the block on the flip axis, checked first.
  marcam ops list | show <type> | check <job-or-project.json>
  marcam ops defaults <type> <job-or-project.json> [--setup id] [--tool n] [--machine id]
      A new operation with every parameter filled from the setup's tools,
      spindle, machine limits and part faces.
      The operation registry: types, parameters (units, defaults, limits),
      accepted tools and geometry; check validates a file's operations.
  marcam profiles list|show|import|export|dir ...
      Machine profiles and tool libraries (`marcam profiles help`).
  marcam estimate <file.nc> [--machine <id|file|url>] [--lookahead <blocks>]
      Estimate the machining time of any G-code file: feeds as the machine's
      controller reads them (degrees-as-length, linear-only, inverse time), rapids,
      acceleration and corner slow-downs, dwells and tool changes. `run` prints the
      same per program, per operation and in total.
  marcam verify <file.nc> [--plunge <mm/min>] [--safe <radius>] [--ramp <deg>]
      Check G-code for over-fast Z descents and low X/A rapids.
      Defaults: --plunge 60, --safe = highest Z reached by a G0 move.
  marcam toolpath <job.json>
      Print the machine-neutral toolpath IR as JSON.
  marcam simulate <job.json> [--out <dir>] [--sim-res coarse|normal|fine|ultra]
                [--dx <mm>] [--na <cells>] [--gpu]
      Simulate material removal of all programs in order on a radial heightmap
      (default fine: 0.05 mm x 720 cells around; coarse 0.2 x 180, normal
      0.1 x 240, ultra 0.025 x 1440), compare with the part, and write a
      <program>_stock.png per program. Fails on rapids through stock or gouges.
  marcam text-paths <font.ttf|.otf> --text <text> [--height <mm>] [--at <x,y>]
                    [--rotate <deg>] [--tolerance <mm>]
      (Survey item 44) Text in a TrueType/OpenType font as closed outlines (JSON
      {paths: ...}) for a V-carve's or an engraving's paths.
  marcam left3d <project> [--h <mm>] [--reach <mm>] [--json] [--faces [--picks <id,...>]] [--vectors [--spacing <mm>]]
      What is left on the finished part in 3D: every program replayed through a
      tri-dexel stock (--h, default 0.1 mm), each point of its surface measured
      against the part's mesh (a rotary job). Inside corners a ball of --reach
      (default: the job's smallest ball's radius) cannot reach are counted apart.
      Exits 1 when more than 0.05 mm is left anywhere it can reach.
      --faces: face by face instead (each face region, or the --picks given): the
      stock left along each point's normal, the deepest gouge, how many degrees
      round the axis a tool square to X may lean there (0: no 4-axis pass
      reaches it), and the triangles left for a rest finish as one painted id
      to pick. Exits 1 when a face has more than 0.05 mm left.
      --vectors: by point vectors instead (rotary and vise jobs): the surface sampled
      --spacing mm apart (default 0.2), each point's segment along its normal (2 mm
      out, 2 mm in) clipped by every tool pose 0.05 mm apart. Exits 1 on a gouge.
  marcam surface-finish <project> [--picks <id,...>] [--spacing <mm>] [--window <mm>]
                         [--step <mm>] [--json]
      The finish the toolpaths leave, measured on the exact simulated stock: at a site
      every --spacing mm (default 1) of the part (or of the faces --picks names), the
      scallop of the stock left over the part within --window mm (default 1) along
      four lines 45 degrees apart, rays --step mm apart (default 0.02): a cusp's height
      over the higher valley beside it (a step to rest material is not one), whatever
      the tool, the surface's slope or the 4th axis.
      Prints its spread over <=0.005/0.010/0.020/0.050/0.100 mm bins, percentiles, an
      Ra estimate, and the uncut (the valley under the site over 0.1 mm left) and overcut sites.
  marcam coverage <project> [--setup <id>] [--spacing <mm>] [--tolerance <mm>] [--gouge <mm>]
                  [--ball <radius mm>] [--window <mm>] [--step <mm>] [--json]
      How well the finished surface matches the part, measured on the exact simulated
      stock at a site every --spacing mm (default 0.5) of the part's surface: the
      material left (max, p95, median, mean; the area with more than --tolerance,
      default 0.02 mm), the scallop between passes, the area cut more than --gouge
      (default 0.02 mm) below the surface, the area left uncut (over 0.1 mm) and the
      area a ball of --ball (default: the smallest ball that cuts) cannot fit into.
      For the whole part, by the way its faces look (4th axis: floor, wall sides, faces
      along X; vise: top, walls, under), and for each operation: the surface it was the
      last to cut, what was left after it on its picked faces (or the part), and for a
      ball tool the spacing between neighbouring passes (ball centres): its regular
      passes, rotary flowline's fillet pencil passes and edge-wrap levels (each kind
      among its own passes), and all passes together. A report only:
      it writes no file and exits 0 whatever it finds. The first setup, or --setup's.
  marcam mesh-info <file.stl|file.3mf>
      Print triangle count, bounding box and largest radius about X.
  marcam suggest <file.stl|file.3mf> [--margin 2] [--reach 12] [--json]
      The smallest block for the part (laid flat, rounded up to stock sizes) and the fewest
      3-axis setups that reach its faces (--reach: the tool's flute length; 0: any depth).

SOLIDCRAFT DESIGNS (the marcam-step command):
  A SolidCraft design (.sc) is read wherever a part file is (mesh-info, suggest, a project's
  model, replace-model ...), built at its own values, or at these, on any command:
  --param NAME=EXPR    a parameter's value, as SolidCraft takes it (90, \"90 mm\", \"width / 2\");
                       repeat it for several
  --configuration ROW  the design's configuration row, applied first
  replace-model with a design keeps the values in the model (`solidcraft`), and finds each
  pick first by its faces' names in the design.
";

/// The `marcam` command: its arguments from the command line. (The `marcam-step` command of
/// crates/marcam-step is this with the STEP reader installed first.)
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

struct Opts {
    positional: Vec<String>,
    flags: Vec<(String, String)>,
}

fn parse(args: &[String], known: &[&str]) -> Result<Opts, String> {
    let mut o = Opts {
        positional: Vec::new(),
        flags: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(name) = a.strip_prefix("--") {
            // `name?` in `known`: a switch without a value
            if known.contains(&format!("{name}?").as_str()) {
                o.flags.push((name.to_string(), "on".into()));
                continue;
            }
            if !known.contains(&name) {
                return Err(format!("unknown option --{name}\n\n{USAGE}"));
            }
            let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
            o.flags.push((name.to_string(), v.clone()));
        } else {
            o.positional.push(a.clone());
        }
    }
    Ok(o)
}

impl Opts {
    fn flag(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn has(&self, name: &str) -> bool {
        self.flag(name).is_some()
    }

    fn one_input(&self) -> Result<&str, String> {
        match self.positional.as_slice() {
            [p] => Ok(p),
            _ => Err(format!("expected exactly one input file\n\n{USAGE}")),
        }
    }
}

/// A project or job file's text: TOML or JSON as it is, a bundle's (.marcam) project.toml.
fn read(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if marcam::project_file::is_bundle(&bytes) {
        let (text, _) =
            marcam::project_file::read_bundle(&bytes).map_err(|e| format!("{path}: {e}"))?;
        return Ok(text);
    }
    String::from_utf8(bytes).map_err(|_| format!("{path}: not a text file"))
}

/// The folder a project's files are found in: its own, or, for a bundle (.marcam), a
/// temporary folder its files are taken out to.
fn project_dir(path: &str) -> PathBuf {
    let own = Path::new(path)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let Ok(bytes) = std::fs::read(path) else {
        return own;
    };
    if !marcam::project_file::is_bundle(&bytes) {
        return own;
    }
    let Ok((_, files)) = marcam::project_file::read_bundle(&bytes) else {
        return own;
    };
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    let dir = std::env::temp_dir().join(format!("marcam-bundle-{:016x}", h.finish()));
    for (name, data) in files {
        // (paths inside the bundle only: no "..")
        if name.split(['/', '\\']).any(|c| c == "..") {
            continue;
        }
        let f = dir.join(&name);
        if let Some(parent) = f.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(f, data);
    }
    dir
}

/// A project's operations checked against their types (`ops check`: parameters missing,
/// unknown or out of range, a tool of the wrong shape, one in a setup it does not fit). A 0.1
/// job: none. (A pocket's stepover of 2, twice the tool's width, was planned and cut without a
/// word: `run`, `simulate` and `toolpath` never checked.)
fn operation_problems(path: &str) -> Vec<String> {
    read(path)
        .ok()
        .and_then(|t| marcam::project::Project::from_json_any(&t).ok())
        .map(|(p, _)| p.check_operations())
        .unwrap_or_default()
}

/// [`operation_problems`] said on stderr as warnings (`simulate`, `toolpath`).
fn warn_operations(path: &str) {
    for e in operation_problems(path) {
        eprintln!("warning: operation check: {e}");
    }
}

/// Read a job (0.1) or project (0.2; its setups are planned one after another as one job
/// each), resolving tool references against the built-in and imported libraries.
fn load_job(path: &str) -> Result<Job, String> {
    let reg = profiles_cmd::Registry::load();
    // (Mar, 2026-12-10: simulate on a setup whose stock is a mesh file read no file, as plan
    // did) the project's files read from beside it, or its bundle: a stock from a file is
    // that file, the faces picked on a part found
    let dir = project_dir(path);
    let meshes = |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let mut jobs = marcam::project::jobs_from_any_with(&read(path)?, &reg.libraries(), &meshes)
        .map_err(|e| format!("{path}: {e}"))?;
    if jobs.len() > 1 {
        eprintln!(
            "note: {path} has {} setups; planning the first ({})",
            jobs.len(),
            jobs[0].0
        );
    }
    if jobs.is_empty() {
        return Err(format!("{path}: no setups"));
    }
    Ok(jobs.swap_remove(0).1)
}

fn cmd_wizard_knurl(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (mut p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let w: marcam::wizards::KnurlWizard = match o.flag("params") {
        Some(f) => serde_json::from_str(&read(f)?).map_err(|e| format!("{f}: {e}"))?,
        None => Default::default(),
    };
    let dir = project_dir(path);
    let models = p.models.clone();
    let meshes = |id: &str| match &models.iter().find(|m| m.id == id)?.kind {
        marcam::project::ModelKind::Mesh(src) => src.load(&dir).ok(),
        _ => None,
    };
    let res = w.run(&mut p, &meshes)?;
    for n in &res.notes {
        eprintln!("note: {n}");
    }
    eprintln!(
        "added operations {} and outputs {}",
        res.operations.join(", "),
        res.outputs.join(", ")
    );
    let text = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?
        + "
";
    match o.flag("out") {
        Some(out) => std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))?,
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

/// (survey item 36) The flip wizard: [`marcam::wizards::FlipWizard`].
fn cmd_wizard_flip(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (mut p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let mut w: marcam::wizards::FlipWizard = match o.flag("params") {
        Some(f) => serde_json::from_str(&read(f)?).map_err(|e| format!("{f}: {e}"))?,
        None => Default::default(),
    };
    if let Some(s) = o.flag("setup") {
        w.setup = s.to_string();
    }
    let dir = project_dir(path);
    let setup = p
        .setups
        .iter()
        .find(|s| s.id == w.setup)
        .ok_or(format!("no setup {:?}", w.setup))?;
    // the part's lowest and highest Z: its meshes' bounds
    let mut z = [f64::INFINITY, f64::NEG_INFINITY];
    let mut x = [f64::INFINITY, f64::NEG_INFINITY];
    for id in &setup.part {
        if let Some(m) = p.models.iter().find(|m| &m.id == id) {
            if let marcam::project::ModelKind::Mesh(src) = &m.kind {
                let mesh = src.load(&dir).map_err(|e| format!("model {id}: {e}"))?;
                if let Some((lo, hi)) = mesh.bounds() {
                    z = [z[0].min(lo[2]), z[1].max(hi[2])];
                    x = [x[0].min(lo[0]), x[1].max(hi[0])];
                }
            }
        }
    }
    if !z[0].is_finite() {
        return Err("flip wizard: the setup's part has no mesh to find its bottom from".into());
    }
    let res = w.run_xy(&mut p, z, x[0].is_finite().then_some(x))?;
    for n in &res.notes {
        eprintln!("note: {n}");
    }
    let text = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())? + "\n";
    match o.flag("out") {
        Some(out) => std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))?,
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_wizard_tool_sequence(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let need = |k: &str| o.flag(k).ok_or(format!("--{k} is needed"));
    let tools: Vec<u32> = need("tools")?
        .split(',')
        .map(|t| t.trim().parse().map_err(|_| format!("--tools: {t}")))
        .collect::<Result<_, _>>()?;
    let w = marcam::wizards::ToolSequence {
        setup: need("setup")?.to_string(),
        op: need("op")?.to_string(),
        tools,
    };
    let dir = project_dir(path);
    let setup = p
        .setups
        .iter()
        .find(|s| s.id == w.setup)
        .ok_or(format!("no setup {:?}", w.setup))?;
    let mesh = setup
        .part
        .iter()
        .find_map(|id| match &p.models.iter().find(|m| &m.id == id)?.kind {
            marcam::project::ModelKind::Mesh(src) => src.load(&dir).ok(),
            _ => None,
        })
        .ok_or("the setup's part has no mesh model")?;
    let reg = profiles_cmd::Registry::load();
    let (out, tried) = marcam::wizards::tool_sequence(&p, &reg.libraries(), &mesh, &w)?;
    for (k, t) in tried.iter().enumerate() {
        let tools: Vec<String> = t.tools.iter().map(|n| format!("T{n}")).collect();
        eprintln!(
            "{} {:<16} {:>4.0} min {:02.0} s, {} cells over 0.5 mm",
            if k == 0 { "chosen:" } else { "       " },
            tools.join(" then "),
            (t.seconds / 60.0).floor(),
            t.seconds % 60.0,
            t.over
        );
    }
    let text = match o.flag("out") {
        Some(f) if f.ends_with(".toml") => marcam::project_file::project_to_toml(&out)?,
        _ => serde_json::to_string_pretty(&out).map_err(|e| e.to_string())? + "\n",
    };
    match o.flag("out") {
        Some(f) => std::fs::write(f, text).map_err(|e| format!("{f}: {e}"))?,
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_text_paths(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let font = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let num = |k: &str, d: f64| -> Result<f64, String> {
        o.flag(k)
            .map_or(Ok(d), |v| v.parse().map_err(|_| format!("--{k}: {v}")))
    };
    let at: Vec<f64> = match o.flag("at") {
        Some(v) => v
            .split(',')
            .map(|x| x.trim().parse().map_err(|_| format!("--at: {v}")))
            .collect::<Result<_, _>>()?,
        None => vec![0.0, 0.0],
    };
    if at.len() != 2 {
        return Err("--at x,y".into());
    }
    let paths = marcam::engrave::font_text(
        &font,
        o.flag("text").ok_or("--text is needed")?,
        num("height", 5.0)?,
        [at[0], at[1]],
        num("rotate", 0.0)?,
        num("tolerance", 0.01)?,
    )
    .map_err(|e| format!("{path}: {e}"))?;
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    let paths: Vec<Vec<[f64; 2]>> = paths
        .iter()
        .map(|p| p.iter().map(|q| [r(q[0]), r(q[1])]).collect())
        .collect();
    eprintln!("{} outlines", paths.len());
    println!("{}", serde_json::json!({ "paths": paths }));
    Ok(ExitCode::SUCCESS)
}

fn cmd_faces(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let dir = &*project_dir(path);
    let crease: f64 = o.flag("crease").map_or(Ok(30.0), |v| {
        v.parse().map_err(|_| format!("--crease: {v}"))
    })?;
    for m in &p.models {
        if o.flag("model").is_some_and(|want| want != m.id) {
            continue;
        }
        let mesh = match &m.kind {
            marcam::project::ModelKind::Profile(prof) => Mesh::revolve(prof, 360),
            marcam::project::ModelKind::Mesh(src) => src.load(dir).map_err(|e| e.to_string())?,
        };
        let (regions, _) = marcam::geometry::face_regions(&mesh, crease);
        println!("model {} ({} faces):", m.id, regions.len());
        for r in &regions {
            let a = r.a.map_or("all round".to_string(), |a| {
                format!("A {:.1}..{:.1}", a[0], a[1])
            });
            println!(
                "  {}  {:<9} X {:>8.3}..{:<8.3} R {:.3}..{:.3}  {a}  area {:.1} mm2",
                r.id, r.shape, r.x[0], r.x[1], r.r[0], r.r[1], r.area
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_ops(args: &[String]) -> Result<ExitCode, String> {
    match args.first().map(String::as_str) {
        None | Some("list") => {
            for t in marcam::ops::registry() {
                println!(
                    "{:<16} {:<10} {} (tools: {}; geometry: {})",
                    t.kind,
                    t.group,
                    t.title,
                    t.tool_shapes.join("/"),
                    t.geometry.join("/")
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("show") => {
            let kind = args.get(1).ok_or("ops show <type>")?;
            let t = marcam::ops::find(kind).ok_or(format!("unknown operation type {kind:?}"))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&t).map_err(|e| e.to_string())?
            );
            Ok(ExitCode::SUCCESS)
        }
        Some("defaults") => {
            let kind = args.get(1).ok_or(
                "ops defaults <type> <job-or-project.json> [--setup id] [--tool n] [--machine id]",
            )?;
            let o = parse(&args[2..], &["setup", "tool", "machine"])?;
            let path = o.one_input()?;
            let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
                .map_err(|e| format!("{path}: {e}"))?;
            let reg = profiles_cmd::Registry::load();
            let machine = match o.flag("machine") {
                Some(m) => Some(profiles_cmd::resolve_machine(&reg, m)?),
                None => None,
            };
            let tool = o
                .flag("tool")
                .map(|t| t.parse::<u32>().map_err(|_| format!("--tool: {t}")))
                .transpose()?;
            let setup = o
                .flag("setup")
                .map(str::to_string)
                .or_else(|| p.setups.first().map(|s| s.id.clone()))
                .ok_or("no setups")?;
            let dir = project_dir(path);
            let models = p.models.clone();
            let meshes = |id: &str| match &models.iter().find(|m| m.id == id)?.kind {
                marcam::project::ModelKind::Mesh(src) => src.load(&dir).ok(),
                _ => None,
            };
            let v = p.op_defaults(
                kind,
                &setup,
                tool,
                &[],
                &reg.libraries(),
                machine.as_ref(),
                &meshes,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
            );
            Ok(ExitCode::SUCCESS)
        }
        Some("check") => {
            let path = args.get(1).ok_or("ops check <job-or-project.json>")?;
            let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
                .map_err(|e| format!("{path}: {e}"))?;
            let errs = p.check_operations();
            for e in &errs {
                println!("{e}");
            }
            println!(
                "{path}: {} operation(s) checked, {} problem(s)",
                p.setups.iter().map(|s| s.operations.len()).sum::<usize>(),
                errs.len()
            );
            Ok(if errs.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Some(other) => Err(format!(
            "unknown ops command {other:?} (list, show <type>, check <file>)"
        )),
    }
}

/// Add a custom toolpath (G-code) to `setup` of `project` (a 0.2 project's JSON): the
/// engine's `add_custom` (see marcam_wasm), so the CLI, MCP, Python and the web app add it
/// alike. Returns the project, the new operation's id and the program as read.
pub fn add_custom(
    project: &serde_json::Value,
    setup: &str,
    gcode: &str,
    tool: Option<u32>,
    verbatim: bool,
    name: Option<&str>,
    import_nc: bool,
) -> Result<(serde_json::Value, String, marcam::gcode_in::Program), String> {
    let opts = serde_json::json!({"setup": setup, "gcode": gcode, "tool": tool, "verbatim": verbatim, "name": name, "type": import_nc.then_some("import_nc")});
    let r = marcam_wasm::api::call(
        "add_custom",
        project.to_string().as_bytes(),
        opts.to_string().as_bytes(),
        &[],
    );
    if let Some(e) = r.get("error").filter(|e| !e.is_null()) {
        return Err(e.as_str().map(str::to_string).unwrap_or(e.to_string()));
    }
    let rotary = r["frame"] == "rotary";
    let frame = if rotary {
        marcam::gcode_in::Frame::Rotary
    } else {
        marcam::gcode_in::Frame::Three
    };
    Ok((
        r["project"].clone(),
        r["operation"].as_str().unwrap_or("").to_string(),
        marcam::gcode_in::read(gcode, frame),
    ))
}

fn cmd_add_custom(o: &Opts) -> Result<ExitCode, String> {
    let [path, setup, nc] = o.positional.as_slice() else {
        return Err(format!(
            "expected <project> <setup-id> <file.nc>\n\n{USAGE}"
        ));
    };
    let text = read(path)?;
    let json_text = marcam::project_file::to_json_text(&text)
        .map(|c| c.into_owned())
        .unwrap_or(text.clone());
    let (p, _) =
        marcam::project::Project::from_json_any(&json_text).map_err(|e| format!("{path}: {e}"))?;
    let project = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    let gcode = std::fs::read_to_string(nc).map_err(|e| format!("{nc}: {e}"))?;
    let tool = match o.flag("tool") {
        Some(t) => Some(
            t.trim_start_matches(['T', 't'])
                .parse::<u32>()
                .map_err(|_| format!("--tool {t}: a tool number"))?,
        ),
        None => None,
    };
    let (doc, id, prog) = add_custom(
        &project,
        setup,
        &gcode,
        tool,
        o.has("verbatim"),
        o.flag("name"),
        o.has("import-nc"),
    )?;
    // planned as it will be: its errors stop it here
    let dir = project_dir(path);
    let (jobs_err, issues) = match marcam::project::jobs_from_any_with(
        &doc.to_string(),
        &marcam::profiles::builtin_libraries(),
        &|src| src.load(&dir).ok(),
    ) {
        Ok(jobs) => {
            let mut notes = Vec::new();
            let mut err = None;
            for (sid, job) in &jobs {
                if sid != setup {
                    continue;
                }
                match plan_job(job, path) {
                    Ok(tps) => {
                        for tp in &tps {
                            notes.extend(tp.notes.iter().filter(|n| n.contains("line ")).cloned());
                        }
                    }
                    Err(e) => err = Some(e),
                }
            }
            (err, notes)
        }
        Err(e) => (Some(e.to_string()), Vec::new()),
    };
    let target = o.flag("out").unwrap_or(path);
    let out_text = if target.ends_with(".json") {
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n"
    } else {
        marcam::project_file::convert_to_toml(&doc.to_string())?
    };
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "operation": id, "file": target, "feeds": prog.steps.iter().filter(|s| !s.rapid).count(),
                "tools": prog.tools, "warnings": prog.warnings, "errors": prog.errors, "plan_error": jobs_err,
            }))
            .map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "{id}: {} feed moves read from {nc}",
            prog.steps.iter().filter(|s| !s.rapid).count()
        );
        for w in &prog.warnings {
            println!("  warning: {w}");
        }
        for e in &prog.errors {
            println!("  error: {e}");
        }
        let _ = &issues;
        if let Some(e) = &jobs_err {
            println!("  not planned: {e}");
        }
    }
    if jobs_err.is_some() || !prog.errors.is_empty() {
        // (not written: the project as it was)
        eprintln!("{target} not written: the program can't be planned as it is");
        return Ok(ExitCode::from(1));
    }
    std::fs::write(target, out_text).map_err(|e| format!("{target}: {e}"))?;
    if !o.has("json") {
        println!("wrote {target}");
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_replace_model(o: &Opts) -> Result<ExitCode, String> {
    let [path, model, mesh] = o.positional.as_slice() else {
        return Err(format!(
            "expected <project.json> <model-id> <new mesh file>\n\n{USAGE}"
        ));
    };
    let dir = project_dir(path);
    let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let project = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    // the model names its file relative to the project's folder when it is in it
    let mesh_path = Path::new(mesh);
    let file = std::fs::canonicalize(mesh_path)
        .ok()
        .and_then(|m| {
            std::fs::canonicalize(&dir)
                .ok()
                .and_then(|d| m.strip_prefix(d).ok().map(Path::to_path_buf))
        })
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| {
            std::path::absolute(mesh_path)
                .unwrap_or(mesh_path.to_path_buf())
                .to_string_lossy()
                .into_owned()
        });
    // (a design: its faces' names, and the values it is built at kept in the model)
    let (names, entry) = design_entry(mesh_path, &file)?;
    let (mut out, report) = marcam::replace::replace_model_named(
        &project,
        model,
        &file,
        &|src| {
            let mut src = src.clone();
            if entry.is_some() {
                src.solidcraft = entry.clone();
            }
            src.load(&dir).map_err(|e| e.to_string())
        },
        &marcam::replace::inline_tool_diameter,
        names.as_ref(),
    )?;
    if let Some(e) = &entry {
        set_design_entry(&mut out, model, e)?;
    }
    let target = o.flag("out").unwrap_or(path);
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())? + "\n";
    std::fs::write(target, text).map_err(|e| format!("{target}: {e}"))?;
    let bad = report.iter().filter(|r| !r.ok).count();
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"file": file, "operations": report}))
                .map_err(|e| e.to_string())?
        );
    } else {
        println!("model {model} is now {file}; wrote {target}");
        for r in &report {
            match &r.error {
                None => println!("  {}/{}: {} pick(s) found again", r.setup, r.op, r.picks),
                Some(e) => println!("  {}/{}: ERROR {e}", r.setup, r.op),
            }
        }
        println!("{} operation(s) with picks, {bad} in error (left out of the G-code until picked again)", report.len());
    }
    Ok(if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// For a part that is a design (by its name): its faces' names, built at the values set on the
/// command line, and the model's `solidcraft` entry (the design `file`, those values).
pub(crate) fn design_entry(
    path: &Path,
    file: &str,
) -> Result<
    (
        Option<marcam::replace::FaceNames>,
        Option<marcam::job::SolidCraftSource>,
    ),
    String,
> {
    if !marcam::mesh::is_design_name(&path.to_string_lossy()) {
        return Ok((None, None));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let d = marcam::mesh::read_design(&bytes, &[], None)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let (values, configuration) = marcam::mesh::design_values();
    Ok((
        Some(marcam::replace::FaceNames {
            names: d.face_names,
            inferred: d.inferred,
        }),
        Some(marcam::job::SolidCraftSource {
            file: file.to_string(),
            values: values.into_iter().collect(),
            configuration,
        }),
    ))
}

/// Model `model`'s `solidcraft` entry in project JSON `p`.
pub(crate) fn set_design_entry(
    p: &mut serde_json::Value,
    model: &str,
    e: &marcam::job::SolidCraftSource,
) -> Result<(), String> {
    let m = p["models"]
        .as_array_mut()
        .and_then(|ms| ms.iter_mut().find(|m| m["id"] == model))
        .ok_or(format!("the project has no model {model:?}"))?;
    m["solidcraft"] = serde_json::to_value(e).map_err(|e| e.to_string())?;
    Ok(())
}

/// `marcam features`: adopt, list or repick (survey item 44).
fn cmd_features(o: &Opts) -> Result<ExitCode, String> {
    let (path, what, rest) = match o.positional.as_slice() {
        [p, w, rest @ ..] => (p, w.as_str(), rest),
        _ => return Err(format!("expected <project> adopt|list|repick\n\n{USAGE}")),
    };
    let dir = project_dir(path);
    let (p, _) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let project = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    let write = |v: &serde_json::Value| -> Result<String, String> {
        let target = o.flag("out").unwrap_or(path).to_string();
        let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
        std::fs::write(&target, text).map_err(|e| format!("{target}: {e}"))?;
        Ok(target)
    };
    match what {
        "adopt" => {
            let (out, made) = marcam::features::adopt(&project)?;
            let target = write(&out)?;
            println!(
                "{} new feature(s): {}; wrote {target}",
                made.len(),
                made.join(", ")
            );
        }
        "list" => {
            let l = marcam::features::listing(&project, &|_, _| None);
            if o.has("json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&l).map_err(|e| e.to_string())?
                );
            } else {
                for f in l["features"].as_array().into_iter().flatten() {
                    println!(
                        "{} {} ({}, {} in setup {}){}",
                        f["id"].as_str().unwrap_or(""),
                        f["name"].as_str().unwrap_or(""),
                        f["kind"].as_str().unwrap_or(""),
                        f["count"],
                        f["setup"].as_str().unwrap_or(""),
                        f["error"]
                            .as_str()
                            .map(|e| format!(": ERROR {e}"))
                            .unwrap_or_default()
                    );
                    for w in f["workingsteps"].as_array().into_iter().flatten() {
                        println!(
                            "  {} {} (T{}){}",
                            w["type"].as_str().unwrap_or(""),
                            w["name"].as_str().unwrap_or(""),
                            w["tool"],
                            w["error"]
                                .as_str()
                                .map(|e| format!(": ERROR {e}"))
                                .unwrap_or_default()
                        );
                    }
                }
                let n = l["other_operations"].as_array().map_or(0, Vec::len);
                println!("{n} operation(s) cut no feature");
            }
        }
        "repick" => {
            let [id, picks @ ..] = rest else {
                return Err("expected repick <feature-id> <pickable-id>...".into());
            };
            let f = p
                .features
                .iter()
                .find(|f| &f.id == id)
                .ok_or_else(|| format!("no feature {id}"))?;
            let (_, part, frame) =
                marcam::pickables::setup_part(&p, Some(&f.setup), None, f.index_a, &|src| {
                    src.load(&dir).map_err(|e| e.to_string())
                })?;
            let list = marcam::pickables::pickables(&part, frame);
            let sigs = picks
                .iter()
                .map(|k| {
                    list.iter()
                        .find(|x| &x.id == k)
                        .map(|x| x.signature.clone())
                        .ok_or_else(|| format!("no pickable {k} in setup {}", f.setup))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let v = marcam::features::repick(&project, id, sigs)?;
            let (out, report) = marcam::replace::resolve(
                &v,
                &|src| src.load(&dir).map_err(|e| e.to_string()),
                &marcam::replace::inline_tool_diameter,
            )?;
            let target = write(&out)?;
            for r in report
                .iter()
                .filter(|r| r.feature.as_deref() == Some(id.as_str()))
            {
                match &r.error {
                    None => println!("  {}/{}: derived again", r.setup, r.op),
                    Some(e) => println!("  {}/{}: ERROR {e}", r.setup, r.op),
                }
            }
            println!("wrote {target}");
        }
        other => return Err(format!("features {other}: adopt, list or repick")),
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_convert(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (p, upgraded) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    if let Some(out) = o.flag("bundle") {
        // the project and the files it names, from beside it (or from its bundle)
        let dir = project_dir(path);
        let mut files = Vec::new();
        // (Mar, 2026-12-10: a setup's stock from a file was left out, and the bundle opened
        // without it) the parts' files and the stocks', each once
        let parts = p.models.iter().filter_map(|m| match &m.kind {
            marcam::project::ModelKind::Mesh(src) => Some(&src.file),
            _ => None,
        });
        let stocks = p.setups.iter().filter_map(|s| match &s.stock {
            marcam::project::StockDef::File { file, .. } => Some(file),
            _ => None,
        });
        for file in parts.chain(stocks) {
            let name = file.replace('\\', "/");
            if files.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let bytes = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
            files.push((name, bytes));
        }
        let toml = marcam::project_file::project_to_toml(&p)?;
        std::fs::write(out, marcam::project_file::write_bundle(&toml, &files))
            .map_err(|e| format!("{out}: {e}"))?;
        println!("wrote {out} (project.toml and {} file(s))", files.len());
        return Ok(ExitCode::SUCCESS);
    }
    let text = if o.has("json") {
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n"
    } else {
        marcam::project_file::project_to_toml(&p)?
    };
    match o.flag("out") {
        Some(out) => {
            std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
            println!(
                "wrote {out}{}",
                if upgraded {
                    " (upgraded from a 0.1 job)"
                } else {
                    ""
                }
            );
        }
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_upgrade(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let (p, upgraded) = marcam::project::Project::from_json_any(&read(path)?)
        .map_err(|e| format!("{path}: {e}"))?;
    let name = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("project")
        .trim_end_matches(".job");
    let mut p = p;
    if upgraded {
        p.name = name.to_string();
    }
    // TOML (what marcam writes), or JSON with --json
    let text = if o.has("json") {
        serde_json::to_string_pretty(&p).map_err(|e| e.to_string())? + "\n"
    } else {
        marcam::project_file::project_to_toml(&p)?
    };
    match o.flag("out") {
        Some(out) => {
            std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))?;
            println!(
                "wrote {out} (schema 0.2{})",
                if upgraded { ", upgraded from 0.1" } else { "" }
            );
        }
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

/// Take the design options (`--param NAME=EXPR`, `--configuration ROW`, on any command) out of
/// `args`: designs read by name are built at them (marcam::mesh::set_design_values).
fn design_options(args: &[String]) -> Result<Vec<String>, String> {
    let mut rest = Vec::new();
    let mut values = Vec::new();
    let mut row = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--param" => {
                let v = it.next().ok_or("--param needs NAME=VALUE")?;
                let (k, e) = v
                    .split_once('=')
                    .filter(|(k, e)| !k.trim().is_empty() && !e.trim().is_empty())
                    .ok_or_else(|| format!("--param {v}: write it as NAME=VALUE"))?;
                values.push((k.trim().to_string(), e.trim().to_string()));
            }
            "--configuration" => {
                row = Some(
                    it.next()
                        .ok_or("--configuration needs a row's name")?
                        .clone(),
                );
            }
            _ => rest.push(a.clone()),
        }
    }
    if !values.is_empty() || row.is_some() {
        marcam::mesh::set_design_values(values, row);
    }
    Ok(rest)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let args = &design_options(args)?;
    let Some((cmd, rest)) = args.split_first() else {
        print!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    match cmd.as_str() {
        "run" => cmd_run(&parse(rest, &["machine", "out"])?),
        "profiles" => {
            if rest.first().is_some_and(|a| a == "help" || a == "--help") {
                print!("{}", profiles_cmd::USAGE);
                return Ok(ExitCode::SUCCESS);
            }
            profiles_cmd::cmd(rest)?;
            Ok(ExitCode::SUCCESS)
        }
        "verify" => cmd_verify(&parse(rest, &["plunge", "safe", "ramp"])?),
        "estimate" => cmd_estimate(&parse(rest, &["machine", "lookahead"])?),
        "pickables" => cmd_pickables(&parse(rest, &["setup", "model", "index", "type", "json?"])?),
        "work-zero" => cmd_work_zero(&parse(
            rest,
            &["setup", "faces?", "json?", "set", "offset", "wcs", "out"],
        )?),
        "toolpath" => cmd_toolpath(&parse(rest, &[])?),
        "upgrade" => cmd_upgrade(&parse(rest, &["out", "json?"])?),
        "convert" => cmd_convert(&parse(rest, &["out", "json?", "bundle"])?),
        "replace-model" => cmd_replace_model(&parse(rest, &["out", "json?"])?),
        "features" => cmd_features(&parse(rest, &["out", "json?"])?),
        "add-custom" => cmd_add_custom(&parse(
            rest,
            &["tool", "verbatim?", "import-nc?", "name", "out", "json?"],
        )?),
        "ops" => cmd_ops(rest),
        "mcp" => mcp::serve(rest),
        "faces" => cmd_faces(&parse(rest, &["model", "crease"])?),
        "wizard" => {
            let (name, more) = rest
                .split_first()
                .ok_or("wizard knurl|flip|tool-sequence <file> [--params p.json] [--out file]")?;
            match name.as_str() {
                "knurl" => cmd_wizard_knurl(&parse(more, &["params", "out"])?),
                "flip" => cmd_wizard_flip(&parse(more, &["setup", "params", "out"])?),
                "tool-sequence" => {
                    cmd_wizard_tool_sequence(&parse(more, &["setup", "op", "tools", "out"])?)
                }
                _ => Err(format!(
                    "unknown wizard {name:?} (available: knurl, flip, tool-sequence)"
                )),
            }
        }
        "text-paths" => cmd_text_paths(&parse(
            rest,
            &["text", "height", "at", "rotate", "tolerance"],
        )?),
        "mesh-info" => cmd_mesh_info(&parse(rest, &[])?),
        "check-picks" => cmd_check_picks(&parse(rest, &["setup", "step", "json?"])?),
        "suggest" => cmd_suggest(&parse(rest, &["margin", "reach", "json?"])?),
        "simulate" => cmd_simulate(&parse(rest, &["out", "dx", "na", "sim-res", "gpu?"])?),
        "left3d" => cmd_left3d(&parse(
            rest,
            &[
                "h", "reach", "json?", "faces?", "picks", "vectors?", "spacing",
            ],
        )?),
        "surface-finish" => cmd_surface_finish(&parse(
            rest,
            &["picks", "spacing", "window", "step", "json?"],
        )?),
        "coverage" => cmd_coverage(&parse(
            rest,
            &[
                "setup",
                "spacing",
                "tolerance",
                "gouge",
                "ball",
                "window",
                "step",
                "json?",
            ],
        )?),
        "help" | "-h" | "--help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other:?}\n\n{USAGE}")),
    }
}

/// (survey item 40) Each 3D parallel finish's roughness, estimated from its tool, stepover
/// and feed ([`marcam::roughness`]).
fn surface_readout(job: &marcam::Job) {
    for p in &job.programs {
        for op in &p.operations {
            let marcam::job::Operation::Raster3d(o) = op else {
                continue;
            };
            let Some(c) = job
                .tool(o.tool)
                .and_then(|t| marcam::cutter_for(o.tool, t.shape).ok())
            else {
                continue;
            };
            let fz = marcam::roughness::feed_per_tooth(o.feed, job.spindle_rpm as f64);
            let mut o = o.clone();
            if o.ra > 0.0 {
                if let Some(h) = marcam::roughness::scallop_for_ra(&c, o.ra, fz) {
                    o.scallop = h;
                }
            }
            let step = marcam::strategy::three_axis::raster_stepover(&o, &c);
            if let Some(r) = marcam::roughness::roughness(&c, step, fz) {
                println!(
                    "surface {}: stepover {:.3} mm, scallop {:.2} um + feed marks {:.2} um: Rz {:.2} um, Ra {:.2} um (estimate)",
                    p.name, step, r.scallop_um, r.feed_mark_um, r.rz_um, r.ra_um
                );
            }
        }
    }
}

fn cmd_run(o: &Opts) -> Result<ExitCode, String> {
    let job_path = o.one_input()?;
    let reg = profiles_cmd::Registry::load();
    let dir = project_dir(job_path);
    let meshes = |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let mut jobs = marcam::project::jobs_from_any_with(&read(job_path)?, &reg.libraries(), &meshes)
        .map_err(|e| format!("{job_path}: {e}"))?;
    // setups whose stock the one before left: that stock
    let part = |j: &Job| load_mesh(j, &dir).ok().flatten();
    marcam::carry::carry_stock(&mut jobs, &part, None).map_err(|e| format!("{job_path}: {e}"))?;
    let mut bad = 0;
    // (an operation its type refuses fails the run, as the checks after planning do)
    for e in operation_problems(job_path) {
        println!("operation check: {e}");
        bad += 1;
    }
    let mut total = 0.0;
    for (setup, job) in &jobs {
        if jobs.len() > 1 {
            println!("== setup {setup}");
        }
        if job.programs.iter().all(|p| p.operations.is_empty()) {
            println!("warning: setup {setup} has no enabled operation: nothing to plan");
        }
        let (b, t) = run_setup(o, job_path, job, &reg)?;
        bad += b;
        total += t;
        if jobs.len() > 1 {
            println!("setup {setup}: {}", marcam::estimate::format_duration(t));
        }
    }
    println!(
        "estimated machining time: {}",
        marcam::estimate::format_duration(total)
    );
    Ok(if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Plan, post, verify and check one setup's job; returns the number of problems.
fn run_setup(
    o: &Opts,
    job_path: &str,
    job: &Job,
    reg: &profiles_cmd::Registry,
) -> Result<(usize, f64), String> {
    let job = job.clone();
    let mut seconds = 0.0;
    let wanted = o
        .flag("machine")
        .map(str::to_string)
        .or_else(|| job.machine.clone())
        .unwrap_or_else(|| "makera-z1-4axis".into());
    let profile = profiles_cmd::resolve_machine(reg, &wanted)?;
    println!("machine: {} ({})", profile.id, profile.name);
    let machine: Machine = profile.post.clone();
    let out = PathBuf::from(o.flag("out").unwrap_or("."));
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // (the indexes planning made, kept for the gouge check: see marcam::index_cache)
    let indexes = marcam::index_cache::scope();
    let (tps, mesh) = plan_job_with_mesh(&job, job_path)?;
    surface_readout(&job);
    let gouges = gouge_check(&job, &tps, mesh.as_ref()).map_err(|e| e.to_string())?;
    drop(indexes);
    let collisions = marcam::collision_check(&job, &tps, &machine).map_err(|e| e.to_string())?;
    // (a block in a vise, as the web app checks it: cuts into the jaws, and the part against the
    // simulated block: the gouge check above is the rotary operations')
    let jaws = marcam::jaw_check(&job, &tps);
    let rest = marcam::rest_check::check(&job, &tps, mesh.as_ref());
    let block = match (job.stock_box, mesh.as_ref()) {
        (Some(sb), Some(m)) => {
            let cell = sim::Resolution::preset("normal")
                .expect("built in")
                .cell_for(&sb);
            Some(
                marcam::simulate_block_job(&job, &tps, Some(m), cell, GOUGE_TOL)
                    .map_err(|e| e.to_string())?,
            )
        }
        _ => None,
    };
    // (the toolpath survey, item 26f: a G0 descent whose cutter's side ran 0.28 mm into the stock,
    // red in the app, passed here) rapids through the stock, as the web app's simulation finds
    // them: each program on the stock the ones before it left, the tool's cutter and shank swept
    // along the rapid (a rotary setup at the app's Normal grid; a block: its simulation above)
    let rapids: Vec<(String, Vec<usize>)> = match &block {
        Some(b) => b
            .programs
            .iter()
            .map(|p| (p.name.clone(), p.stats.rapid_hits.clone()))
            .collect(),
        None => rapids_by_program(&job, &tps, mesh.as_ref())?,
    };
    let mut bad = 0;
    for i in marcam::profiles::check_limits(&job, &tps, &profile) {
        let at = i.program.map(|p| format!("{p}: ")).unwrap_or_default();
        println!("{}: {at}{}", i.severity, i.message);
        if i.severity == "error" {
            bad += 1;
        }
    }
    for tp in &tps {
        let text = post(tp, &machine);
        let path = out.join(format!("{}.nc", tp.name));
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        let part_profile = job.part.profile.as_ref().map(|p| p.points.as_slice());
        let png = out.join(format!("{}.png", tp.name));
        let image = match &job.stock_box {
            Some(sb) if render::is_xyz(tp) => render::preview_png3(tp, sb),
            _ => render::preview_png(tp, job.stock.radius, part_profile),
        };
        std::fs::write(&png, image).map_err(|e| format!("{}: {e}", png.display()))?;
        let issues = verify_gcode(&text, &limits_for(tp, &machine));
        println!(
            "{}: {} lines, {} issue(s)",
            path.display(),
            text.lines().count(),
            issues.len()
        );
        for i in &issues {
            println!("  {i}");
        }
        // what the G-code warns about (tools without a T number, one tool under two)
        for n in tp.notes.iter().filter(|n| n.starts_with("(Warning")) {
            println!(
                "  warning: {}",
                n.trim_start_matches("(Warning: ").trim_end_matches(')')
            );
        }
        bad += issues.len();
        let time = marcam::estimate::estimate_toolpath(tp, &profile);
        let e = &time.estimate;
        let fmt = marcam::estimate::format_duration;
        println!(
            "  time: {} (cutting {}, rapids {}, tool changes/dwells {})",
            fmt(e.total_s),
            fmt(e.feed_s),
            fmt(e.rapid_s),
            fmt(e.other_s)
        );
        for (id, kind, s) in &time.ops {
            println!("    op {} {kind}: {}", id + 1, fmt(*s));
        }
        seconds += e.total_s;
        if let Some(c) = collisions.iter().find(|c| c.program == tp.name) {
            if c.count > 0 {
                println!(
                    "  HOLDER/SHANK COLLISION: {} move(s), deepest {:.3} mm",
                    c.count_text(),
                    c.max_depth
                );
                for k in c.collisions.iter().take(5) {
                    println!(
                        "    line {}: T{} {} {:.3} mm into the stock{} (tip X{:.3} Y{:.3} Z{:.3} A{:.3})",
                        k.line.unwrap_or(0),
                        k.tool,
                        k.contact,
                        k.depth,
                        if k.rapid { " on a rapid" } else { "" },
                        k.tip[0],
                        k.tip[1],
                        k.tip[2],
                        k.a
                    );
                }
                for n in &c.needs {
                    if let Some(t) = job.tool(n.tool) {
                        let said = n.said(&marcam::collision::ToolBody::of(t));
                        if !said.is_empty() {
                            println!(
                                "    op {} {}: {} move(s): {said} to clear",
                                n.op.map_or("?".to_string(), |o| (o + 1).to_string()),
                                n.kind,
                                n.count
                            );
                        }
                    }
                }
                bad += 1;
            } else if c.near > 0 {
                println!(
                    "  holder/shank check: no collision, but {}{} move(s) pass the shank or holder within {} mm of the stock or the chuck (near miss; first at line {})",
                    c.near,
                    if c.near_more { "+" } else { "" },
                    marcam::collision::NEAR_MISS,
                    c.near_line.map_or("?".to_string(), |l| l.to_string())
                );
            } else {
                println!("  holder/shank check: clear");
            }
        }
        if let Some((_, hits)) = rapids.iter().find(|(n, _)| *n == tp.name) {
            if hits.is_empty() {
                println!("  rapid check: none through the stock");
            } else {
                let at: Vec<String> = rapid_lines(tp, &machine, hits)
                    .iter()
                    .take(8)
                    .map(|l| l.map_or("?".to_string(), |l| l.to_string()))
                    .collect();
                println!(
                    "  RAPIDS THROUGH THE STOCK: {} (G-code line{} {}{})",
                    hits.len(),
                    if hits.len() == 1 { "" } else { "s" },
                    at.join(", "),
                    if hits.len() > 8 { ", ..." } else { "" }
                );
                bad += 1;
            }
        }
        // (rest material on picked faces: a warning, not a failure)
        for f in rest.iter().filter(|f| f.program == tp.name) {
            println!("  warning: {}", marcam::rest_check::plain(&f.said()));
        }
        for (_, w) in jaws.iter().filter(|(p, _)| *p == tp.name) {
            println!("  JAWS: {w}");
            bad += 1;
        }
        if let Some(p) = block
            .as_ref()
            .and_then(|b| b.programs.iter().find(|p| p.name == tp.name))
        {
            let d = &p.deviation;
            println!(
                "  gouge check (the simulated block, {:.3} mm cells): deepest {:.4} mm below the part",
                block.as_ref().map_or(0.0, |b| b.stock.cell),
                d.max_gouge
            );
            if d.relief_cells > 0 {
                println!(
                    "  corner relief, as requested: {} cells, max {:.3} mm below the part (not counted as gouges)",
                    d.relief_cells, d.max_relief
                );
            }
            if d.gouge_cells > 0 {
                let (x, y) = d.gouge_at.unwrap_or_default();
                println!(
                    "  GOUGE: {} cells more than {GOUGE_TOL} mm below the part, deepest {:.3} mm at X{x:.3} Y{y:.3}",
                    d.gouge_cells, d.max_gouge
                );
                bad += 1;
            }
        }
        if let Some(g) = gouges.iter().find(|g| g.program == tp.name) {
            if g.moves_checked > 0 {
                println!(
                    "  gouge check: {} cut moves, deepest {:.4} mm into the part",
                    g.moves_checked, g.max_depth
                );
                if g.max_depth > GOUGE_TOL {
                    let (x, a) = g.at.unwrap_or_default();
                    println!("  GOUGE at X{x:.3} A{a:.3}");
                    bad += 1;
                    for w in g.said() {
                        println!("  {w}");
                    }
                }
            }
        }
    }
    Ok((bad, seconds))
}

/// Each program's rapids through the stock (its move indices), as the web app's simulation finds
/// them: a block in a vise simulated as the app does (`simulate_block_job`, the Normal cell), a
/// bar on the 4th axis on the Normal grid (`rapids_through_stock`). `run` and MCP's `plan`.
pub(crate) fn rapids_by_program(
    job: &Job,
    tps: &[marcam::Toolpath],
    mesh: Option<&Mesh>,
) -> Result<Vec<(String, Vec<usize>)>, String> {
    let r = sim::Resolution::preset("normal").expect("built in");
    Ok(match job.stock_box {
        Some(sb) => marcam::simulate_block_job(job, tps, mesh, r.cell_for(&sb), GOUGE_TOL)
            .map_err(|e| e.to_string())?
            .programs
            .into_iter()
            .map(|p| (p.name, p.stats.rapid_hits))
            .collect(),
        None => {
            marcam::rapids_through_stock(job, tps, mesh, r.dx, r.na).map_err(|e| e.to_string())?
        }
    })
}

/// The G-code lines (1-based) of a program's moves `hits`, as `machine` posts it.
pub(crate) fn rapid_lines(
    tp: &marcam::Toolpath,
    machine: &Machine,
    hits: &[usize],
) -> Vec<Option<usize>> {
    let (_, _, lines) = marcam::post::post_lines(tp, machine);
    hits.iter().map(|&i| lines.get(i).copied()).collect()
}

fn cmd_pickables(o: &Opts) -> Result<ExitCode, String> {
    use marcam::pickables;
    let path = o.one_input()?;
    let (p, _) = marcam::project::Project::from_json_any(&read(path)?)?;
    let dir = project_dir(path);
    let index = match o.flag("index") {
        Some(v) => v
            .parse::<f64>()
            .map_err(|_| format!("--index: not a number: {v}"))?,
        None => 0.0,
    };
    let (setup, part, frame) =
        pickables::setup_part(&p, o.flag("setup"), o.flag("model"), index, &|src| {
            src.load(&dir).map_err(|e| e.to_string())
        })?;
    let mut list = pickables::pickables(&part, frame);
    if let Some(t) = o.flag("type") {
        let ok = pickables::accepts(t);
        if ok.is_empty() {
            return Err(format!(
                "{t}: picking does not apply (pick nothing, set its fields)"
            ));
        }
        list.retain(|x| ok.contains(&x.kind.as_str()));
    }
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"setup": setup, "pickables": list}))
                .map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!("setup {setup}: {} pickable(s)", list.len());
    for x in &list {
        println!("  {:<40} {}", x.id, x.label);
    }
    Ok(ExitCode::SUCCESS)
}

/// A project's setup as a job (`--setup`, else the first), and its part.
fn job_of_setup(
    o: &Opts,
    path: &str,
    text: &str,
) -> Result<(String, Job, Option<marcam::Mesh>), String> {
    let dir = project_dir(path);
    let libs = profiles_cmd::Registry::load().libraries();
    let mut jobs = marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(&dir).ok())
        .map_err(|e| format!("{path}: {e}"))?;
    let k = match o.flag("setup") {
        Some(id) => jobs
            .iter()
            .position(|(s, _)| s == id)
            .ok_or(format!("no setup {id:?}"))?,
        None => 0,
    };
    if jobs.is_empty() {
        return Err(format!("{path}: no setups"));
    }
    let (id, job) = jobs.swap_remove(k);
    let mesh = load_mesh(&job, &dir).map_err(|e| format!("{path}: {e}"))?;
    Ok((id, job, mesh))
}

fn cmd_work_zero(o: &Opts) -> Result<ExitCode, String> {
    use marcam::work_zero;
    let path = o.one_input()?;
    let text = read(path)?;
    let (id, mut job, mut mesh) = job_of_setup(o, path, &text)?;
    if ["set", "offset", "wcs"].iter().any(|f| o.has(f)) {
        let (mut p, _) = marcam::project::Project::from_json_any(&text)?;
        let s = p
            .setups
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or(format!("no setup {id:?}"))?;
        let post = s.post.get_or_insert_with(Default::default);
        if let Some(want) = o.flag("set") {
            post.zero = if want == "setup" {
                None
            } else {
                let mut points = work_zero::box_points(&job, mesh.as_ref());
                if let Some(m) = &mesh {
                    points.extend(work_zero::face_points(&job, m));
                }
                let found = points
                    .into_iter()
                    .find(|q| q.label == want || q.face.as_deref() == Some(want))
                    .ok_or(format!(
                        "no point {want:?} (marcam work-zero --faces lists them)"
                    ))?;
                Some(found.zero)
            };
        }
        if let Some(v) = o.flag("offset") {
            let n: Vec<f64> = v
                .split(',')
                .map(|x| x.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .map_err(|_| format!("--offset: not x,y,z: {v}"))?;
            post.origin = n
                .try_into()
                .map_err(|_| format!("--offset: not x,y,z: {v}"))?;
        }
        if let Some(w) = o.flag("wcs") {
            post.work_offset = (!w.is_empty()).then(|| w.to_string());
        }
        post.check()?;
        let target = o.flag("out").unwrap_or(path);
        let out = if target.ends_with(".json") {
            serde_json::to_string_pretty(&p).map_err(|e| e.to_string())? + "\n"
        } else {
            marcam::project_file::project_to_toml(&p)?
        };
        (_, job, mesh) = job_of_setup(o, path, &out)?;
        // (refused before it is written: a Y or Z offset on the 4th axis)
        work_zero::resolve(&job, mesh.as_ref())?;
        std::fs::write(target, out).map_err(|e| format!("{target}: {e}"))?;
        eprintln!("wrote {target}");
    }
    let v = work_zero::describe(&job, mesh.as_ref(), o.has("faces"));
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    let xyz = |a: &serde_json::Value| {
        let k = |i: usize| a[i].as_f64().unwrap_or(0.0);
        format!("X{:.3} Y{:.3} Z{:.3}", k(0), k(1), k(2))
    };
    let at = match v["error"].as_str() {
        Some(e) => format!("error: {e}"),
        None => xyz(&v["origin"]),
    };
    println!(
        "setup {id}: work zero at {} ({at} from the setup's), {}",
        v["words"].as_str().unwrap_or(""),
        v["work_offset"]
            .as_str()
            .unwrap_or("the machine's current offset")
    );
    for q in ["points", "faces"]
        .iter()
        .flat_map(|k| v[k].as_array().into_iter().flatten())
    {
        println!(
            "  {:<36} {}{}",
            q["label"].as_str().unwrap_or(""),
            xyz(&q["at"]),
            q["face"]
                .as_str()
                .map(|f| format!("  {f}"))
                .unwrap_or_default()
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_estimate(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let text = read(path)?;
    let reg = profiles_cmd::Registry::load();
    let profile =
        profiles_cmd::resolve_machine(&reg, o.flag("machine").unwrap_or("makera-z1-4axis"))?;
    let mut dy = marcam::estimate::Dynamics::from_profile(&profile);
    // (survey item 13) the controller's planner queue, in blocks
    if let Some(v) = o.flag("lookahead") {
        dy.lookahead = v
            .parse()
            .map_err(|_| format!("--lookahead: not a whole number: {v}"))?;
    }
    let e = marcam::estimate::estimate_gcode(&text, &dy);
    let fmt = marcam::estimate::format_duration;
    println!("machine: {} ({})", profile.id, profile.name);
    println!(
        "{path}: {} (cutting {} over {:.0} mm, rapids {} over {:.0} mm, tool changes/dwells {})",
        fmt(e.total_s),
        fmt(e.feed_s),
        e.feed_mm,
        fmt(e.rapid_s),
        e.rapid_mm,
        fmt(e.other_s)
    );
    for n in &e.notes {
        println!("  note: {n}");
    }
    Ok(ExitCode::SUCCESS)
}

fn highest_rapid_z(text: &str) -> Option<f64> {
    text.lines()
        .filter(|l| l.trim_start().starts_with("G0 ") || l.trim_start().starts_with("G00 "))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z').and_then(|v| v.parse::<f64>().ok()))
        .reduce(f64::max)
}

fn cmd_verify(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let text = read(path)?;
    let num = |name: &str| -> Result<Option<f64>, String> {
        o.flag(name)
            .map(|v| {
                v.parse::<f64>()
                    .map_err(|_| format!("--{name}: not a number: {v}"))
            })
            .transpose()
    };
    let plunge_feed = num("plunge")?.unwrap_or(60.0);
    let safe_r = match num("safe")? {
        Some(s) => s,
        None => highest_rapid_z(&text).ok_or("no G0 Z move found; pass --safe")?,
    };
    let inverse = text.lines().any(|l| {
        let code = l.split('(').next().unwrap_or("");
        code.split_whitespace().any(|w| w == "G93")
    });
    let limits = Limits {
        plunge_feed,
        safe_r,
        feed_mode: if inverse {
            FeedMode::InverseTime
        } else {
            FeedMode::DegreesAsLength
        },
        surface_radius_pad: 0.0,
        // the planner's rule: descents gentler than the ramp angle (default the engine's 30
        // degrees; --ramp 0 holds every descent) may run faster than the plunge limit
        ramp_angle: num("ramp")?.unwrap_or(marcam::job::default_ramp_angle()),
    };
    let issues = verify_gcode(&text, &limits);
    println!(
        "{}: {} issue(s) (plunge limit {plunge_feed} mm/min, safe Z {safe_r}, ramp {} deg)",
        Path::new(path).display(),
        issues.len(),
        limits.ramp_angle
    );
    for i in &issues {
        println!("  {i}");
    }
    Ok(if issues.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// `check-picks`: see [`marcam::pick_check`].
fn cmd_check_picks(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let text = read(path)?;
    let step: f64 = o
        .flag("step")
        .map(|v| v.parse().map_err(|_| format!("--step: not a number: {v}")))
        .transpose()?
        .unwrap_or(0.2);
    if step.is_nan() || step <= 0.0 {
        return Err(format!("--step must be above 0 (got {step})"));
    }
    let dir = project_dir(path);
    let libs = profiles_cmd::Registry::load().libraries();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .map_err(|e| format!("{path}: {e}"))?;
    let mut rows = Vec::new();
    let mut bad = false;
    for (id, job) in jobs {
        if o.flag("setup").is_some_and(|s| s != id) {
            continue;
        }
        let Some(mesh) = load_mesh(&job, &dir).map_err(|e| format!("{path}: {e}"))? else {
            let picked = job
                .programs
                .iter()
                .flat_map(|p| &p.operations)
                .filter(|op| marcam::pick_check::picks_of(op).is_some())
                .count();
            if picked > 0 {
                eprintln!(
                    "{id}: not checked: no mesh, and {picked} operation(s) with picked faces"
                );
                bad = true;
            }
            continue;
        };
        if marcam::left3d::check_mesh(&mesh).unsound() {
            eprintln!(
                "{id}: warning: the part's mesh is open, wound inconsistently or inside out: its face normals, and so the stock to leave, may be read the wrong way"
            );
        }
        let tps = plan_with_mesh(&job, Some(&mesh)).map_err(|e| e.to_string())?;
        for r in marcam::pick_check::pick_check(&job, &tps, &mesh, step) {
            // (the ops that cut the face beside a picked edge on purpose may touch an unpicked
            // face: only the others fail on a gouge)
            let beside = matches!(
                r.kind.as_str(),
                "rotary_deburr" | "chamfer" | "flank_chamfer"
            );
            bad |= r.off > 0 || (r.gouge > 0.0 && !beside);
            if r.poses == 0 {
                eprintln!(
                    "{id} op {} {}: not checked: no feed moves (no cutter, paused, or nothing planned)",
                    r.op, r.kind
                );
                bad = true;
            }
            if o.has("json") {
                rows.push(serde_json::json!({
                    "setup": id, "op": r.op, "type": r.kind, "poses": r.poses,
                    "on_part": r.on_part, "off": r.off, "off_percent": r.off_percent(),
                    "reach": r.reach, "gouge": r.gouge, "at": r.at,
                    "at_move": r.at_move.map(|m| [m.0 as usize, m.1]),
                }));
            } else {
                println!(
                    "{id} op {} {}: {} poses, {} on the part, {} off the picks ({:.2} %), reach {:.3} mm, gouge {:.3} mm{}",
                    r.op,
                    r.kind,
                    r.poses,
                    r.on_part,
                    r.off,
                    r.off_percent(),
                    r.reach,
                    r.gouge,
                    r.at.map(|a| format!(" at ({:.2}, {:.2}, {:.2})", a[0], a[1], a[2]))
                        .unwrap_or_default()
                );
            }
        }
    }
    if o.has("json") {
        println!("{}", serde_json::Value::Array(rows));
    }
    Ok(if bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Deepest cut into the part that `run` and `simulate` accept (mm).
const GOUGE_TOL: f64 = 0.02;

/// Plan a job, loading its mesh (if any) relative to the job file.
fn plan_job(job: &Job, job_path: &str) -> Result<Vec<marcam::Toolpath>, String> {
    plan_job_with_mesh(job, job_path).map(|(t, _)| t)
}

fn plan_job_with_mesh(
    job: &Job,
    job_path: &str,
) -> Result<(Vec<marcam::Toolpath>, Option<Mesh>), String> {
    let dir = &*project_dir(job_path);
    let mesh = load_mesh(job, dir).map_err(|e| e.to_string())?;
    let tps = plan_with_mesh(job, mesh.as_ref()).map_err(|e| e.to_string())?;
    Ok((tps, mesh))
}

/// left3d's line for what is left under an overhang (its `undercut*` fields): material left,
/// said so (2026-12-10: "faces no tool square to X reaches ... deepest 0.94 mm" read as a cut
/// into the part, and the toolpath survey took it for a gouge).
fn overhang_line(n: usize, most: f64, at: Option<[f64; 3]>) -> String {
    format!(
        "left under an overhang (a 4-axis tool cannot reach it; material left, not a cut into the part): {n} points over 0.05 mm, most left {most:.3} mm{}",
        at.map(|a| format!(" at X {:.2}, radius {:.2}, part angle {:.1}", a[0], a[1], a[2]))
            .unwrap_or_default()
    )
}

/// `surface-finish`: see [`marcam::surface_finish`].
fn cmd_surface_finish(o: &Opts) -> Result<ExitCode, String> {
    let job_path = o.one_input()?;
    let job = load_job(job_path)?;
    let (tps, mesh) = plan_job_with_mesh(&job, job_path)?;
    // (a revolved profile's part: revolved, as the exact view's material left does)
    let mesh = mesh
        .or_else(|| {
            job.part
                .profile
                .as_ref()
                .map(|p| marcam::Mesh::revolve(p, 360))
        })
        .ok_or("surface-finish needs the part's mesh")?;
    let mut opts = marcam::surface_finish::Opts::default();
    for (k, v) in [
        ("spacing", &mut opts.spacing),
        ("window", &mut opts.window),
        ("step", &mut opts.step),
    ] {
        if let Some(s) = o.flag(k) {
            *v = s
                .parse()
                .ok()
                .filter(|x: &f64| *x > 0.0)
                .ok_or(format!("--{k}: {s}"))?;
        }
    }
    let ids: Vec<String> = o
        .flag("picks")
        .filter(|v| !v.is_empty())
        .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
        .unwrap_or_default();
    let t = std::time::Instant::now();
    let f = marcam::surface_finish::measure(&job, &tps, &mesh, &ids, &opts)?;
    let secs = t.elapsed().as_secs_f64();
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "surface finish: {} sites {} mm apart{} ({} measured, of them {} overcut; {} uncut, {} unseen), window {} mm, {secs:.1} s",
        f.sites,
        opts.spacing,
        if ids.is_empty() { "" } else { " on the picks" },
        f.measured,
        f.overcut,
        f.uncut,
        f.unseen,
        opts.window
    );
    let pc = |n: usize| 100.0 * n as f64 / f.measured.max(1) as f64;
    let names = [
        "<=0.005", "<=0.010", "<=0.020", "<=0.050", "<=0.100", ">0.100",
    ];
    for (n, c) in names.iter().zip(f.bins) {
        println!("  {n:>8} mm  {c:>7}  {:5.1}%", pc(c));
    }
    println!(
        "scallop: p50 {:.4} mm, p90 {:.4} mm, p99 {:.4} mm, max {:.4} mm, mean {:.4} mm; Ra about {:.2} um (p50)",
        f.p50, f.p90, f.p99, f.max, f.mean, f.ra_p50_um
    );
    for w in f.worst.iter().take(5) {
        println!(
            "  {:.4} mm at X {:.2}, Y {:.2}, Z {:.2}",
            w[0], w[1], w[2], w[3]
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// `coverage`: see [`marcam::coverage`].
fn cmd_coverage(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let text = read(path)?;
    let (setup, job, mesh) = job_of_setup(o, path, &text)?;
    let mut opts = marcam::coverage::Opts::default();
    let mut ball = 0.0;
    for (k, v) in [
        ("spacing", &mut opts.spacing),
        ("tolerance", &mut opts.tolerance),
        ("gouge", &mut opts.gouge),
        ("window", &mut opts.window),
        ("step", &mut opts.step),
        ("ball", &mut ball),
    ] {
        if let Some(s) = o.flag(k) {
            *v = s
                .parse()
                .ok()
                .filter(|x: &f64| *x > 0.0)
                .ok_or(format!("--{k}: {s}"))?;
        }
    }
    if ball > 0.0 {
        opts.ball = Some(ball);
    }
    // (a revolved profile's part: revolved, as the exact view's material left does)
    let part = match &mesh {
        Some(m) => m.clone(),
        None => job
            .part
            .profile
            .as_ref()
            .map(|p| marcam::Mesh::revolve(p, 360))
            .ok_or("coverage needs the part's mesh")?,
    };
    // (what it cannot measure, said before the planning: an open mesh, a spacing too fine)
    marcam::coverage::check(&part, &opts)?;
    let tps = plan_with_mesh(&job, mesh.as_ref()).map_err(|e| e.to_string())?;
    let t = std::time::Instant::now();
    let mut r = marcam::coverage::report(&job, &tps, &part, &opts)?;
    let secs = t.elapsed().as_secs_f64();
    // (the operations' ids and names in the project, where it is one: in the order planned)
    if let Ok((p, _)) = marcam::project::Project::from_json_any(&text) {
        if let Some(s) = p.setups.iter().find(|s| s.id == setup) {
            let ids = p.planned_op_ids(s);
            if ids.len() == r.operations.len() {
                for (op, id) in r.operations.iter_mut().zip(ids) {
                    op.name = s
                        .operations
                        .iter()
                        .find(|o| o.id == id)
                        .map(|o| o.name.clone())
                        .filter(|n| !n.is_empty());
                    op.id = Some(id);
                }
            }
        }
    }
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
        );
    } else {
        print!("{}", coverage_text(&setup, &r, secs));
    }
    Ok(ExitCode::SUCCESS)
}

/// [`cmd_coverage`]'s report as text.
fn coverage_text(setup: &str, r: &marcam::coverage::Report, secs: f64) -> String {
    use marcam::coverage::{Cover, Dist};
    use std::fmt::Write;
    let o = &r.opts;
    let mut s = String::new();
    // (an area and its share of `of`)
    let part = |a: f64, of: f64| {
        format!(
            "{a:.1} mm2 ({:.1}%)",
            if of > 0.0 { 100.0 * a / of } else { 0.0 }
        )
    };
    // (a left at the rays' start reads "that or more")
    let left = |v: f64| {
        if v >= r.left_cap - 1e-9 {
            format!(">={:.3}", r.left_cap)
        } else {
            // (never "-0.000")
            format!("{:.3}", if v.abs() < 0.0005 { 0.0 } else { v })
        }
    };
    // (a mean over sites of which some are at the rays' start: that or more)
    let left_of = |d: &Dist| {
        let mean = left(d.mean);
        format!(
            "max {}, p95 {}, p50 {}, mean {}{mean} mm",
            left(d.max),
            left(d.p95),
            left(d.p50),
            if d.max >= r.left_cap - 1e-9 && !mean.starts_with(">=") {
                ">="
            } else {
                ""
            }
        )
    };
    let scallop_of = |d: &Dist| {
        format!(
            "p50 {:.4}, p95 {:.4}, max {:.4}, mean {:.4} mm",
            d.p50, d.p95, d.max, d.mean
        )
    };
    let block = |s: &mut String, c: &Cover, pad: &str| {
        let _ = writeln!(s, "{pad}material left   {}", left_of(&c.left));
        let _ = writeln!(
            s,
            "{pad}over tolerance  {}, of it {:.1} mm2 where the ball cannot fit",
            part(c.over_tolerance, c.area),
            c.over_tolerance_cannot_fit
        );
        let _ = writeln!(s, "{pad}uncut           {}", part(c.uncut, c.area));
        let _ = writeln!(
            s,
            "{pad}gouged          {}, deepest {:.3} mm",
            part(c.gouge, c.area),
            c.max_gouge.max(0.0)
        );
        let _ = writeln!(
            s,
            "{pad}scallop         {} over {} sites; {} over tolerance",
            scallop_of(&c.scallop),
            c.scallop.count,
            part(c.scallop_over_tolerance, c.area)
        );
    };
    let _ = writeln!(
        s,
        "coverage of setup {setup}: {} sites {} mm apart on {:.1} mm2 of part ({:.3} mm2 each), {secs:.1} s",
        r.whole.sites, o.spacing, r.area, r.site_area
    );
    let _ = writeln!(
        s,
        "tolerance {} mm left, gouge {} mm below, uncut over {} mm; left is told apart up to {} mm (a mean with sites at {} mm or more reads >=: at least that); ball {}",
        o.tolerance,
        o.gouge,
        r.uncut_over,
        r.left_cap,
        r.left_cap,
        r.ball_radius
            .map_or("none in the job".to_string(), |b| format!("radius {b} mm"))
    );
    let _ = writeln!(s, "\nwhole part, after every operation");
    block(&mut s, &r.whole, "  ");
    let _ = writeln!(
        s,
        "  ball cannot fit {}; the stock as it came never covered {}",
        part(r.whole.cannot_fit, r.whole.area),
        part(r.whole.no_stock, r.whole.area)
    );
    let table = |s: &mut String, rows: &[marcam::coverage::ClassCover], pad: &str| {
        let _ = writeln!(
            s,
            "{pad}{:<11} {:>9} {:>8} {:>8} {:>8} {:>10} {:>9} {:>9} {:>11}",
            "faces",
            "area mm2",
            "left p50",
            "p95",
            "max",
            "over tol",
            "uncut",
            "gouged",
            "scallop p95"
        );
        for c in rows.iter().filter(|c| c.cover.sites > 0) {
            let v = &c.cover;
            let pc = |a: f64| format!("{:.1}%", 100.0 * a / v.area.max(1e-12));
            let _ = writeln!(
                s,
                "{pad}{:<11} {:>9.1} {:>8} {:>8} {:>8} {:>10} {:>9} {:>9} {:>11.4}",
                c.class,
                v.area,
                left(v.left.p50),
                left(v.left.p95),
                left(v.left.max),
                pc(v.over_tolerance),
                pc(v.uncut),
                pc(v.gouge),
                v.scallop.p95
            );
        }
    };
    let _ = writeln!(s, "\nby the way the faces look");
    table(&mut s, &r.classes, "  ");
    for op in &r.operations {
        let _ = writeln!(
            s,
            "\nop {}{} {} (T{}{}), program {}",
            op.op + 1,
            match (&op.id, &op.name) {
                (Some(id), Some(name)) => format!(" [{id}, {name:?}]"),
                (Some(id), None) => format!(" [{id}]"),
                _ => String::new(),
            },
            op.kind,
            op.tool,
            op.ball_radius
                .map_or(String::new(), |b| format!(", ball radius {b} mm")),
            op.program
        );
        if !op.cut {
            let _ = writeln!(s, "  cut nothing");
            continue;
        }
        let a = &op.after;
        let _ = writeln!(
            s,
            "  after it, on {} ({:.1} mm2): left {}; over tolerance {}, of it {:.1} mm2 where its ball cannot fit; gouged {}, deepest {:.3} mm",
            if a.on == "picks" { "its picks" } else { "the part" },
            a.area,
            left_of(&a.left),
            part(a.over_tolerance, a.area),
            a.over_tolerance_cannot_fit,
            part(a.gouge, a.area),
            a.max_gouge.max(0.0)
        );
        if let Some(ps) = &op.pass_spacing {
            // (each kind among its own passes, then all of them together)
            for (what, p) in [
                ("regular passes", ps.regular.as_ref()),
                ("pencil", ps.pencil.as_ref()),
                ("edge wrap", ps.edge_wrap.as_ref()),
                ("all passes", Some(&ps.all)),
            ] {
                let Some(p) = p else {
                    continue;
                };
                let d = &p.spread;
                if d.count == 0 {
                    // (a kind's one pass along a foot: no spread to give)
                    let _ = writeln!(
                        s,
                        "  pass spacing, {what} (ball centres): no pass of its kind beside another over {:.0} mm of passes on the part; {:.0} mm cut again by another pass, {:.0} mm with no pass within {} mm",
                        p.length, p.retraced, p.alone, p.reach
                    );
                    continue;
                }
                let _ = writeln!(
                    s,
                    "  pass spacing, {what} (ball centres): p5 {:.3}, p50 {:.3}, p95 {:.3}, p99 {:.3}, max {:.3} mm over {:.0} mm of passes on the part; {:.0} mm cut again by another pass, {:.0} mm with no pass within {} mm",
                    d.p5, d.p50, d.p95, d.p99, d.max, p.length, p.retraced, p.alone, p.reach
                );
            }
        }
        let _ = writeln!(
            s,
            "  the surface it cut last: {}",
            part(op.last_cut.area, r.whole.area)
        );
        if op.last_cut.sites > 0 {
            block(&mut s, &op.last_cut, "    ");
            table(&mut s, &op.last_cut_classes, "    ");
        }
    }
    // (`capped`: values that stop at the rays' start; a gouge's depth does not)
    let list = |s: &mut String, what: &str, w: &[[f64; 4]], capped: bool| {
        if w.is_empty() {
            return;
        }
        let _ = writeln!(s, "\n{what}");
        for v in w.iter().take(5) {
            let _ = writeln!(
                s,
                "  {} mm at X {:.2}, Y {:.2}, Z {:.2}{}",
                if capped {
                    left(v[0])
                } else {
                    format!("{:.3}", v[0])
                },
                v[1],
                v[2],
                v[3],
                if r.rotary {
                    format!(" (radius {:.2})", v[2].hypot(v[3]))
                } else {
                    String::new()
                }
            );
        }
    };
    list(
        &mut s,
        "most left on a cut surface where the ball fits",
        &r.worst_left,
        true,
    );
    list(&mut s, "deepest gouges", &r.worst_gouge, false);
    s
}

fn cmd_left3d(o: &Opts) -> Result<ExitCode, String> {
    let job_path = o.one_input()?;
    let job = load_job(job_path)?;
    let (tps, mesh) = plan_job_with_mesh(&job, job_path)?;
    let mesh = mesh.ok_or("left3d needs the part's mesh")?;
    let h: f64 = o
        .flag("h")
        .map_or(Ok(0.1), |v| v.parse().map_err(|_| format!("--h: {v}")))?;
    // (survey item 22) by point vectors instead
    if o.has("vectors") {
        let mut prm = marcam::pvec::PvParams::default();
        if let Some(v) = o.flag("spacing") {
            prm.spacing = v.parse().map_err(|_| format!("--spacing: {v}"))?;
        }
        let t = std::time::Instant::now();
        let l = marcam::pvec::left_by_vectors(&job, &tps, &mesh, prm);
        let secs = t.elapsed().as_secs_f64();
        if o.has("json") {
            println!(
                "{}",
                serde_json::to_string_pretty(&l).map_err(|e| e.to_string())?
            );
        } else {
            println!(
                "point vectors: {} points {} mm apart ({} with no stock over them, {} no tool came to, {} on faces inside the part left out), {secs:.1} s",
                l.points, prm.spacing, l.bare, l.untouched, l.inner
            );
            println!(
                "left on the part: max {:.3} mm, mean {:.3} mm; points over 0.05 / 0.1 / 0.2 / 0.5 mm: {} / {} / {} / {}",
                l.max_left, l.mean_left, l.over[0], l.over[1], l.over[2], l.over[3]
            );
            println!(
                "below the part: deepest {:.3} mm ({} points over 0.02 mm)",
                l.max_gouge, l.gouges
            );
            for w in l.worst_gouges.iter().take(5) {
                println!(
                    "  gouge {:.3} mm at X {:.2}, Y {:.2}, Z {:.2}",
                    w[0], w[1], w[2], w[3]
                );
            }
            for w in l.worst.iter().take(5) {
                println!(
                    "  {:.3} mm left at X {:.2}, Y {:.2}, Z {:.2}",
                    w[0], w[1], w[2], w[3]
                );
            }
        }
        return Ok(if l.gouges > 0 {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    // (a block in a vise: the block simulated, as `simulate` does, at h mm cells)
    if job.stock_box.is_some() {
        return left_on_block(&job, &tps, &mesh, h, o.has("json"));
    }
    let ball = job
        .tools
        .iter()
        .filter_map(|t| match t.shape {
            marcam::job::ToolShape::Ball { diameter } => Some(diameter / 2.0),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min);
    let reach: f64 = o
        .flag("reach")
        .map_or(Ok(if ball.is_finite() { ball } else { 1.5875 }), |v| {
            v.parse().map_err(|_| format!("--reach: {v}"))
        })?;
    // (survey item 11) face by face: the point-vector check on each face (or the ones named),
    // how far a 4-axis tool may lean there, and the faces left for a rest finish
    if o.has("faces") {
        let ids: Vec<String> = o
            .flag("picks")
            .filter(|v| !v.is_empty())
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_default();
        let c = marcam::left3d::coverage(&job, &tps, &mesh, &ids, h, reach, 0.3)?;
        if o.has("json") {
            println!(
                "{}",
                serde_json::to_string_pretty(&c).map_err(|e| e.to_string())?
            );
        } else {
            println!("face by face (grid {h} mm, a {reach} mm ball): left along each point's normal; lean: degrees round the axis a tool square to X may lean and reach it");
            println!(
                "{:<14} {:>7} {:>9} {:>8} {:>8} {:>9} {:>11}",
                "face", "points", "worst mm", "over .05", "gouge", "lean deg", "no 4-axis"
            );
            for f in &c.faces {
                // (a painted pick's id is long: its start)
                let id = if f.id.chars().count() > 14 {
                    format!("{}...", f.id.chars().take(11).collect::<String>())
                } else {
                    f.id.clone()
                };
                println!(
                    "{:<14} {:>7} {:>9.3} {:>7.1}% {:>8.3} {:>9.0} {:>10.1}%",
                    id,
                    f.points,
                    f.worst,
                    100.0 * f.over,
                    f.gouge,
                    f.lean_deg,
                    100.0 * f.unreachable
                );
            }
            match &c.rest {
                Some(id) => println!("left for a rest finish (picks): {id}"),
                None => println!("nothing left over 0.05 mm that a tool reaches"),
            }
        }
        let left = c.faces.iter().any(|f| f.over > 0.0);
        return Ok(if left {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    let l = marcam::left3d::left_in_3d(&job, &tps, &mesh, h, reach);
    if o.has("json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&l).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "stock surface points on the part's length: {} (grid {h} mm)",
            l.points
        );
        if l.part_frame {
            println!("measured in the part's frame: the stock from its file (not a round bar), the fixture and the uncut blank outside the part's box left out");
        }
        let m = l.mesh;
        if m.sound() {
            println!(
                "the part's mesh: closed, its faces wound consistently outward (volume {:.0} mm3)",
                m.volume.abs()
            );
        } else {
            println!(
                "WARNING the part's mesh: {} open edge(s), {} edge(s) between faces wound opposite ways, volume {:.0} mm3: where it is not closed or not consistently outward, \"outside the part\" may be misread",
                m.open_edges, m.flipped_edges, m.volume
            );
        }
        println!(
            "left where the tool reaches: max {:.3} mm{}; points over 0.05 / 0.1 / 0.2 / 0.5 mm: {} / {} / {} / {}",
            l.max_left,
            l.max_at
                .map(|a| format!(" at X {:.2}, radius {:.2}, part angle {:.1}", a[0], a[1], a[2]))
                .unwrap_or_default()
                + &l.max_xyz
                    .filter(|_| l.part_frame)
                    .map(|p| format!(" (X {:.2}, Y {:.2}, Z {:.2})", p[0], p[1], p[2]))
                    .unwrap_or_default(),
            l.over[0],
            l.over[1],
            l.over[2],
            l.over[3]
        );
        println!(
            "inside corners a {reach} mm ball cannot reach: {} points over 0.05 mm, deepest {:.3} mm",
            l.unreachable, l.max_unreachable
        );
        println!(
            "{}",
            overhang_line(l.undercut, l.max_undercut, l.undercut_at)
        );
        println!(
            "of those reachable: {} points over 0.05 mm only a tool offset in Y reaches (over the axis its shank meets the part), most left {:.3} mm",
            l.needs_offset, l.max_needs_offset
        );
        for w in l.worst.iter().take(10) {
            println!(
                "  {:.3} mm at X {:.2}, radius {:.2}, part angle {:.1}",
                w[0], w[1], w[2], w[3]
            );
        }
    }
    Ok(if l.max_left > 0.05 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// `left3d` of a 3-axis (box stock) job: the block after its last program, simulated at `h` mm
/// cells, against the part's top over each cell.
fn left_on_block(
    job: &marcam::Job,
    tps: &[marcam::Toolpath],
    mesh: &Mesh,
    h: f64,
    json: bool,
) -> Result<ExitCode, String> {
    let res = marcam::simulate_block_job(job, tps, Some(mesh), h, GOUGE_TOL)
        .map_err(|e| e.to_string())?;
    let hm = &res.stock;
    let mut over = [0usize; 4];
    let mut worst: Vec<[f64; 3]> = Vec::new();
    for (k, p) in res.part.iter().enumerate() {
        let Some(p) = *p else { continue };
        let left = hm.z[k] - p;
        for (n, t) in [0.05, 0.1, 0.2, 0.5].iter().enumerate() {
            if left > *t {
                over[n] += 1;
            }
        }
        if left > 0.05 {
            let (x, y) = hm.centre(k % hm.nx, k / hm.nx);
            worst.push([left, x, y]);
        }
    }
    worst.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let last = res.programs.last();
    let dev = last.map(|p| p.deviation.clone());
    let (max_left, mean_left, max_gouge, gouge_cells) =
        dev.as_ref().map_or((0.0, 0.0, 0.0, 0), |d| {
            (d.max_left, d.mean_left, d.max_gouge, d.gouge_cells)
        });
    let cells = res.part.iter().filter(|p| p.is_some()).count();
    // (where the deepest cell below the part is: X, Y of its centre)
    let gouge_at = dev
        .as_ref()
        .and_then(|d| d.gouge_at)
        .filter(|_| max_gouge > 0.0);
    if json {
        let v = serde_json::json!({
            "kind": "block",
            "cell": hm.cell,
            "cells": cells,
            "max_left": max_left,
            "mean_left": mean_left,
            "over": over,
            "max_gouge": max_gouge,
            "gouge_cells": gouge_cells,
            "gouge_at": gouge_at.map(|(x, y)| [x, y]),
            "worst": worst.iter().take(10).collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
    } else {
        println!("the block after the last program, against the part's top: {cells} cells of the part (grid {h} mm)");
        println!(
            "left on the part: max {max_left:.3} mm, mean {mean_left:.3} mm; cells over 0.05 / 0.1 / 0.2 / 0.5 mm: {} / {} / {} / {}",
            over[0], over[1], over[2], over[3]
        );
        println!(
            "below the part: deepest {max_gouge:.3} mm{} ({gouge_cells} cells over {GOUGE_TOL} mm, holes and engraving left out)",
            gouge_at.map_or(String::new(), |(x, y)| format!(" at X {x:.2}, Y {y:.2}"))
        );
        for w in worst.iter().take(10) {
            println!("  {:.3} mm at X {:.2}, Y {:.2}", w[0], w[1], w[2]);
        }
    }
    Ok(if max_left > 0.05 || gouge_cells > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn cmd_simulate(o: &Opts) -> Result<ExitCode, String> {
    let job_path = o.one_input()?;
    warn_operations(job_path);
    let job = load_job(job_path)?;
    let num = |name: &str, default: f64| -> Result<f64, String> {
        o.flag(name).map_or(Ok(default), |v| {
            v.parse()
                .map_err(|_| format!("--{name}: not a number: {v}"))
        })
    };
    // --sim-res coarse|normal|fine|ultra sets both; --dx / --na override (default: fine)
    let preset = match o.flag("sim-res") {
        Some(name) => sim::Resolution::preset(name).ok_or(format!(
            "--sim-res: {name:?} is not coarse, normal, fine or ultra"
        ))?,
        None => sim::Resolution::preset("fine").expect("built in"),
    };
    let dx = num("dx", preset.dx)?;
    let na = num("na", preset.na as f64)? as usize;
    let out = PathBuf::from(o.flag("out").unwrap_or("."));
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (tps, mesh) = plan_job_with_mesh(&job, job_path)?;
    // (a block in a vise: the web app's block simulation, the engine's simulate_block_job)
    if let Some(sb) = job.stock_box {
        let cell = num("cell", preset.cell_for(&sb))?;
        return simulate_block(&job, &tps, mesh.as_ref(), cell, &out);
    }
    let res =
        simulate_job(&job, &tps, mesh.as_ref(), dx, na, GOUGE_TOL).map_err(|e| e.to_string())?;
    // replay to render the stock after each program
    // (the stock it starts from: a file's, or a piece carried in, as the simulation began)
    let mut stock = sim::RadialMap::of_job(res.stock.grid, &job);
    let cutters = |t: u32| marcam::tool_cutter(&job, t);
    let mut bad = false;
    // --gpu (built with the `gpu` feature): the stock for the previews on the GPU
    #[cfg(feature = "gpu")]
    let gpu = o.has("gpu").then(marcam_gpu::Gpu::new).flatten();
    #[cfg(not(feature = "gpu"))]
    if o.has("gpu") {
        return Err("this marcam was built without GPU support (cargo feature `gpu`)".into());
    }
    for (((tp, prog), (name, st, dev)), coll) in tps
        .iter()
        .zip(&job.programs)
        .zip(&res.programs)
        .zip(&res.collisions)
    {
        #[cfg(feature = "gpu")]
        {
            let used = marcam_gpu::simulate_or_cpu(
                gpu.as_ref(),
                &mut stock,
                std::slice::from_ref(tp),
                &cutters,
                (dx * 2.0).min(0.1),
            );
            if o.has("gpu") {
                println!("{name}: stock on {used:?}");
            }
        }
        #[cfg(not(feature = "gpu"))]
        sim::simulate(&mut stock, tp, &cutters, (dx * 2.0).min(0.1));
        // knurls and chamfers cut below the turned profile by design
        let shapes_part = prog.operations.iter().any(|o| {
            matches!(
                o,
                marcam::job::Operation::HelicalKnurl(_)
                    | marcam::job::Operation::FlankChamfer(_)
                    | marcam::job::Operation::RotaryThread(_)
                    | marcam::job::Operation::Parting(_)
            )
        });
        let png = out.join(format!("{name}_stock.png"));
        let title = format!("{name} - simulated stock (grey: part)");
        std::fs::write(
            &png,
            sim::stock_png(&title, &stock, &res.part.center, job.stock.radius),
        )
        .map_err(|e| format!("{}: {e}", png.display()))?;
        println!(
            "{name}: {} tool positions, {} cells cut, {} rapid(s) through stock",
            st.samples,
            st.cells_cut,
            st.rapid_hits.len()
        );
        println!(
            "  material left on the part: max {:.3} mm, mean {:.3} mm; deepest gouge {:.3} mm ({} cells over {GOUGE_TOL} mm)",
            dev.max_left, dev.mean_left, dev.max_gouge, dev.gouge_cells
        );
        if st.samples == 0
            && tp
                .moves
                .iter()
                .any(|m| matches!(m, marcam::Move::Cut { .. }))
        {
            println!(
                "  (not simulated: its tools have no full shape, e.g. a V-bit without a diameter)"
            );
        }
        if shapes_part && dev.gouge_cells > 0 {
            println!(
                "  (knurl/chamfer: cuts below the turned profile on purpose, so these are not counted as gouges)"
            );
        }
        if coll.count > 0 {
            println!(
                "  HOLDER/SHANK COLLISION: {} move(s), deepest {:.3} mm (first at move {})",
                coll.count_text(),
                coll.max_depth,
                coll.collisions[0].move_index
            );
        }
        println!("  preview: {}", png.display());
        bad |= !st.rapid_hits.is_empty() || (dev.gouge_cells > 0 && !shapes_part) || coll.count > 0;
    }
    Ok(if bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// `simulate` of a 3-axis (box stock) job: each program on the block the one before left, as
/// the web app simulates it; a PNG of the block after each, seen from above.
fn simulate_block(
    job: &marcam::Job,
    tps: &[marcam::Toolpath],
    mesh: Option<&Mesh>,
    cell: f64,
    out: &Path,
) -> Result<ExitCode, String> {
    let res =
        marcam::simulate_block_job(job, tps, mesh, cell, GOUGE_TOL).map_err(|e| e.to_string())?;
    let mut hm = res.stock.clone();
    let mut bad = false;
    for (tp, p) in tps.iter().zip(&res.programs) {
        let (st, dev, coll) = (&p.stats, &p.deviation, &p.collision);
        hm.z = p.z.iter().map(|&v| v as f64).collect();
        let png = out.join(format!("{}_stock.png", p.name));
        let title = format!("{} - simulated block, {cell:.3} mm cells", p.name);
        std::fs::write(&png, sim::block_png(&title, &hm, &res.part))
            .map_err(|e| format!("{}: {e}", png.display()))?;
        println!(
            "{}: {} tool positions, {} cells cut, {} rapid(s) through stock",
            p.name,
            st.samples,
            st.cells_cut,
            st.rapid_hits.len()
        );
        if mesh.is_some() {
            println!(
                "  material left on the part: max {:.3} mm, mean {:.3} mm; deepest gouge {:.3} mm ({} cells over {GOUGE_TOL} mm)",
                dev.max_left, dev.mean_left, dev.max_gouge, dev.gouge_cells
            );
            if dev.feature_cells > 0 {
                println!(
                    "  ({} cells cut below the part on purpose, by holes, engraving and the like: not counted as gouges)",
                    dev.feature_cells
                );
            }
            if dev.relief_cells > 0 {
                println!(
                    "  corner relief, as requested: {} cells, max {:.3} mm below the part (not counted as gouges)",
                    dev.relief_cells, dev.max_relief
                );
            }
        }
        if st.samples == 0
            && tp
                .moves
                .iter()
                .any(|m| matches!(m, marcam::Move::Line3 { .. }))
        {
            println!(
                "  (not simulated: its tools have no full shape, e.g. a V-bit without a diameter)"
            );
        }
        if coll.count > 0 {
            println!(
                "  HOLDER/SHANK COLLISION: {} move(s), deepest {:.3} mm (first at move {}: {})",
                coll.count_text(),
                coll.max_depth,
                coll.collisions[0].move_index,
                coll.collisions[0].contact
            );
        }
        println!("  preview: {}", png.display());
        bad |= !st.rapid_hits.is_empty() || dev.gouge_cells > 0 || coll.count > 0;
    }
    Ok(if bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// (survey item 35) Stock and setups for a part: [`marcam::suggest`].
fn cmd_suggest(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let mesh = Mesh::load(Path::new(path)).map_err(|e| e.to_string())?;
    let num = |k: &str, d: f64| -> Result<f64, String> {
        o.flag(k).map_or(Ok(d), |v| {
            v.parse().map_err(|_| format!("--{k}: not a number: {v}"))
        })
    };
    let (margin, reach) = (num("margin", 2.0)?, num("reach", 0.0)?);
    let stock =
        marcam::suggest::suggest_stock(&mesh, margin).ok_or("the model has no triangles")?;
    // (the setups found as the part lies in the block)
    let turned = Mesh {
        triangles: mesh
            .triangles
            .iter()
            .map(|t| {
                let m = marcam::carry_mesh::rotation(stock.rotate);
                [0, 1, 2].map(|k| marcam::carry_mesh::apply(m, t[k]))
            })
            .collect(),
        faces: Vec::new(),
    };
    let setups = marcam::suggest::suggest_setups(&turned, reach);
    if o.flag("json").is_some() {
        let v = serde_json::json!({"stock": stock, "setups": setups});
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "stock: {:.0} x {:.0} x {:.0} mm (the part {:.2} x {:.2} x {:.2}, turned X{:.0} Y{:.0} Z{:.0} deg; {:.1}x its box)",
        stock.size[0], stock.size[1], stock.size[2], stock.part[0], stock.part[1], stock.part[2],
        stock.rotate[0], stock.rotate[1], stock.rotate[2], stock.waste
    );
    for (k, s) in setups.setups.iter().enumerate() {
        println!(
            "setup {}: from {} ({:.0} mm2 more, {:.1}% of the part reached)",
            k + 1,
            s.from,
            s.area,
            100.0 * s.covered
        );
    }
    println!(
        "no setup reaches: {:.0} mm2 ({:.1}%)",
        setups.unreached_area,
        100.0 * setups.unreached
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_mesh_info(o: &Opts) -> Result<ExitCode, String> {
    let path = o.one_input()?;
    let mesh = Mesh::load(Path::new(path)).map_err(|e| e.to_string())?;
    println!("{path}: {} triangles", mesh.triangles.len());
    if let Some((lo, hi)) = mesh.bounds() {
        println!(
            "  bounds X {:.3}..{:.3}  Y {:.3}..{:.3}  Z {:.3}..{:.3}",
            lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
        );
        println!("  largest radius about X: {:.3}", mesh.max_radius());
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_toolpath(o: &Opts) -> Result<ExitCode, String> {
    let job_path = o.one_input()?;
    warn_operations(job_path);
    let job = load_job(job_path)?;
    let tps = plan_job(&job, job_path)?;
    let json = serde_json_string(&tps)?;
    // ignore a closed pipe (e.g. `| head`)
    let _ = writeln!(std::io::stdout(), "{json}");
    Ok(ExitCode::SUCCESS)
}

fn serde_json_string(tps: &[marcam::Toolpath]) -> Result<String, String> {
    marcam::toolpath::to_json(tps).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_left_under_an_overhang_is_said_to_be_left() {
        let s = super::overhang_line(27, 0.944, Some([-8.3, 5.885, -19.87]));
        assert_eq!(
            s,
            "left under an overhang (a 4-axis tool cannot reach it; material left, not a cut into the part): 27 points over 0.05 mm, most left 0.944 mm at X -8.30, radius 5.88, part angle -19.9"
        );
        assert!(!s.contains("deepest") && !s.contains("undercut"));
    }
}
