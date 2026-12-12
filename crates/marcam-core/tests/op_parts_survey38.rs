//! (survey item 38: automatic raster angle, opt-in) on the op test part `op_block`: its raster3d
//! on the dome (picked: the dome, the round pocket's wall and floor) with `angle_mode = "auto"`.
//! Over its own range the picked faces are round, no main slope: the angle stays as set, the
//! G-code unchanged (a half is no better: its slopes, taken as axes, cancel too). Over the
//! north-east quarter (X 45 to 54, Y 33 to 42) the slopes face north-east: the passes turn up and
//! down them (45 degrees), against angle 0, after the part's rough3d. The measured what-is-left
//! and time are banded; the item's own finding (more time, opt-in) is in its README.

mod op_parts;

use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::Move;
use serde_json::{json, Value};

/// The most material left on the dome's north-east quarter (within 4.5 of its middle, X over
/// 45.5, Y over 33.5),
/// simulated in 0.05 mm cells.
fn most_left_ne(p: &Value, tps: &[marcam::Toolpath]) -> f64 {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap().unwrap();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| marcam::cutter_for(n, job.tool(n)?.shape).ok();
    for tp in tps {
        simulate3(&mut hm, tp, &cutter, 0.02);
    }
    let part = part_top(&hm, &mesh);
    let mut most = 0.0f64;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) < 4.5 && x > 45.5 && y > 33.5 {
                if let Some(z) = part[j * hm.nx + i] {
                    most = most.max(hm.z[j * hm.nx + i] - z);
                }
            }
        }
    }
    most
}

/// The cutting moves' length along X and along Y (mm).
fn along(tps: &[marcam::Toolpath]) -> (f64, f64) {
    let (mut ax, mut ay, mut at) = (0.0, 0.0, None::<[f64; 2]>);
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        if let Move::Line3 { x, y, .. } = *m {
            if let Some(a) = at {
                ax += (x - a[0]).abs();
                ay += (y - a[1]).abs();
            }
            at = Some([x, y]);
        } else {
            at = None;
        }
    }
    (ax, ay)
}

#[test]
fn op_block_auto_raster_angle() {
    let p = op_parts::project("op_block");
    let finish = |mode: &str, ne: bool| {
        let mut f = op_parts::op(&p, "setup1", "op10");
        f["id"] = json!("survey38");
        f["angle_mode"] = json!(mode);
        if ne {
            f["x_range"] = json!([45.0, 54.0]);
            f["y_range"] = json!([33.0, 42.0]);
        }
        f
    };
    // its own range: round, no main slope, the same program
    let fixed = op_parts::run(&op_parts::only(
        &p,
        "setup1",
        &[],
        &[finish("fixed", false)],
    ));
    let auto = op_parts::run(&op_parts::only(&p, "setup1", &[], &[finish("auto", false)]));
    op_parts::assert_clean(&auto, "auto, its own range", 0.01);
    assert_eq!(fixed.nc, auto.nc);
    // the north-east quarter, after the roughing
    let rough = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[]));
    let mut got = Vec::new();
    for mode in ["fixed", "auto"] {
        let q = op_parts::only(&p, "setup1", &["op5"], &[finish(mode, true)]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, mode, 0.01);
        let most = most_left_ne(&q, &r.tps);
        let fin = op_parts::run(&op_parts::only(&p, "setup1", &[], &[finish(mode, true)]));
        let (ax, ay) = along(&fin.tps);
        let secs = r.secs - rough.secs;
        eprintln!(
            "{mode}, north-east quarter: finish {secs:.0} s, cut along X {ax:.0} along Y {ay:.0} mm, most left {most:.4} mm"
        );
        got.push((secs, most, ax, ay));
    }
    let (b, a) = (got[0], got[1]);
    // angle 0: along X; auto: at 45 degrees, as much along X as along Y
    assert!(b.2 > 3.0 * b.3, "{got:?}");
    assert!((a.2 - a.3).abs() < 0.2 * a.2, "{got:?}");
    // up and down the slope: less left on it, in more time (12-12: angle 0 181 s, most 0.0588;
    // auto 217 s, most 0.0362; a change of more than a fifth is looked at)
    assert!(a.1 < 0.8 * b.1 && a.0 > b.0, "{got:?}");
    assert!((175.0..260.0).contains(&a.0), "{got:?}");
    assert!((0.029..0.044).contains(&a.1), "{got:?}");
}
