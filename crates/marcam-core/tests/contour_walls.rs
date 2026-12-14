//! Contours round picked walls (Mar, 2026-12-14: "there is no way to mill these walls", the outer
//! side walls of a Gridfinity bin between its chamfered foot and stepped lip; then the walls inside
//! its pocket, "a simple contour like path that just traces the wall and cuts them with the side of
//! the mill"). A contour took only flat faces' edge loops and the part's outline: a wall clicked
//! picked nothing. Now a closed vertical wall, outer or inner, is a pick of its own: the contour
//! traces it with the side of the mill, from above down to the wall's foot, and cuts nothing of
//! the part.
//!
//! The bin of tests/fixtures/walls (marcam-fixtures `bin_walls`), and Mar's own two projects where
//! they are (the `fixtures-local` folder beside the checkout, or MARCAM_FIXTURES_LOCAL).

use marcam::pickables::{apply, pickables, setup_part, stock_top, ApplyContext, Frame, Pickable};
use marcam::Mesh;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture() -> PathBuf {
    root().join("tests/fixtures/walls")
}

fn walls(p: &[Pickable]) -> Vec<&Pickable> {
    p.iter().filter(|x| x.kind == "wall").collect()
}

fn f(p: &Pickable, k: &str) -> f64 {
    p.data[k].as_f64().unwrap()
}

fn path_of(v: &Value) -> Vec<[f64; 2]> {
    serde_json::from_value(v.clone()).unwrap()
}

