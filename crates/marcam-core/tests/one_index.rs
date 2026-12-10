//! (survey item 20) What the per-angle 3-axis indexes cost against one rotary index queried
//! turned: build times, and the drops at the same places at each angle.

use marcam::dropcutter::{Cutter, DropCutter};
use marcam::mesh::Mesh;
use marcam::strategy::three_axis::DropCutter3;
use std::time::Instant;

#[test]
#[ignore]
fn per_angle_against_one_index() {
    let p = std::env::var("ONE_INDEX_MESH").expect("ONE_INDEX_MESH: an STL along X");
    let mesh = Mesh::load(std::path::Path::new(&p)).unwrap();
    let c = Cutter::Flat { radius: 1.5875 };
    let angles: Vec<f64> = (0..8).map(|k| k as f64 * 45.0).collect();
    let (lo, hi) = mesh.bounds().unwrap();
    let t = Instant::now();
    let per: Vec<DropCutter3> = angles.iter().map(|&a| DropCutter3::new(&mesh.rotated_x(a), c)).collect();
    let build8 = t.elapsed().as_secs_f64();
    let r = mesh.max_radius();
    let t = Instant::now();
    let one = DropCutter::reaching(&mesh, c, r);
    let build1 = t.elapsed().as_secs_f64();
    // drops over a grid at each angle
    let n = 120;
    let pts: Vec<(f64, f64)> = (0..n)
        .flat_map(|i| (0..n).map(move |j| (i, j)))
        .map(|(i, j)| {
            (
                lo[0] + (hi[0] - lo[0]) * i as f64 / (n - 1) as f64,
                -r + 2.0 * r * j as f64 / (n - 1) as f64,
            )
        })
        .collect();
    let t = Instant::now();
    let mut s3 = 0.0;
    for d in &per {
        for &(x, y) in &pts {
            s3 += d.z_at(x, y, -1e9).max(-1e3);
        }
    }
    let q8 = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let mut s1 = 0.0;
    let mut worst: f64 = 0.0;
    for (k, &a) in angles.iter().enumerate() {
        for &(x, y) in &pts {
            let z1 = one.radius_at_offset(x, a, y, -1e9).max(-1e3);
            s1 += z1;
            let z3 = per[k].z_at(x, y, -1e9).max(-1e3);
            if z3 > -1e3 + 1.0 && z1 > -1e3 + 1.0 {
                worst = worst.max((z1 - z3).abs());
            }
        }
    }
    let q1 = t.elapsed().as_secs_f64() - q8 * 0.0;
    eprintln!(
        "{} triangles: 8 indexes built in {build8:.3} s, queried {} drops in {q8:.3} s; one rotary index built in {build1:.3} s, queried in {q1:.3} s (with the comparison); largest difference {worst:.4} mm ({s3:.0} {s1:.0})",
        mesh.triangles.len(),
        8 * pts.len()
    );
}
