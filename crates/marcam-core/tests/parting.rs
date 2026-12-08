//! Parting (rotary): the knob cut off the bar behind it. The cut plans after the knob's own
//! programs without changing them, separates the part in the simulation (down to the sliver)
//! without touching it, takes its place from a picked edge or band, defaults to the part's
//! back, and a cut-off with operations after it is warned about.

use marcam::job::Operation;
use marcam::project::Project;
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn project() -> Project {
    let text =
        std::fs::read_to_string(root().join("examples/knob/knob_parting.marcam.toml")).unwrap();
    Project::from_json_any(&text).unwrap().0
}

fn job(p: &Project) -> marcam::job::Job {
    p.setup_job(&p.setups[0], &marcam::profiles::builtin_libraries())
        .unwrap()
}

#[test]
fn the_cut_off_separates_the_part_down_to_the_sliver_without_touching_it() {
    let j = job(&project());
    let tps = marcam::plan(&j).unwrap();
    assert_eq!(tps.len(), 3);
    let parting = &tps[2];
    assert!(
        parting.notes.iter().all(|n| !n.starts_with("(Warning")),
        "{:?}",
        parting.notes
    );
    // simulated: the groove behind the part is down to the 0.3 mm core, the part untouched
    let sim = marcam::simulate_job(&j, &tps, None, 0.1, 240, 0.02).unwrap();
    let g = sim.stock.grid;
    let row = |x: f64| ((x - g.x0) / g.dx).floor() as usize;
    let max_r = |i: usize| (0..g.na).map(|k| sim.stock.at(i, k)).fold(0.0, f64::max);
    let groove = max_r(row(-23.2));
    assert!(groove <= 0.3 + 0.02, "the groove's core: {groove}");
    let (_, st, dev) = &sim.programs[2];
    assert_eq!(dev.gouge_cells, 0, "the part is not cut into");
    assert!(st.rapid_hits.is_empty(), "no rapid through the stock");
    // the knob itself (its neck, behind the knurl) as turned
    let neck = max_r(row(-20.0));
    assert!((neck - 3.0).abs() < 0.2, "the neck: {neck}");
    // a time: the infeed slows as it goes in, so more than the straight depth at the feed
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let t = marcam::estimate::estimate_toolpath(parting, &m);
    assert!(
        t.estimate.total_s > 12.2 / 0.3 * (360.0 / 360.0) * 60.0 * (0.3 / 150.0),
        "{}",
        t.estimate.total_s
    );
    // the G-code passes the verifier
    let g = marcam::post(parting, &m.post);
    assert!(marcam::verify_gcode(&g, &marcam::limits_for(parting, &m.post)).is_empty());
}

#[test]
fn operations_after_a_cut_off_are_warned_about() {
    let mut p = project();
    // the cut-off first, the knob after it
    let outs = &mut p.setups[0].outputs;
    let last = outs.pop().unwrap();
    outs.insert(0, last);
    let tps = marcam::plan(&job(&p)).unwrap();
    assert!(
        tps[0]
            .notes
            .iter()
            .any(|n| n.contains("3 operation(s) come after the cut-off at X-21.700")),
        "{:?}",
        tps[0].notes
    );
    // a groove (stopping at a radius) is not a cut-off: no warning
    let Operation::Parting(_) = &p.setups[0].operations[3].op else {
        panic!("op4 is the parting")
    };
    let mut v: Value = serde_json::to_value(&p).unwrap();
    v["setups"][0]["operations"][3]["stop_radius"] = json!(5.0);
    let p: Project = serde_json::from_value(v).unwrap();
    let tps = marcam::plan(&job(&p)).unwrap();
    assert!(tps[0].notes.iter().all(|n| !n.starts_with("(Warning")));
}

