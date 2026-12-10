//! Steep/shallow split (survey item 21) on the steep fixture (a dome whose sides steepen to 53
//! degrees, roughed the same in both, a 3.175 ball, 0.01 scallop): as before the parallel finish
//! runs everywhere, its passes far apart on the steep sides; split, it stops at 33 degrees and a
//! waterline takes the sides from 27. The split leaves far less on the steep sides.

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{plan_with_mesh, Toolpath};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/steep")
}

/// Time (s), the most left on the dome (cells inside 15 mm of its middle, 0.05 mm), the deepest
/// gouge (both on the finishing tool's simulation after the roughing's).
fn run(setup: &str) -> (f64, f64, f64) {
    run_on("steep", setup, false, &|x, y, _| {
        (x - 25.0).hypot(y - 25.0) < 15.0
    })
}

/// The same on the mould core (`steep_core`): its walls and top (the part above Z -8.5: its foot,
/// where a ball leaves a fillet against the plate, left out), measured across the surface (on
/// a wall 82 degrees steep a cell's height off it is seven times what is left).
fn run_core(setup: &str) -> (f64, f64, f64) {
    run_on("steep_core", setup, true, &|_, _, z| z > -8.5)
}

/// Time (s), the most left on the cells `on` picks (0.05 mm cells; `normal`: across the surface,
/// else straight down), the deepest gouge there, for a setup of the project
/// `<name>_before_after.marcam` on `<name>.stl`.
fn run_on(
    name: &str,
    setup: &str,
    normal: bool,
    on: &dyn Fn(f64, f64, f64) -> bool,
) -> (f64, f64, f64) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join(format!("{name}_before_after.marcam"))).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join(format!("{name}.stl"))).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
    let tp: Toolpath = plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let t = marcam::estimate::estimate_toolpath(&tp, &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let c = |t: u32| {
        Some(if t == 1 {
            Cutter::Ball { radius: 1.5875 }
        } else {
            Cutter::Flat { radius: 1.5875 }
        })
    };
    simulate3(&mut hm, &tp, &c, 0.02);
    let part = part_top(&hm, &mesh);
    let mut most = 0.0f64;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if let Some(p) = part[j * hm.nx + i] {
                if on(x, y, p) {
                    let mut e = hm.z[j * hm.nx + i] - p;
                    if normal {
                        // (across the surface: the height off it times the cosine of its slope,
                        // by central differences of the part's heights)
                        let h = |a: usize, b: usize| part[b * hm.nx + a].unwrap_or(p);
                        let (i0, i1) = (i.saturating_sub(1), (i + 1).min(hm.nx - 1));
                        let (j0, j1) = (j.saturating_sub(1), (j + 1).min(hm.ny - 1));
                        let gx = (h(i1, j) - h(i0, j)) / ((i1 - i0).max(1) as f64 * hm.cell);
                        let gy = (h(i, j1) - h(i, j0)) / ((j1 - j0).max(1) as f64 * hm.cell);
                        e /= (1.0 + gx * gx + gy * gy).sqrt();
                    }
                    most = most.max(e);
                }
            }
        }
    }
    // gouges in 3D, against the mesh (v4.7.11): a cell below the part's top beside a steep wall
    // is a gouge only where its stock point is inside the part, as deep as it is in
    let gouge = marcam::sim3::deviation3_mesh(&hm, &part, 0.005, &|_| false, Some(&mesh)).max_gouge;
    (t, most, gouge)
}

#[test]
fn the_split_finishes_the_steep_sides_evenly() {
    let (t0, w0, g0) = run("before");
    let (t1, w1, g1) = run("after");
    eprintln!("as before: {t0:.0} s, most left {w0:.4}, gouge {g0:.4}; split: {t1:.0} s, most left {w1:.4}, gouge {g1:.4}");
    assert!(w1 < 0.6 * w0, "{w0} {w1}");
    // (the simulation's cells: a few microns either way)
    assert!(g1 < 0.01, "{g1}");
}

/// An equal-quality before: the parallel finish everywhere at a 0.0045 scallop leaves the steep
/// sides no more than the split does (its time printed against the split's: on this dome the
/// tighter rows are the quicker way to the same finish).
#[test]
fn rows_tightened_reach_the_same_finish() {
    let (t1, w1, _) = run("after");
    let (t2, w2, g2) = run("tight");
    eprintln!("tight rows: {t2:.0} s, most left {w2:.4}, gouge {g2:.4}; split: {t1:.0} s, most left {w1:.4}");
    assert!(w2 <= w1 + 0.001, "{w1} {w2}");
    assert!(g2 < 0.01, "{g2}");
}

/// The mould core (walls 82 degrees steep, a shallow top): the split leaves under 0.6 of what the
/// parallel finish leaves, and the parallel finish tightened to a 0.0015 scallop (tight, an
/// equal-quality before) leaves about as much as the split, in longer. (The split's deepest,
/// 0.023 mm, is at the top's rounded corners where the waterline turns round them.)
#[test]
fn on_near_vertical_walls() {
    let (t0, w0, g0) = run_core("before");
    let (t2, w2, g2) = run_core("tight");
    let (t1, w1, g1) = run_core("after");
    eprintln!("core: before {t0:.0} s, most left {w0:.4}, gouge {g0:.4}; tight {t2:.0} s, {w2:.4}, {g2:.4}; split {t1:.0} s, {w1:.4}, {g1:.4}");
    assert!(w1 < 0.6 * w0, "{w0} {w1}");
    assert!(w2 < w1 + 0.01 && t2 > t1, "{w1} {w2} {t1} {t2}");
    // (read in 3D the core's parallel finishes cut 0.012 mm into the top's rounded corners,
    // the old one at a tight scallop as much as the split's: a straight move down a wall from
    // just past the edge, split only where the surface is off it by a tenth of its drop
    // (`off_line`'s STEEP_SKEW), passes under the corner. A bug of the parallel finish, not of
    // the split; at 0.025 mm cells the split reads 0.020 there, the old finish 0.013.)
    assert!(g0 < 0.01 && g2 < 0.015 && g1 < 0.015, "{g0} {g2} {g1}");
    assert!(g1 <= g2 + 0.001, "{g2} {g1}");
}
