//! (Kiri:Moto set, K1) Outline: the part's walls at every step-down with nothing picked, on the
//! op test part `kiri_set` (a bin with a drafted wall, a foot fillet, a filleted pocket and two
//! through-holes): no gouge on the drafted wall or the fillets, the outer and inner walls in one
//! operation, the through-holes left out when asked, and a ramp in instead of a plunge.

use crate::op_parts;

use marcam::toolpath::Move;
use serde_json::{json, Value};

/// The bin's centre, its pocket's half width and its through-holes (`kiri_set.scad`).
const C: [f64; 2] = [36.0, 30.0];
const POCKET: f64 = 16.0;
const HOLES: [[f64; 2]; 2] = [[27.0, 21.0], [45.0, 21.0]];
const R: f64 = 3.175 / 2.0;

/// The kiri_set part on a vise with `ops` (built here, not from its .marcam: the engine alone).
fn project(ops: &[Value]) -> Value {
    let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
    json!({
        "schema_version": "0.2",
        "name": "kiri_set",
        "models": [{"id": "part", "kind": "mesh", "file": "kiri_set.stl", "name": "kiri_set.stl",
                     "axis": "x", "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "spiral-o-3.175x25",
                    "description": "Spiral O 3.175 x 25"}],
        "setups": [{
            "id": "setup1", "kind": "vise", "name": "vise", "machine": "makera-z1-4axis",
            "holding": {"kind": "vise", "tailstock": false}, "part": ["part"],
            "post": {"zero": {"at": ["min", "min", "max"], "on": "stock"}},
            "spindle_rpm": 12000, "clearance": 3.0,
            "stock": {"shape": "box", "min": [0.0, 0.0, -22.0], "max": [72.0, 60.0, 0.0]},
            "operations": ops,
            "outputs": [{"name": "test", "title": "test", "operations": ids}],
        }],
        "test_setup": "setup1",
    })
}

fn outline(extra: Value) -> Value {
    let mut o = json!({"id": "op1", "type": "outline", "tool": 1, "side": "both",
        "step_down": 2.0, "feed": 800.0, "plunge_feed": 200.0, "ramp": 3.0});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}

/// Every feed move's tip.
fn cuts(r: &op_parts::Run) -> Vec<[f64; 3]> {
    r.tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter_map(|m| match m {
            Move::Line3 { x, y, z, .. } => Some([*x, *y, *z]),
            _ => None,
        })
        .collect()
}

#[test]
fn outline_cuts_outer_and_inner_walls_without_gouging() {
    let r = op_parts::run(&project(&[outline(json!({}))]));
    op_parts::assert_clean(&r, "outline, both", 0.02);
    let pts = cuts(&r);
    let notes: Vec<&String> = r.tps.iter().flat_map(|t| &t.notes).collect();
    assert!(!notes.iter().any(|n| n.contains("GOUGE")), "{notes:?}");
    // the pocket's wall from inside it, above its floor (-11): the tool's edge on the wall
    let inner = pts.iter().any(|p| {
        p[2] > -10.0
            && p[2] < -2.0
            && (p[0] - (C[0] + POCKET - R)).abs() < 0.03
            && (p[1] - C[1]).abs() < POCKET - 4.0
    });
    assert!(inner, "no pass along the pocket's +X wall");
    // the outer wall at the bottom (-17): the draft (0.84) and the foot (2) out, then the tool
    let foot = C[0] + 21.0 + 16.0 * 3f64.to_radians().tan() + 2.0 + R;
    // (on the bottom level the tool stands where the fillet is a micron up: 0.06 mm in)
    let outer_low = pts
        .iter()
        .filter(|p| p[2] < -16.99)
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (outer_low - foot).abs() < 0.1,
        "at the foot {outer_low:.3}, want {foot:.3}"
    );
    // and higher up the drafted wall: in by the draft (no undercut: never further out than
    // the wall there, never into it)
    // (levels 17/9 mm apart from the stock's top: -3.78 and -9.44 among them)
    for z in [-17.0 * 2.0 / 9.0, -17.0 * 5.0 / 9.0] {
        let want = C[0] + 21.0 + (-1.0 - z) * 3f64.to_radians().tan() + R;
        let got = pts
            .iter()
            .filter(|p| (p[2] - z).abs() < 0.001)
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (got - want).abs() < 0.05,
            "at Z{z}: {got:.3}, want {want:.3}"
        );
    }
    eprintln!("outline both: {:.0} s, {} lines", r.secs, r.lines);
}

