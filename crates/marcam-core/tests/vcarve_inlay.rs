//! V-carve upgrades (survey item 32): offset loops against rows, and a male inlay plug that
//! fits its pocket. An arrow (not symmetric, so the plug's mirroring counts) carved on a
//! vise with a 90 degree V-bit, its wide parts given a flat floor by the depth limit.

use marcam::job::Job;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, plan, post, verify_gcode};
use serde_json::{json, Value};

const ARROW: [[f64; 2]; 7] = [
    [10.0, 10.0],
    [30.0, 10.0],
    [30.0, 5.0],
    [42.0, 15.0],
    [30.0, 25.0],
    [30.0, 20.0],
    [10.0, 20.0],
];
const F: f64 = 1.2;

fn job(extra: Value) -> Job {
    let mut op = json!({"id": "v", "type": "vcarve", "tool": 1, "paths": [ARROW], "max_depth": F,
                        "stepover": 0.2, "sample": 0.1, "feed": 800.0, "plunge_feed": 60.0});
    for (k, v) in extra.as_object().unwrap() {
        op[k] = v.clone();
    }
    let doc = json!({
        "schema_version": "0.2", "name": "vcarve",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "vbit-90-3.175"}],
        "setups": [{"id": "s", "name": "s", "machine": "makera-z1-4axis",
                    "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [55.0, 30.0, 0.0]},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000, "operations": [op],
                    "outputs": [{"name": "out", "title": "out", "operations": ["v"]}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// Planned, clean NC, simulated (0.05 mm cells): the depth cut at each cell (from the top), and
/// the time.
fn run(extra: Value) -> (Heightmap3, f64) {
    let job = job(extra);
    let tps = plan(&job).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.02);
    assert!(st.rapid_hits.is_empty());
    (
        hm,
        marcam::estimate::estimate_toolpath(&tps[0], &m)
            .estimate
            .total_s,
    )
}

/// The arrow's signed distance (inside positive) of (x, y), and whether inside.
fn dist(x: f64, y: f64) -> f64 {
    let mut inside = false;
    let mut d = f64::INFINITY;
    for i in 0..ARROW.len() {
        let (a, b) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            inside = !inside;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        d = d.min((a[0] + dx * t - x).hypot(a[1] + dy * t - y));
    }
    if inside {
        d
    } else {
        -d
    }
}

/// Along the walls (0.2 mm in from the outline to the flat floor's edge): the most the carved
/// depth is off the V's.
fn wall_error(hm: &Heightmap3) -> f64 {
    let mut worst: f64 = 0.0;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let d = dist(x, y);
            if d > 0.2 && d < F - 0.1 {
                worst = worst.max((-hm.z[j * hm.nx + i] - d).abs());
            }
        }
    }
    worst
}

#[test]
fn offset_loops_cut_the_walls_true_where_rows_leave_ridges() {
    let (raster, t0) = run(json!({}));
    let (offset, t1) = run(json!({"vcarve_pattern": "offset"}));
    let (e0, e1) = (wall_error(&raster), wall_error(&offset));
    eprintln!("walls off the V by {e0:.3} -> {e1:.3} mm; {t0:.0} s -> {t1:.0} s");
    assert!(e0 > 0.06, "{e0}");
    assert!(e1 < 0.03, "{e1}");
}

#[test]
fn the_male_plug_turned_over_fits_its_pocket_with_the_glue_gap() {
    let (pocket, _) = run(json!({}));
    let (s, g) = (1.0, 0.1);
    let (plug, t) = run(json!({"inlay": "male", "start_depth": s, "glue_gap": g}));
    // turned over about Y at the arrow's middle (x 10..42: 26), its top S deep in the pocket:
    // at each of the pocket's cells, the plug's lowest point under it no lower than the floor
    let mid = 26.0;
    let at = |hm: &Heightmap3, x: f64, y: f64| {
        let i = ((x - hm.x0) / hm.cell) as usize;
        let j = ((y - hm.y0) / hm.cell) as usize;
        -hm.z[j * hm.nx + i]
    };
    let (mut least, mut wall_gap) = (f64::INFINITY, 0.0f64);
    for j in 0..pocket.ny {
        for i in 0..pocket.nx {
            let (x, y) = pocket.centre(i, j);
            let d = dist(x, y);
            if d < 0.05 {
                continue;
            }
            let floor = at(&pocket, x, y);
            let plug_cut = at(&plug, 2.0 * mid - x, y);
            let clear = floor - (s - plug_cut);
            least = least.min(clear);
            if d > 0.2 && d < 0.8 {
                wall_gap = wall_gap.max(clear);
            }
        }
    }
    eprintln!("plug {t:.0} s: least clearance {least:.3} mm, on the walls at most {wall_gap:.3}");
    assert!(least > -0.02, "{least}");
    // (the glue gap across, down the 45 degree wall)
    assert!(wall_gap < g + 0.08, "{wall_gap}");
}

#[test]
fn raster_and_none_are_as_they_were() {
    let a = plan(&job(json!({}))).unwrap();
    let b = plan(&job(json!({"vcarve_pattern": "raster", "inlay": "none"}))).unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}

/// A male plug deeper than the bit's V (the 90 degree 3.175 bit: 1.59 mm) is warned of when it is
/// planned; within it, not.
#[test]
fn a_plug_deeper_than_the_v_is_warned_of() {
    let warned = |s: f64| {
        let tps = plan(&job(
            json!({"inlay": "male", "start_depth": s, "glue_gap": 0.1}),
        ))
        .unwrap();
        tps[0]
            .notes
            .iter()
            .any(|w| w.contains("deeper than the bit's"))
    };
    assert!(warned(1.0));
    assert!(!warned(0.3));
}
