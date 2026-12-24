//! Links that stay down (survey item 27, `link = "stay_down"`): pocket, face, contour, engrave
//! and V-carve on a vise, each planned with the links as they were (`retract`, up to the safe
//! height every time) and staying down. The same cut (the simulated block the same, no rapid
//! through the stock, the NC clean), less time in the air.

use marcam::job::Job;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, post, verify_gcode};
use serde_json::{json, Value};

const MACHINE: &str = "makera-z1-4axis";

fn fixtures() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// The job, with `tests/fixtures/link_plate` as its part when `plate` (else no mesh).
fn project(op: &Value, link: &str, plate: bool) -> (Job, Option<marcam::Mesh>) {
    let mut op = op.clone();
    op["id"] = json!("op1");
    op["link"] = json!(link);
    let doc = json!({
        "schema_version": "0.2", "name": "links",
        "models": [if plate {
            json!({"id": "bar", "name": "link_plate.stl", "kind": "mesh", "file": "link_plate/link_plate.stl"})
        } else {
            json!({"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]})
        }],
        "tools": [
            {"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0},
            {"number": 2, "description": "V-bit 60", "kind": "vbit", "angle": 60.0, "diameter": 3.175}],
        "setups": [{"id": "s", "name": "s", "machine": MACHINE,
                    "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [60.0, 40.0, 0.0]},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000, "operations": [op],
                    "outputs": [{"name": "out", "title": "out", "operations": ["op1"]}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    let dir = fixtures();
    let job =
        marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|src| src.load(&dir).ok())
            .unwrap()
            .remove(0)
            .1;
    let mesh = if plate {
        marcam::load_mesh(&job, &dir).unwrap()
    } else {
        None
    };
    (job, mesh)
}

struct Run {
    secs: f64,
    rapid_s: f64,
    /// Z travelled up in rapids (mm).
    up: f64,
    z: Vec<f64>,
}

fn run(op: &Value, link: &str, plate: bool) -> Run {
    let (job, mesh) = project(op, link, plate);
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine(MACHINE).unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(
        issues.is_empty(),
        "{link}: {:?}",
        &issues[..issues.len().min(3)]
    );
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m);
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(
        st.rapid_hits.is_empty(),
        "{link}: a rapid through the stock"
    );
    let mut up = 0.0;
    let mut z = None::<f64>;
    for mv in &tps[0].moves {
        match mv {
            marcam::toolpath::Move::Rapid3 { z: Some(nz), .. } => {
                if let Some(o) = z {
                    up += (nz - o).max(0.0);
                }
                z = Some(*nz);
            }
            marcam::toolpath::Move::Line3 { z: nz, .. } => z = Some(*nz),
            _ => {}
        }
    }
    Run {
        secs: t.estimate.total_s,
        rapid_s: t.estimate.rapid_s,
        up,
        z: hm.z.clone(),
    }
}

/// Both ways: the same block, and staying down at most `most` of the time.
fn compare(name: &str, op: Value, most: f64) {
    compare_on(name, op, most, false)
}

fn compare_on(name: &str, op: Value, most: f64, plate: bool) {
    let a = run(&op, "retract", plate);
    let b = run(&op, "stay_down", plate);
    // (cells a hair inside the tool's reach, on the walls, may fall either way as the moves
    // are sampled from other starts)
    let differ =
        a.z.iter()
            .zip(&b.z)
            .filter(|(p, q)| (*p - *q).abs() > 0.02)
            .count();
    let vol = |z: &[f64]| z.iter().map(|v| -v).sum::<f64>();
    let worst = (vol(&a.z) - vol(&b.z)).abs() / vol(&a.z).max(1e-9);
    eprintln!(
        "{name}: retract {:.0} s (rapids {:.0} s, Z up {:.0} mm), stay_down {:.0} s (rapids {:.0} s, Z up {:.0} mm); {differ} cells of {} differ, the volume cut by {:.4}%",
        a.secs, a.rapid_s, a.up, b.secs, b.rapid_s, b.up, a.z.len(), 100.0 * worst
    );
    assert!(
        differ * 2000 < a.z.len() && worst < 1e-3,
        "{name}: the block differs"
    );
    assert!(
        b.secs <= most * a.secs,
        "{name}: {} s vs {} s",
        b.secs,
        a.secs
    );
}

/// A shaped pocket round two islands: from loop to loop along the floor, a hop to the next level.
#[test]
fn shaped_pocket() {
    compare(
        "shaped pocket",
        json!({"type": "pocket", "tool": 1, "depth": 3.0, "step_down": 1.0, "stepover": 0.5,
               "feed": 800.0, "plunge_feed": 150.0, "ramp": 3.0,
               "paths": [[[5.0, 5.0], [55.0, 5.0], [55.0, 35.0], [5.0, 35.0]],
                         [[15.0, 15.0], [22.0, 15.0], [22.0, 25.0], [15.0, 25.0]],
                         [[38.0, 12.0], [46.0, 20.0], [38.0, 28.0], [30.0, 20.0]]]}),
        0.95,
    );
}

#[test]
fn rect_pocket() {
    compare(
        "rect pocket",
        json!({"type": "pocket", "tool": 1, "rect": [5.0, 5.0, 55.0, 35.0], "depth": 4.0,
               "step_down": 0.5, "stepover": 0.5, "feed": 800.0, "plunge_feed": 150.0, "ramp": 3.0}),
        1.0,
    );
}

#[test]
fn face() {
    compare(
        "face",
        json!({"type": "face", "tool": 1, "depth": 1.5, "step_down": 0.3, "stepover": 0.6,
               "feed": 800.0, "plunge_feed": 150.0}),
        1.0,
    );
}

#[test]
fn contour_with_tabs() {
    compare(
        "contour with tabs",
        json!({"type": "contour", "tool": 1, "path": [[8.0, 8.0], [52.0, 8.0], [52.0, 32.0], [8.0, 32.0]],
               "side": "outside", "depth": 6.0, "step_down": 0.5, "tabs": 4, "feed": 800.0, "plunge_feed": 150.0}),
        0.98,
    );
}

#[test]
fn contour_with_leads() {
    compare(
        "contour with leads",
        json!({"type": "contour", "tool": 1, "path": [[8.0, 8.0], [52.0, 8.0], [52.0, 32.0], [8.0, 32.0]],
               "side": "outside", "depth": 6.0, "step_down": 0.5, "lead_in": 1.6, "lead_out": 1.6,
               "feed": 800.0, "plunge_feed": 150.0}),
        1.0,
    );
}

#[test]
fn engraved_text() {
    compare(
        "engrave",
        json!({"type": "engrave", "tool": 2, "text": "MARCAM 27", "text_height": 6.0, "text_at": [5.0, 15.0],
               "depth": 0.6, "step_down": 0.2, "feed": 600.0, "plunge_feed": 100.0}),
        0.8,
    );
}

#[test]
fn v_carved_text() {
    compare(
        "vcarve",
        json!({"type": "vcarve", "tool": 2, "text": "MAR", "text_height": 12.0, "text_at": [5.0, 12.0],
               "max_depth": 1.0, "stepover": 0.2, "sample": 0.2, "feed": 600.0, "plunge_feed": 100.0}),
        0.95,
    );
}

/// Facing to the stock's edges round what of the part stands above (a boss on the plate): over
/// it a hop just above it and the level before, not the safe height.
#[test]
fn face_to_the_stock_round_a_boss() {
    compare_on(
        "face to the stock",
        json!({"type": "face", "tool": 1, "depth": 1.5, "step_down": 0.5, "stepover": 0.6,
               "clear_to_stock": true, "feed": 800.0, "plunge_feed": 150.0}),
        0.98,
        true,
    );
}