/// Distance from `q` to the closed polyline `l`.
fn to_loop(l: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a[0] + dx * t - q[0]).hypot(a[1] + dy * t - q[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// A project (JSON) with `ops` added to its setup `setup` (the others off), planned: its toolpaths,
/// the gouge check's deepest cut into the part, its G-code.
struct Planned {
    tps: Vec<marcam::Toolpath>,
    gouge: f64,
    nc: Vec<String>,
}

fn plan(project: &Value, dir: &Path, setup: &str, ops: &[Value]) -> Planned {
    let mut p = project.clone();
    for s in p["setups"].as_array_mut().unwrap() {
        let mine = s["id"] == setup;
        let list = s["operations"].as_array_mut().unwrap();
        if mine {
            for o in list.iter_mut() {
                o["enabled"] = json!(false);
            }
            list.extend(ops.iter().cloned());
            s["outputs"] = json!([{ "name": "walls", "title": "walls",
                "operations": ops.iter().map(|o| o["id"].clone()).collect::<Vec<_>>() }]);
        }
    }
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = dir.to_path_buf();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).expect("its jobs");
    let job = &jobs.iter().find(|(n, _)| *n == setup).expect("the setup").1;
    let mesh = marcam::load_mesh(job, dir).expect("its part");
    let tps = marcam::plan_with_mesh(job, mesh.as_ref()).expect("planned");
    let m = marcam::profiles::builtin_machine(job.machine.as_deref().unwrap_or("makera-z1-4axis"))
        .expect("its machine");
    let nc = tps.iter().map(|tp| marcam::post(tp, &m.post)).collect();
    let gouge = marcam::gouge_check(job, &tps, mesh.as_ref())
        .expect("the gouge check")
        .iter()
        .map(|g| g.max_depth)
        .fold(0.0, f64::max);
    Planned { tps, gouge, nc }
}

/// A contour of tool 1 from the picks `picks` (their signatures kept, as the app keeps them).
fn contour(id: &str, picks: &[&Pickable], cx: &ApplyContext, tool: u32) -> Value {
    let (v, notes) = apply("contour", picks, cx).expect("a contour takes walls");
    let mut op = json!({ "id": id, "type": "contour", "tool": tool, "step_down": 1.0,
        "feed": 600.0, "plunge_feed": 100.0, "direction": "climb", "index_a": 0.0 });
    for (k, x) in v {
        op[k] = x;
    }
    op["picks"] = json!(picks
        .iter()
        .map(|p| p.signature.clone())
        .collect::<Vec<_>>());
    eprintln!("{id}: notes {notes:?}");
    op
}

/// The cutting moves' points (XY, Z) of every toolpath at or below `below`.
fn cuts(tps: &[marcam::Toolpath], below: f64) -> Vec<[f64; 3]> {
    tps.iter()
        .flat_map(|tp| tp.moves.iter())
        .filter_map(|m| match m {
            marcam::toolpath::Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
            _ => None,
        })
        .filter(|p| p[2] <= below)
        .collect()
}

#[test]
fn the_bins_walls_are_picks_for_a_contour() {
    let mesh = Mesh::load(&fixture().join("bin.stl")).unwrap();
    let p = pickables(
        &mesh,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let w = walls(&p);
    let find = |side: &str, top: f64, bottom: f64| {
        w.iter()
            .find(|x| {
                x.data["side"] == side
                    && (f(x, "top") - top).abs() < 1e-3
                    && (f(x, "bottom") - bottom).abs() < 1e-3
            })
            .copied()
            .unwrap_or_else(|| panic!("no {side} wall {bottom}..{top}: {w:#?}"))
    };
    let outer = find("outside", 25.0, 4.75);
    let inner = find("inside", 25.0, 6.5);
    let band = find("outside", 2.6, 0.8);
    assert_eq!(
        w.len(),
        3,
        "{:?}",
        w.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    // the outer wall: 41.5 square, corners radius 4; the pocket's: 1.2 in, radius 2.8
    let len = |x: &Pickable| f(x, "length");
    let round = |h: f64, r: f64| 8.0 * (h - r) + std::f64::consts::TAU * r;
    assert!(
        (len(outer) - round(20.75, 4.0)).abs() < 0.3,
        "{}",
        len(outer)
    );
    assert!(
        (len(inner) - round(19.55, 2.8)).abs() < 0.3,
        "{}",
        len(inner)
    );
    // nothing of the part on the tool's side above the outer wall's or the pocket wall's foot; the
    // chamfer over the band stands out past it
    assert_eq!(f(outer, "overhang"), 0.0);
    assert_eq!(f(inner, "overhang"), 0.0);
    assert!(
        (f(band, "overhang") - 2.15).abs() < 0.05,
        "{}",
        f(band, "overhang")
    );
    // a click on the wall picks it, not the part's outline (the wall comes first for a contour)
    assert_eq!(marcam::pickables::accepts("contour")[0], "wall");
}

#[test]
fn a_contour_round_the_bins_walls_traces_them_with_the_side_of_the_mill() {
    let dir = fixture();
    let project: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("bin.project.json")).unwrap())
            .unwrap();
    let mesh = Mesh::load(&dir.join("bin.stl")).unwrap();
    let p = pickables(
        &mesh,
        Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    );
    let outer = *walls(&p)
        .iter()
        .find(|x| x.data["side"] == "outside" && f(x, "top") > 20.0)
        .unwrap();
    let inner = *walls(&p)
        .iter()
        .find(|x| x.data["side"] == "inside")
        .unwrap();
    let cx = ApplyContext {
        stock_top: Some(26.0),
        tool_diameter: Some(3.175),
        model: "bin".into(),
        op: None,
    };
    let r = 3.175 / 2.0;
    for (wall, side, foot) in [(outer, "outside", 4.75), (inner, "inside", 6.5)] {
        let op = contour("walls", &[wall], &cx, 1);
        // from the stock's top down to the wall's foot, on the wall's side
        assert_eq!(op["side"], side);
        assert!((op["top"].as_f64().unwrap() - 26.0).abs() < 1e-9, "{op}");
        assert!(
            (op["depth"].as_f64().unwrap() - (26.0 - foot)).abs() < 1e-6,
            "{op}"
        );
        let run = plan(&project, &dir, "vise", std::slice::from_ref(&op));
        assert!(
            run.gouge <= 0.01,
            "{side}: {:.4} mm into the part",
            run.gouge
        );
        let lp = path_of(&wall.data["path"]);
        let low = cuts(&run.tps, 25.0);
        assert!(!low.is_empty(), "{side}: no cuts");
        // every cut on the wall: its centre a radius from the wall (leads off it, outward or into
        // the pocket), down to the foot and not below
        let zmin = low.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min);
        assert!((zmin - foot).abs() < 1e-3, "{side}: lowest cut {zmin}");
        let on = low
            .iter()
            .filter(|q| (to_loop(&lp, [q[0], q[1]]) - r).abs() < 0.01)
            .count();
        assert!(
            on as f64 >= 0.8 * low.len() as f64,
            "{side}: {on} of {} cuts a radius off the wall",
            low.len()
        );
        assert!(
            low.iter().all(|q| to_loop(&lp, [q[0], q[1]]) >= r - 0.01),
            "{side}: a cut closer than a radius to the wall"
        );
        assert!(run.nc.iter().any(|g| g.contains("G1")));
    }
    // both picked: each worked in turn, to its own foot
    let both = contour("both", &[outer, inner], &cx, 1);
    assert_eq!(both["regions"].as_array().unwrap().len(), 2, "{both}");
    let run = plan(&project, &dir, "vise", &[both]);
    assert!(run.gouge <= 0.01, "both: {:.4} mm into the part", run.gouge);
}

