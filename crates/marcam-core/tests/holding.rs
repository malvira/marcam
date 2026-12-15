//! Workholding check and automatic tabs (survey item 31). An L-shaped plate cut out of a block
//! on a vise by a contour right through: with no tabs the check says the part is cut loose,
//! with tabs it does not; evenly spaced tabs land at its corners, `tab_place = "auto"` moves them
//! clear. A block turned over with a step cut along a Y face: the jaws touch it along too little
//! of that face. A thin grip is warned of.

use marcam::job::Job;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, jaw_check, plan};
use serde_json::{json, Value};

const L: [[f64; 2]; 6] = [
    [10.0, 8.0],
    [50.0, 8.0],
    [50.0, 20.0],
    [30.0, 20.0],
    [30.0, 32.0],
    [10.0, 32.0],
];
const R: f64 = 3.175 / 2.0;

fn setup(id: &str, stock: Value, ops: Value, jaws: Option<f64>) -> Value {
    let ids: Vec<Value> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    let mut holding = json!({"kind": "vise"});
    if let Some(j) = jaws {
        holding["jaws"] = json!(j);
    }
    json!({"id": id, "name": id, "machine": "makera-z1-4axis", "stock": stock, "clearance": 5.0,
           "part": ["bar"], "spindle_rpm": 12000, "holding": holding, "operations": ops,
           "outputs": [{"name": id, "title": id, "operations": ids}]})
}

fn jobs(setups: Value) -> Vec<Job> {
    let doc = json!({
        "schema_version": "0.2", "name": "holding",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0}],
        "setups": setups
    });
    let libs = marcam::profiles::builtin_libraries();
    let mut named =
        marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None).unwrap();
    if named.len() > 1 {
        marcam::carry::carry_stock(&mut named, &|_| None, None).unwrap();
    }
    named.into_iter().map(|(_, j)| j).collect()
}

fn block() -> Value {
    json!({"shape": "box", "min": [0.0, 0.0, -8.0], "max": [60.0, 40.0, 0.0]})
}

fn cut_out(extra: Value) -> Value {
    let mut o = json!({"id": "c", "type": "contour", "tool": 1, "path": L, "side": "outside", "depth": 8.2,
                       "step_down": 1.0, "feed": 800.0, "plunge_feed": 60.0, "tab_width": 4.0, "tab_height": 1.5});
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    json!([o])
}

fn warnings(job: &Job) -> Vec<String> {
    let tps = plan(job).unwrap();
    jaw_check(job, &tps).into_iter().map(|(_, w)| w).collect()
}

#[test]
fn a_part_cut_out_with_no_tabs_is_said_to_be_loose() {
    let none = jobs(json!([setup("s", block(), cut_out(json!({})), None)])).remove(0);
    let tabs = jobs(json!([setup(
        "s",
        block(),
        cut_out(json!({"tabs": 4})),
        None
    )]))
    .remove(0);
    let (wn, wt) = (warnings(&none), warnings(&tabs));
    eprintln!("no tabs: {wn:?}\ntabs: {wt:?}");
    assert!(
        wn.iter().any(|w| w.contains("free of what the jaws hold")),
        "{wn:?}"
    );
    assert!(
        !wt.iter().any(|w| w.contains("free of what the jaws hold")),
        "{wt:?}"
    );
}