#[test]
fn it_defaults_to_the_parts_back_and_snaps_to_a_picked_edge_or_band() {
    let p = project();
    let libs = marcam::profiles::builtin_libraries();
    let d = p
        .op_defaults("parting", "setup1", Some(3), &[], &libs, None, &|_| None)
        .unwrap();
    assert_eq!(d["x"], json!(-21.7));
    assert!(d["depth_per_rev"].as_f64().unwrap() > 0.0 && d.get("stop_radius").is_some());
    // picked: the knob's round edges and bands, on the revolved profile
    let marcam::project::ModelKind::Profile(prof) = &p.models[0].kind else {
        panic!("the knob is a profile")
    };
    let mesh = marcam::Mesh::revolve(prof, 360);
    let picks = marcam::pickables::pickables(&mesh, marcam::pickables::Frame::Rotary);
    let cx = marcam::pickables::ApplyContext {
        stock_top: None,
        tool_diameter: Some(3.0),
        model: "profile".into(),
        op: None,
    };
    let edge = picks
        .iter()
        .find(|q| q.kind == "circular_edge" && (q.data["x"].as_f64().unwrap() + 15.0).abs() < 1e-6)
        .expect("the edge at X-15");
    let (v, _) = marcam::pickables::apply("parting", &[edge], &cx).unwrap();
    assert_eq!(v["x"], json!(-15.0));
    let band = picks
        .iter()
        .find(|q| q.kind == "cylindrical_band")
        .expect("a band");
    let (v, _) = marcam::pickables::apply("parting", &[band], &cx).unwrap();
    assert_eq!(v["x"], band.data["x"][0]);
    assert!(v["top"].as_f64().unwrap() > 0.0);
}

#[test]
fn the_tools_side_of_the_line() {
    // a groove 4 mm wide with a 3 mm end mill at the line X -15: to its left, its right, or both
    let cut = |side: Option<&str>| {
        let mut op = json!({"type": "parting", "tool": 1, "x": -15.0, "width": 4.0,
            "stop_radius": 2.0, "depth_per_rev": 0.3, "feed": 200.0, "plunge_feed": 60.0});
        if let Some(s) = side {
            op["side"] = json!(s);
        }
        let j = marcam::Job::from_json(
            &json!({"schema_version": "0.1", "name": "side",
                "stock": {"radius": 10.0, "length": 40.0}, "clearance": 3.0, "spindle_rpm": 12000,
                "part": {"profile": {"points": [[-30.0, 6.0], [0.0, 6.0]]}},
                "tools": [{"number": 1, "description": "3 flat", "kind": "flat", "diameter": 3.0}],
                "programs": [{"name": "p", "title": "p", "operations": [op]}]})
            .to_string(),
        )
        .unwrap();
        let tps = marcam::plan(&j).unwrap();
        let (mut lo, mut hi, mut r_min, mut last) = (f64::MAX, f64::MIN, f64::MAX, 0.0);
        for m in &tps[0].moves {
            if let marcam::Move::Cut { x, r, .. } = m {
                lo = lo.min(x - 1.5);
                hi = hi.max(x + 1.5);
                r_min = r_min.min(*r);
                last = *x;
            }
        }
        ([lo, hi], r_min, last)
    };
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
    for (side, want, last) in [
        (None, [-19.0, -15.0], -16.5),
        (Some("left"), [-19.0, -15.0], -16.5),
        (Some("right"), [-15.0, -11.0], -13.5),
        (Some("centered"), [-17.0, -13.0], -14.5),
    ] {
        let (x, r_min, l) = cut(side);
        assert!(near(x, want), "{side:?}: {x:?}");
        assert!((r_min - 2.0).abs() < 1e-6, "{side:?}: down to {r_min}");
        // (the wall on the part's side last)
        assert!((l - last).abs() < 1e-6, "{side:?}: ends at {l}");
    }
}