/// Mar's own projects: `wood-gridfinity-bin-2.marcam` (the bin upside down in a vise, its outer
/// walls) and `wood-gridfinity-bin-5.marcam` (setup 2, the bin turned over: its pocket's walls).
fn local(name: &str) -> Option<(Value, PathBuf)> {
    let base = std::env::var("MARCAM_FIXTURES_LOCAL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root().join("../fixtures-local"));
    let file = base.join("gridfinity").join(name);
    let Ok(bytes) = std::fs::read(&file) else {
        eprintln!("skipped: no {}", file.display());
        return None;
    };
    let (text, files) = marcam::project_file::read_bundle(&bytes).expect("a bundle");
    let dir = std::env::temp_dir().join(format!("marcam-walls-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (n, b) in files {
        std::fs::write(dir.join(n), b).unwrap();
    }
    let json = marcam::project_file::to_json_text(&text).expect("its project");
    Some((serde_json::from_str(&json).unwrap(), dir))
}

fn marss_wall(name: &str, setup: &str, side: &str) {
    let Some((project, dir)) = local(name) else {
        return;
    };
    let text = serde_json::to_string(&project).unwrap();
    let (proj, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let (sid, part, frame) = setup_part(&proj, Some(setup), None, 0.0, &|src| {
        src.load(&dir).map_err(|e| e.to_string())
    })
    .unwrap();
    let p = pickables(&part, frame);
    // the tallest wall on that side
    let wall = *walls(&p)
        .iter()
        .filter(|x| x.data["side"] == side)
        .max_by(|a, b| (f(a, "top") - f(a, "bottom")).total_cmp(&(f(b, "top") - f(b, "bottom"))))
        .unwrap_or_else(|| panic!("{name}: no {side} wall"));
    eprintln!("{name}: {}", wall.label);
    assert!(f(wall, "top") - f(wall, "bottom") > 12.0, "{}", wall.label);
    // (the pocket's walls: the stacking lip's ledge hangs over them; the contour keeps that far
    // off, as close as a cutter from above gets)
    eprintln!("{name}: overhang {}", f(wall, "overhang"));
    let model = proj.setups.iter().find(|s| s.id == sid).unwrap().part[0].clone();
    let cx = ApplyContext {
        stock_top: stock_top(&proj, &sid),
        tool_diameter: Some(3.175),
        model,
        op: None,
    };
    let op = contour("walls", &[wall], &cx, 1);
    let run = plan(&project, &dir, &sid, &[op]);
    assert!(
        run.gouge <= 0.01,
        "{name}: {:.4} mm into the part",
        run.gouge
    );
    for tp in &run.tps {
        assert!(
            !tp.notes.iter().any(|n| n.contains("GOUGE")),
            "{name}: {:?}",
            tp.notes
        );
    }
    let low = cuts(&run.tps, f(wall, "top"));
    {
        let mut worst = (f64::INFINITY, [0.0; 3], [0.0; 3]);
        for q in low.iter().step_by(1) {
            for t in &part.triangles {
                for v in t {
                    if v[2] > q[2] + 0.01 {
                        let d = (v[0] - q[0]).hypot(v[1] - q[1]);
                        if d < worst.0 {
                            worst = (d, *q, *v);
                        }
                    }
                }
            }
        }
        // (no point of the part above a cut nearer the tool's axis than its radius: the
        // pocket's corners under the lip's ledge, 1.1 mm round there, looped into the part)
        assert!(
            worst.0 >= 3.175 / 2.0 - 0.01,
            "{name}: the part {worst:?} within the tool"
        );
    }
    let zmin = low.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min);
    assert!(
        (zmin - f(wall, "bottom")).abs() < 1e-3,
        "{name}: lowest cut {zmin}"
    );
}

#[test]
fn mars_bin_outer_walls() {
    marss_wall("wood-gridfinity-bin-2.marcam", "setup1", "outside");
}

#[test]
fn mars_bin_pocket_walls() {
    marss_wall("wood-gridfinity-bin-5.marcam", "setup2", "inside");
}