#[test]
fn outline_sides_and_through_holes() {
    let near_hole = |pts: &[[f64; 3]]| {
        pts.iter()
            .any(|p| p[2] < -11.5 && HOLES.iter().any(|h| (p[0] - h[0]).hypot(p[1] - h[1]) < 0.8))
    };
    let in_pocket = |pts: &[[f64; 3]]| {
        pts.iter().any(|p| {
            p[2] > -10.0 && (p[0] - C[0]).abs() < POCKET - 1.0 && (p[1] - C[1]).abs() < POCKET - 1.0
        })
    };
    let both = cuts(&op_parts::run(&project(&[outline(json!({}))])));
    assert!(near_hole(&both), "the through-holes' walls are cut");
    let skip = op_parts::run(&project(&[outline(json!({"omit_through": true}))]));
    op_parts::assert_clean(&skip, "outline, through-holes skipped", 0.02);
    let skip = cuts(&skip);
    assert!(!near_hole(&skip), "through-holes skipped");
    assert!(in_pocket(&skip), "the pocket still cut");
    let outside = cuts(&op_parts::run(&project(&[outline(
        json!({"side": "outside"}),
    )])));
    assert!(!in_pocket(&outside) && !near_hole(&outside), "outside only");
    let pockets = cuts(&op_parts::run(&project(&[outline(
        json!({"omit_pockets": true, "side": "inside"}),
    )])));
    // (the pocket opens to the outside through the slot down to Z-6: there its wall is the
    // outside's; below, a pocket, skipped; the holes are not pockets)
    assert!(near_hole(&pockets), "holes kept");
    assert!(
        !pockets
            .iter()
            .any(|p| p[2] < -6.5 && p[2] > -10.5 && (p[0] - (C[0] + POCKET - R)).abs() < 0.1),
        "the pocket skipped"
    );
}

#[test]
fn outline_ramps_in_and_wide_cut_out_and_tabs() {
    let r = op_parts::run(&project(&[outline(
        json!({"side": "outside", "wide": 2, "tabs": 4}),
    )]));
    op_parts::assert_clean(&r, "outline, wide with tabs", 0.02);
    let pts = cuts(&r);
    // wide: passes further out than the outline itself at the bottom
    let foot = C[0] + 21.0 + 16.0 * 3f64.to_radians().tan() + 2.0 + R;
    let far = pts
        .iter()
        .filter(|p| p[2] < -15.0)
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        far > foot + 2.0 * 1.5,
        "the wide cut-out's farthest pass at {far:.3}"
    );
    // tabs: at the bottom level the tool rises to the tabs' top somewhere along the wall
    let tab_top = -17.0 + 1.0;
    assert!(pts.iter().any(|p| (p[2] - tab_top).abs() < 1e-6), "tabs");
    // ramps: descents that move across as they go down (not only straight plunges)
    let mut ramps = 0;
    for t in &r.tps {
        let mut last: Option<[f64; 3]> = None;
        for m in &t.moves {
            if let Move::Line3 { x, y, z, .. } = m {
                if let Some(l) = last {
                    if *z < l[2] - 1e-6 && (x - l[0]).hypot(y - l[1]) > 0.5 {
                        ramps += 1;
                    }
                }
                last = Some([*x, *y, *z]);
            }
        }
    }
    assert!(ramps > 10, "{ramps} ramped descents");
}