#[test]
fn it_starts_from_what_the_operations_before_left() {
    // a bar 12 round turned down to 6 from X -20 to 0: a parting at X -12 starts
    // half a millimetre above that; one behind what was turned, from the bar; one alone, the bar
    let turned = json!({"type": "rotary_turning", "tool": 1, "rough_depth": 2.0, "rough_step": 1.5,
        "rough_feed": 400.0, "finish_allowance": 0.3, "finish_step": 0.5, "finish_feed": 400.0, "plunge_feed": 60.0});
    let part = |x: f64| {
        json!({"type": "parting", "tool": 1, "x": x, "stop_radius": 1.6, "depth_per_rev": 0.3,
            "feed": 180.0, "plunge_feed": 60.0})
    };
    let start = |ops: Vec<Value>| {
        let j = marcam::Job::from_json(
            &json!({"schema_version": "0.1", "name": "s", "stock": {"radius": 12.0, "length": 60.0},
                "clearance": 3.0, "spindle_rpm": 12000,
                "part": {"profile": {"points": [[-20.0, 6.0], [0.0, 6.0]]}},
                "tools": [{"number": 1, "description": "3 flat", "kind": "flat", "diameter": 3.0}],
                "programs": [{"name": "p", "title": "p", "operations": ops}]})
            .to_string(),
        )
        .unwrap();
        let tps = marcam::plan(&j).unwrap();
        // the first radius it goes down to before it cuts
        let at = tps[0]
            .moves
            .iter()
            .rposition(|m| matches!(m, marcam::Move::Operation { kind, .. } if kind == "parting"))
            .unwrap();
        tps[0].moves[at..]
            .iter()
            .take_while(|m| !matches!(m, marcam::Move::Cut { .. }))
            .filter_map(|m| match m {
                marcam::Move::Rapid { r: Some(r), .. } => Some(*r),
                _ => None,
            })
            .fold(f64::INFINITY, f64::min)
    };
    let r = start(vec![turned.clone(), part(-12.0)]);
    assert!((6.0..=7.0).contains(&r), "after turning: {r}");
    let r = start(vec![turned.clone(), part(-30.0)]);
    assert!((r - 12.5).abs() < 1e-6, "behind it: {r}");
    let r = start(vec![part(-12.0)]);
    assert!((r - 12.5).abs() < 1e-6, "alone: {r}");
    // (Mar: G0 Z3.300 where the bar stood at 3.9) a top typed lower than the bar is: still above it
    // (lower, within 0.3 of the tool's width of it: a plunge deeper than that is refused, see
    // a_top_typed_lower_is_where_its_cut_starts)
    let mut low = part(-12.0);
    low["top"] = json!(11.5);
    let r = start(vec![low.clone()]);
    assert!((r - 12.5).abs() < 1e-6, "a low top, the bar whole: {r}");
    low["top"] = json!(6.0);
    let r = start(vec![turned.clone(), low]);
    assert!((6.0..=7.0).contains(&r), "a low top, turned: {r}");
    // past the bar's front end: what is left behind it
    let mut front = part(1.5);
    front["side"] = json!("left");
    let r = start(vec![turned, front]);
    assert!((6.0..=7.0).contains(&r), "at the front, turned: {r}");
}