/// The tabs left (blobs of material outside the part, below the stock's top, above the cut's
/// bottom): each one's middle, and the nearest of the part's corners to it.
fn tabs_and_corners(job: &Job) -> Vec<f64> {
    let tps = plan(job).unwrap();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    simulate3(&mut hm, &tps[0], &cutter, 0.05);
    let inside = |x: f64, y: f64| {
        let mut c = false;
        for i in 0..L.len() {
            let (a, b) = (L[i], L[(i + 1) % L.len()]);
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                c = !c;
            }
        }
        c
    };
    let near_part = |x: f64, y: f64| {
        (0..L.len()).any(|i| {
            let (a, b) = (L[i], L[(i + 1) % L.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (a[0] + dx * t - x).hypot(a[1] + dy * t - y) < 2.0 * R + 0.2
        })
    };
    let n = hm.nx * hm.ny;
    let tab = |c: usize| {
        let (x, y) = hm.centre(c % hm.nx, c / hm.nx);
        let z = hm.z[c];
        !inside(x, y) && near_part(x, y) && z > -8.0 && z < -6.0
    };
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for c0 in 0..n {
        if seen[c0] || !tab(c0) {
            continue;
        }
        let (mut sx, mut sy, mut k) = (0.0, 0.0, 0.0);
        let mut st = vec![c0];
        seen[c0] = true;
        while let Some(c) = st.pop() {
            let (x, y) = hm.centre(c % hm.nx, c / hm.nx);
            (sx, sy, k) = (sx + x, sy + y, k + 1.0);
            let (i, j) = (c % hm.nx, c / hm.nx);
            for (di, dj) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a >= 0 && b >= 0 && (a as usize) < hm.nx && (b as usize) < hm.ny {
                    let m = b as usize * hm.nx + a as usize;
                    if !seen[m] && tab(m) {
                        seen[m] = true;
                        st.push(m);
                    }
                }
            }
        }
        if k * 0.01 > 2.0 {
            let (x, y) = (sx / k, sy / k);
            out.push(
                L.iter()
                    .map(|p| (p[0] - x).hypot(p[1] - y))
                    .fold(f64::INFINITY, f64::min),
            );
        }
    }
    out
}

#[test]
fn auto_tabs_keep_clear_of_the_corners() {
    let even = jobs(json!([setup(
        "s",
        block(),
        cut_out(json!({"tabs": 4})),
        None
    )]))
    .remove(0);
    let auto = jobs(json!([setup(
        "s",
        block(),
        cut_out(json!({"tabs": 4, "tab_place": "auto"})),
        None
    )]))
    .remove(0);
    let (de, da) = (tabs_and_corners(&even), tabs_and_corners(&auto));
    eprintln!("tabs' distance to the nearest corner: even {de:.1?}, auto {da:.1?}");
    assert_eq!((de.len(), da.len()), (4, 4));
    // (a tab's half length and the tool's radius from its middle to the corner, beside it)
    let clear = 2.0 + R;
    assert!(de.iter().any(|&d| d < clear), "{de:?}");
    assert!(da.iter().all(|&d| d >= clear - 0.2), "{da:?}");
}

#[test]
fn even_is_as_it_was() {
    let a = plan(
        &jobs(json!([setup(
            "s",
            block(),
            cut_out(json!({"tabs": 4})),
            None
        )]))
        .remove(0),
    )
    .unwrap();
    let b = plan(
        &jobs(json!([setup(
            "s",
            block(),
            cut_out(json!({"tabs": 4, "tab_place": "even"})),
            None
        )]))
        .remove(0),
    )
    .unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}

#[test]
fn a_thin_grip_and_a_turned_block_gripped_where_it_was_cut_away_are_said() {
    let thin = jobs(json!([setup("s", block(), json!([]), Some(1.5))])).remove(0);
    let w = warnings(&thin);
    assert!(w.iter().any(|w| w.contains("only 1.5 mm deep")), "{w:?}");
    // a step 5 deep along the Y0 face, all along it; then turned over about Y: the step at the
    // bottom, where the jaws are
    let step = json!([{"id": "p", "type": "pocket", "tool": 1, "rect": [-2.0, -2.0, 62.0, 6.0], "depth": 5.0,
                       "step_down": 1.0, "stepover": 0.5, "feed": 800.0, "plunge_feed": 60.0}]);
    let js = jobs(json!([
        setup("a", block(), step, None),
        setup(
            "b",
            json!({"shape": "from_previous", "turn": "y180"}),
            json!([]),
            None
        )
    ]));
    let w0 = warnings(&js[0]);
    let w1 = warnings(&js[1]);
    eprintln!("first: {w0:?}\nturned: {w1:?}");
    assert!(
        w1.iter()
            .any(|w| w.contains("the jaws touch the carried stock's face at Y0.000")),
        "{w1:?}"
    );
    assert!(!w1.iter().any(|w| w.contains("Y40.000")), "{w1:?}");
}