/// The rapids of `r` that come down into what is left of the block (as the app's simulation
/// finds them): each level's loop is a little further out than the one above it (the draft),
/// so straight down over its start the tool would catch the sliver between them. (On the
/// cells of the roughing's rapid test: the smoothing's few microns round a corner of the path
/// the tool comes down on are not a rapid into the stock.)
fn rapids_into_stock(p: &Value, r: &op_parts::Run) -> Vec<String> {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let cutters = |t: u32| {
        job.tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    let mut hm = marcam::sim3::Heightmap3::new(&job.stock_box.unwrap(), 0.15);
    let mut out = Vec::new();
    for tp in &r.tps {
        for i in hm.cut(tp, &cutters, 0.1) {
            out.push(format!(
                "move {i}: {:?} after {:?}",
                tp.moves[i],
                tp.moves[i.saturating_sub(1)]
            ));
        }
    }
    out
}

#[test]
fn outline_comes_down_only_where_it_has_cut() {
    for extra in [
        json!({}),
        json!({"wide": 2, "tabs": 4}),
        json!({"ramp": 0.0}),
    ] {
        let p = project(&[outline(extra.clone())]);
        let r = op_parts::run(&p);
        let hits = rapids_into_stock(&p, &r);
        assert!(
            hits.is_empty(),
            "{extra}: {} rapids into the stock: {:?}",
            hits.len(),
            &hits[..hits.len().min(4)]
        );
        // (the small holes plunge: a ramp round them would wind down them many times)
        let most = if extra.get("wide").is_some() {
            6000
        } else {
            3000
        };
        assert!(r.lines < most, "{extra}: {} lines", r.lines);
    }
}

/// (The app's check, stock fitted to the part, step-down 0.4) a level a hair from a grid row put
/// the loop's crossing points on the grid's corners: their side told by geometry flipped by
/// rounding, the loop broke into pieces and was closed by a chord 0.2 mm into the wall, which the
/// plan's 2.5D check called a cut into the part. Every level whole, on three stock heights.
#[test]
fn outline_loops_stay_whole_at_every_level() {
    for (lo, hi) in [
        ([10.161, 4.161, -19.0], [61.839, 55.839, -0.5]),
        ([10.161, 4.161, -18.5], [61.839, 55.839, 0.0]),
        ([10.161, 4.161, -17.5], [61.839, 55.839, 1.0]),
    ] {
        let mut p = project(&[outline(json!({
            "step_down": 0.4, "feed": 300.0, "plunge_feed": 60.0, "bottom": -15.5
        }))]);
        p["setups"][0]["stock"] = json!({"shape": "box", "min": lo, "max": hi});
        let r = op_parts::run(&p);
        op_parts::assert_clean(&r, "outline", 0.02);
        let gouges: Vec<&String> = r
            .tps
            .iter()
            .flat_map(|t| t.notes.iter())
            .filter(|w| w.contains("GOUGE"))
            .collect();
        assert!(gouges.is_empty(), "stock {lo:?}..{hi:?}: {gouges:?}");
    }
}

/// (full-35: SolidCraft's Outline on the knob, its default bottom the part's lowest point, took the
/// holder of a 3.175 mm flat with no lengths given 6 mm into the bar, 819 moves) with no Bottom set
/// it goes no lower than the tool reaches from the bar's top (its stickout, flutes + 5 mm, less the
/// near-miss margin) and says where it stopped: the holder clears.
#[test]
fn outline_stays_within_the_tools_reach_by_default() {
    let knob = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/knob");
    let p = json!({
        "schema_version": "0.2", "name": "knob_outline",
        "models": [{"id": "body", "name": "Knob", "kind": "mesh", "file": "knob.stl", "axis": "x",
                     "translate": [0.0, 0.0, 0.0]}],
        "tools": [{"number": 1, "description": "3.175 mm flat end mill", "kind": "flat", "diameter": 3.175}],
        "setups": [{
            "id": "setup1", "name": "Rotary setup", "machine": "makera-z1-4axis", "clearance": 3.0,
            "part": ["body"], "spindle_rpm": 12000,
            "stock": {"shape": "cylinder", "radius": 10.5, "length": 37.0},
            "holding": {"kind": "rotary_chuck", "tailstock": false},
            "operations": [{"id": "op1", "type": "outline", "tool": 1, "index_a": 0.0, "side": "both",
                "step_down": 0.4, "feed": 300.0, "plunge_feed": 60.0, "ramp": 3.0}],
            "outputs": [{"name": "knob_outline", "title": "Outline", "operations": ["op1"]}],
        }],
    });
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |src: &marcam::job::MeshSource| src.load(&knob).ok();
    let jobs =
        marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).expect("its jobs");
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &knob).expect("the knob");
    let tps = marcam::plan_with_mesh(job, mesh.as_ref()).expect("planned");
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").expect("the Z1");
    let hits = marcam::collision_check(job, &tps, &m.post).expect("the holder check");
    // (10.5 - (9.525 + 5 - 0.5) = -3.525: where it stopped)
    assert!(hits.iter().all(|c| c.count == 0), "{hits:?}");
    let notes: Vec<&String> = tps.iter().flat_map(|t| &t.notes).collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("outline: stopped at Z-3.525") && n.contains("stickout")),
        "{notes:?}"
    );
}
