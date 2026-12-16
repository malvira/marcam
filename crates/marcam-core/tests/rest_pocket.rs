//! 2D rest machining (survey item 43) on the rest2d fixture (a pocket with sharp corners and a
//! 4 mm slot): a 6 mm pocket, then a 2 mm one clearing all of it (as before) or only what the
//! 6 mm one left (`rest_tool = 1`). The same left in the pocket, in far less time.

use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, plan, post, verify_gcode};
use std::path::PathBuf;

fn jobs() -> Vec<(String, marcam::Job)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rest2d");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir.join("rest2d_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&text, &libs, &|_| None).unwrap()
}

/// The 2 mm pocket's time, and the most left in the pocket more than 1.05 mm in from its walls
/// (the 2 mm tool's corner radius) and above its floor.
fn run(job: &marcam::Job) -> (f64, f64) {
    let tps = plan(job).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m);
    let small = t
        .ops
        .iter()
        .filter(|(id, _, _)| *id == 1)
        .map(|o| o.2)
        .sum::<f64>();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.02);
    assert!(st.rapid_hits.is_empty());
    let outline = [
        [10.0, 8.0],
        [50.0, 8.0],
        [50.0, 28.0],
        [32.0, 28.0],
        [32.0, 38.0],
        [28.0, 38.0],
        [28.0, 28.0],
        [10.0, 28.0],
    ];
    let field = marcam::offset::DistanceField::new(
        &[outline.iter().copied().chain([outline[0]]).collect()],
        0.05,
        f64::INFINITY,
    );
    let mut most: f64 = 0.0;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let fi = (((x - field.x0) / field.h).round() as isize).clamp(0, field.nx as isize - 1)
                as usize;
            let fj = (((y - field.y0) / field.h).round() as isize).clamp(0, field.ny as isize - 1)
                as usize;
            if field.d[fj * field.nx + fi] > 1.05 {
                most = most.max(hm.z[j * hm.nx + i] - (-4.0));
            }
        }
    }
    (small, most)
}

#[test]
fn the_rest_pocket_leaves_the_same_in_no_more_time() {
    let jobs = jobs();
    let by = |id: &str| &jobs.iter().find(|(s, _)| s == id).unwrap().1;
    let (t0, w0) = run(by("before"));
    let (t1, w1) = run(by("after"));
    eprintln!("2 mm pocket: all of it {t0:.0} s, most left {w0:.3} mm; rest {t1:.0} s, most left {w1:.3} mm");
    assert!(w0 < 0.02, "{w0}");
    assert!(w1 <= w0 + 0.01, "{w0} {w1}");
    // (12-15: 137 s against 129 s. Main's pocket now skips the stock already cleared (in-process
    // stock, v7.14.2), so the whole pocket after the 6 mm is quick too, where it took 521 s when
    // 43 was written; the rest pocket's saving shows on the op test part, 234 to 114 s)
    assert!(t1 <= t0 * 1.02, "{t0} {t1}");
}

#[test]
fn no_rest_tool_is_as_it_was() {
    let jobs = jobs();
    let before = &jobs.iter().find(|(s, _)| s == "before").unwrap().1;
    let text = serde_json::to_string(before).unwrap();
    assert!(!text.contains("rest_tool"));
}
