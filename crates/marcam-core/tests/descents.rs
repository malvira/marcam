//! Descents fed by the stock (survey item 45): on `tests/fixtures/descents` (item 38's 45 degree
//! ridge, item 33's pocket; the project's rotary setups on item 3's blades are not planned here), `descents = "stock"` leaves every move where it was and feeds the
//! descents along the surface at the cutting feed (marked for the NC check), the program clean
//! and quicker (the NC check's marks: verify.rs's tests).

use marcam::mesh::Mesh;
use marcam::{Move, Toolpath};
use std::path::PathBuf;

fn setups(names: &[&str]) -> Vec<(String, Vec<Toolpath>)> {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/descents");
    let (text, files) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("descents_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let mesh_of = |f: &str| {
        let (_, b) = files.iter().find(|(n, _)| n.ends_with(f)).unwrap();
        Mesh::from_bytes(b).unwrap()
    };
    let libs = marcam::profiles::builtin_libraries();
    let jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|s| Some(mesh_of(&s.file))).unwrap();
    names
        .iter()
        .map(|&n| {
            let job = &jobs.iter().find(|(s, _)| s == n).unwrap().1;
            let file = if n.starts_with("ridge") {
                "auto_angle.stl"
            } else {
                "corner_rest.stl"
            };
            let mesh = mesh_of(file);
            (
                n.to_string(),
                marcam::plan_with_mesh(job, Some(&mesh)).unwrap(),
            )
        })
        .collect()
}

/// Every Line3 / Rapid3 move's place, in order (comments and feeds left out).
fn places(tp: &Toolpath) -> Vec<[i64; 3]> {
    let q = |v: f64| (v * 1e4).round() as i64;
    tp.moves
        .iter()
        .filter_map(|m| match *m {
            Move::Line3 { x, y, z, .. } => Some([q(x), q(y), q(z)]),
            Move::Rapid3 { x, y, z } => Some([
                x.map_or(i64::MIN, q),
                y.map_or(i64::MIN, q),
                z.map_or(i64::MIN, q),
            ]),
            _ => None,
        })
        .collect()
}

fn check(before: &str, after: &str, gain: f64) {
    let t = std::time::Instant::now();
    let r = setups(&[before, after]);
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut secs = Vec::new();
    for (name, tps) in &r {
        let tp = &tps[0];
        let nc = marcam::post(tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{name}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let s = marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
        let marked = nc.matches(marcam::verify::SOFT_BEGIN).count();
        eprintln!("{name}: {:.1} min, {marked} marked runs", s / 60.0);
        secs.push((s, marked));
    }
    assert_eq!(places(&r[0].1[0]), places(&r[1].1[0]), "the same moves");
    assert_eq!(secs[0].1, 0, "the before marks nothing");
    assert!(secs[1].1 > 0, "the after marks its descents");
    assert!(secs[1].0 < gain * secs[0].0, "{:?}", secs);
    eprintln!("planned in {:.1} s", t.elapsed().as_secs_f64());
}

#[test]
fn the_ridge_by_the_stock_is_the_same_cut_quicker() {
    check("ridge_before", "ridge_after", 0.97);
}

#[test]
fn the_pocket_by_the_stock_is_the_same_cut_quicker() {
    check("pocket_before", "pocket_after", 0.5);
}