/// (Mar, 2026-12-08: "if there is already a path generated and you change the starting depth ...
/// the NC file is always stale and uses the old value") its top typed lower than what is left over
/// the groove: the rapid stays above what is left, the tool plunges straight down to the top at the
/// plunge feed and its helix starts there (the G-code changes with the top), with a warning; a
/// top at or above what is left plans as before. (Mar: "run a check against the sim and the
/// remaining stock from the previous operations. no warn if they have been cut. but normal warning
/// and errors if you are going to plunge into uncut stock too deep") what is left is the simulated
/// stock: turned down first, a top above it says nothing; a plunge into uncut stock deeper than 0.3
/// of the tool's diameter ("do 0.3 of tool diameter") is refused
#[test]
fn a_top_typed_lower_is_where_its_cut_starts() {
    let try_plan = |turned: bool, top: Option<f64>| {
        let mut op = json!({"type": "parting", "tool": 1, "x": -12.0, "stop_radius": 1.6,
            "depth_per_rev": 0.3, "feed": 180.0, "plunge_feed": 60.0});
        if let Some(t) = top {
            op["top"] = json!(t);
        }
        let mut ops = vec![op];
        if turned {
            ops.insert(0, json!({"type": "rotary_turning", "tool": 1, "rough_depth": 2.0, "rough_step": 1.5,
                "rough_feed": 400.0, "finish_allowance": 0.3, "finish_step": 0.5, "finish_feed": 400.0,
                "plunge_feed": 60.0}));
        }
        let j = marcam::Job::from_json(
            &json!({"schema_version": "0.1", "name": "s", "stock": {"radius": 12.0, "length": 60.0},
                "clearance": 3.0, "spindle_rpm": 12000,
                "part": {"profile": {"points": [[-20.0, 6.0], [0.0, 6.0]]}},
                "tools": [{"number": 1, "description": "3 flat", "kind": "flat", "diameter": 3.0}],
                "programs": [{"name": "p", "title": "p", "operations": ops}]})
            .to_string(),
        )
        .unwrap();
        let tps = marcam::plan(&j).map_err(|e| e.to_string())?;
        let at = tps[0]
            .moves
            .iter()
            .rposition(|m| matches!(m, marcam::Move::Operation { kind, .. } if kind == "parting"))
            .unwrap();
        let ms = &tps[0].moves[at..];
        let lowest_rapid = ms
            .iter()
            .take_while(|m| !matches!(m, marcam::Move::Cut { .. }))
            .filter_map(|m| match m {
                marcam::Move::Rapid { r: Some(r), .. } => Some(*r),
                _ => None,
            })
            .fold(f64::INFINITY, f64::min);
        let plunged = ms.iter().find_map(|m| match m {
            marcam::Move::Plunge { r, feed } => Some((*r, *feed)),
            _ => None,
        });
        let first_cut = ms.iter().find_map(|m| match m {
            marcam::Move::Cut { r, .. } => Some(*r),
            _ => None,
        });
        let warned = tps[0]
            .notes
            .iter()
            .any(|w| w.contains("plunges straight down"));
        Ok::<_, String>((lowest_rapid, plunged, first_cut.unwrap(), warned))
    };
    let plan = |top: Option<f64>| try_plan(false, top).unwrap();
    let (rapid, plunged, cut, warned) = plan(None);
    assert!(
        (rapid - 12.5).abs() < 1e-6 && plunged.is_none() && cut > 12.0 && !warned,
        "the bar's: {rapid} {plunged:?} {cut} {warned}"
    );
    let (rapid, plunged, cut, warned) = plan(Some(12.0));
    assert!(
        (rapid - 12.5).abs() < 1e-6 && plunged.is_none() && cut > 12.0 && !warned,
        "the bar's radius typed: {rapid} {plunged:?} {cut} {warned}"
    );
    // (the bar 12 round, a 3 mm tool: at most 0.9 mm straight in)
    let (rapid, plunged, cut, warned) = plan(Some(11.5));
    assert!(
        (rapid - 12.5).abs() < 1e-6,
        "never a rapid into the bar: {rapid}"
    );
    assert_eq!(
        plunged,
        Some((11.5, 60.0)),
        "plunged to its top at the plunge feed"
    );
    assert!(
        cut < 11.5 && cut > 11.4,
        "its helix starts at its top: {cut}"
    );
    assert!(warned, "said so");
    // turned down to 6 there first: a top of 7 is over what was cut, no plunge and no word
    let (_, plunged, cut, warned) = try_plan(true, Some(7.0)).unwrap();
    assert!(
        plunged.is_none() && cut < 7.0 && !warned,
        "over what was cut: {plunged:?} {cut} {warned}"
    );
    // a top half a millimetre into what the turning left: a plunge, said
    let left = try_plan(true, None).unwrap().0 - 0.5;
    let (_, plunged, _, warned) = try_plan(true, Some(left - 0.5)).unwrap();
    assert!(
        plunged.is_some_and(|(r, f)| (r - (left - 0.5)).abs() < 1e-9 && f == 60.0) && warned,
        "into what was left: {plunged:?} {warned}"
    );
    // 1 mm straight into the uncut bar with a 3 mm tool (0.9 at most): refused, and why
    let e = try_plan(false, Some(11.0)).unwrap_err();
    assert!(
        e.contains("plunge that deep straight into uncut stock") && e.contains("at least 11.100"),
        "{e}"
    );
}

