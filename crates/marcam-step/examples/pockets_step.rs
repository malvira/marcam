//! Writes tests/fixtures/step/pockets.step: a block with pockets that are not flat-floored boxes, as a
//! CAD program makes them (fillets as faces of their own).
//!
//!     cargo run -p marcam-step --example pockets_step
use solidcore_record::Vec3;
use solidcraft_kernel::{boolean, box_solid, fillet, step_export, Body, BoolOp};

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

fn cut(a: &Body, lo: [f64; 3], hi: [f64; 3]) -> Body {
    let tool = box_solid(p(lo[0], lo[1], lo[2]), p(hi[0], hi[1], hi[2])).unwrap();
    boolean(a, &tool, BoolOp::Cut).unwrap().unwrap()
}

/// The upright corners of the box x, y between two heights, and its edges at a height.
fn corners(x: [f64; 2], y: [f64; 2], z: f64) -> Vec<Vec3> {
    x.iter()
        .flat_map(|&a| y.iter().map(move |&b| p(a, b, z)))
        .collect()
}
fn edges(x: [f64; 2], y: [f64; 2], z: f64, r: f64) -> Vec<Vec3> {
    let (mx, my) = (0.5 * (x[0] + x[1]), 0.5 * (y[0] + y[1]));
    let mut v = vec![
        p(x[0], my, z),
        p(x[1], my, z),
        p(mx, y[0], z),
        p(mx, y[1], z),
    ];
    // (and its corners' arcs, of radius r)
    let k = r * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
    for a in x {
        for b in y {
            v.push(p(a + k * (mx - a).signum(), b + k * (my - b).signum(), z));
        }
    }
    v
}

fn main() {
    // 120 x 50 x 14, its top at Z0, stepped 3 down to the right of X30
    let mut b = box_solid(p(-60.0, -25.0, -14.0), p(60.0, 25.0, 0.0)).unwrap();
    b = cut(&b, [30.0, -30.0, -3.0], [70.0, 30.0, 5.0]);
    // a pocket 24 x 20, 6 deep, corners 4, its floor filleted 2
    let (x, y) = ([-52.0, -28.0], [-10.0, 10.0]);
    b = cut(&b, [x[0], y[0], -6.0], [x[1], y[1], 5.0]);
    b = fillet(&b, &corners(x, y, -3.0), 4.0).expect("corners");
    b = fillet(&b, &edges(x, y, -6.0, 4.0), 2.0).expect("floor");
    // a slot 12 wide along Y, open at both ends, 5 deep, filleted 2
    b = cut(&b, [-20.0, -30.0, -5.0], [-8.0, 30.0, 5.0]);
    b = fillet(&b, &[p(-20.0, 0.0, -5.0), p(-8.0, 0.0, -5.0)], 2.0).expect("slot");
    // a window 14 square through, corners 3
    let (x, y) = ([0.0, 14.0], [-7.0, 7.0]);
    b = cut(&b, [x[0], y[0], -20.0], [x[1], y[1], 5.0]);
    b = fillet(&b, &corners(x, y, -7.0), 3.0).expect("window");
    // a pocket 20 x 16 over the step, down to -8, corners 3, filleted 1.5
    let (x, y) = ([20.0, 40.0], [-20.0, -4.0]);
    b = cut(&b, [x[0], y[0], -8.0], [x[1], y[1], 5.0]);
    b = fillet(&b, &corners(x, y, -6.0), 3.0).expect("step's corners");
    b = fillet(&b, &edges(x, y, -8.0, 3.0), 1.5).expect("step's floor");
    // a pocket 16 x 14 in the lower part, 5 deep, corners 3, filleted 1.5, its rim rounded 1
    let (x, y) = ([38.0, 54.0], [4.0, 18.0]);
    b = cut(&b, [x[0], y[0], -8.0], [x[1], y[1], 5.0]);
    b = fillet(&b, &corners(x, y, -5.0), 3.0).expect("rim's corners");
    b = fillet(&b, &edges(x, y, -8.0, 3.0), 1.5).expect("rim's floor");
    b = fillet(&b, &edges(x, y, -3.0, 3.0), 1.0).expect("rim");
    let text = step_export(&[&b], "marcam").unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/step/pockets.step");
    std::fs::write(&out, text).unwrap();
    println!("{}", out.display());
}