/// (Mar: "parting operations should be allowed to go all the way through") the knob's cut-off
/// set to go right through: the simulated stock behind the knob down to nothing (the part off
/// the bar), the part not cut into, the tip 0.2 mm past the axis and no further, the G-code
/// passing the verifier; operations after it warned about as the part being off the bar
#[test]
fn right_through_the_part_comes_off_the_bar() {
    let p = project();
    let mut v: Value = serde_json::to_value(&p).unwrap();
    let Operation::Parting(_) = &p.setups[0].operations[3].op else {
        panic!("op4 is the parting")
    };
    v["setups"][0]["operations"][3]["through"] = json!(true);
    let p: Project = serde_json::from_value(v).unwrap();
    let j = job(&p);
    let tps = marcam::plan(&j).unwrap();
    let parting = &tps[2];
    assert!(
        parting.notes.iter().all(|n| !n.starts_with("(Warning")),
        "{:?}",
        parting.notes
    );
    // the tip: 0.2 mm past the axis, never more
    let low = parting
        .moves
        .iter()
        .filter_map(|m| match m {
            marcam::toolpath::Move::Cut { r, .. } => Some(*r),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min);
    assert!((low + 0.2).abs() < 1e-9, "{low}");
    let sim = marcam::simulate_job(&j, &tps, None, 0.1, 240, 0.02).unwrap();
    let g = sim.stock.grid;
    let row = |x: f64| ((x - g.x0) / g.dx).floor() as usize;
    let max_r = |i: usize| (0..g.na).map(|k| sim.stock.at(i, k)).fold(0.0, f64::max);
    let groove = max_r(row(-23.2));
    assert!(groove <= 0.02, "nothing left in the groove: {groove}");
    let (_, st, dev) = &sim.programs[2];
    assert_eq!(dev.gouge_cells, 0, "the part is not cut into");
    assert!(st.rapid_hits.is_empty(), "no rapid through the stock");
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let gc = marcam::post(parting, &m.post);
    assert!(gc.contains("right through"), "the G-code says so");
    assert!(marcam::verify_gcode(&gc, &marcam::limits_for(parting, &m.post)).is_empty());
    // the cut-off first: what comes after is said to be off the bar
    let mut p = p;
    let outs = &mut p.setups[0].outputs;
    let last = outs.pop().unwrap();
    outs.insert(0, last);
    let tps = marcam::plan(&job(&p)).unwrap();
    assert!(
        tps[0]
            .notes
            .iter()
            .any(|n| n.contains("the part is off the bar")),
        "{:?}",
        tps[0].notes
    );
}

/// Right through with a tool whose flutes are shorter than the bar's radius (the knob's 12 mm T1
/// on its 12.5 mm bar): planned all the same (Mar: the checks on tool length are not to refuse);
/// its shank, as wide as its flutes, goes down the groove they cut, and the holder check says
/// so as a near miss (no collision)
#[test]
fn right_through_with_short_flutes_the_holder_check_says_so() {
    let p = project();
    let mut v: Value = serde_json::to_value(&p).unwrap();
    v["setups"][0]["operations"][3]["through"] = json!(true);
    v["setups"][0]["operations"][3]["tool"] = json!(1);
    let p: Project = serde_json::from_value(v).unwrap();
    let j = job(&p);
    let tps = marcam::plan(&j).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let reps = marcam::collision_check(&j, &tps, &m.post).unwrap();
    let parting = reps
        .iter()
        .find(|r| r.program == tps[2].name)
        .expect("the parting's program checked");
    assert!(parting.count == 0 && parting.near > 0, "{reps:?}");
}
