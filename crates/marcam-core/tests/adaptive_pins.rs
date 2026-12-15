//! Adaptive clearing leaves no pin between its passes (2026-12-12). Its level is a grid of
//! points; three passes whose discs only just met left a pin between them, about 0.05 mm wide
//! and the level's whole height, in which no point fell: the level read as cleared. Seen facing
//! a flat panel's top on the 4th axis (3D roughing, adaptive, at A 0): a pin 2.9 mm tall at
//! X -36.4, Y -0.8. Here every point of the panel's top, on a 0.01 mm grid, is within the
//! tool's radius of a cut at the top's level.

use marcam::Move;

/// A box from `a` to `b`, faces out.
fn cuboid(a: [f64; 3], b: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    let v = |i: usize| -> [f64; 3] {
        [
            if i & 1 == 0 { a[0] } else { b[0] },
            if i & 2 == 0 { a[1] } else { b[1] },
            if i & 4 == 0 { a[2] } else { b[2] },
        ]
    };
    let mut t = Vec::new();
    for q in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        t.push([v(q[0]), v(q[1]), v(q[2])]);
        t.push([v(q[0]), v(q[2]), v(q[3])]);
    }
    t
}

const PROJECT: &str = r#"schema_version = "0.2"
name = "a panel on a fixture"

[[models]]
id = "part"
name = "panel.stl"
kind = "mesh"
file = "panel.stl"
axis = "x"

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-3.175x25"

[[setups]]
id = "s1"
name = "the panel at A0"
kind = "indexed"
machine = "makera-z1-4axis"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000

[setups.stock]
shape = "file"
file = "stock.stl"
min = [-62.0, -20.0, -6.0]
max = [-8.0, 20.0, 15.0]

[setups.holding]
kind = "rotary_chuck"
chuck = 20.0

[[setups.operations]]
id = "top"
name = "face the panel's top"
type = "rough3d"
tool = 1
indexes = [0.0]
x_range = [-62.0, -8.0]
y_range = [-22.0, 22.0]
pattern = "adaptive"
stepover = 0.5
sample = 0.32
step_down = 2.0
floor = 12.0
leave_z = 0.0
leave_xy = 0.0
feed = 1200.0
plunge_feed = 360.0

[[setups.outputs]]
name = "panel"
title = "panel"
operations = ["top"]
"#;

#[test]
fn adaptive_leaves_no_pin_between_its_passes() {
    let panel = marcam::Mesh {
        triangles: cuboid([-60.0, -20.0, 6.0], [-10.0, 20.0, 12.0]),
        ..Default::default()
    };
    let mut stock = cuboid([-60.0, -20.0, 6.0], [-10.0, 20.0, 15.0]);
    stock.extend(cuboid([-62.0, -12.0, -6.0], [-8.0, 12.0, 6.0]));
    let stock = marcam::Mesh {
        triangles: stock,
        ..Default::default()
    };
    let libs = marcam::profiles::builtin_libraries();
    let jobs = marcam::project::jobs_from_any_with(PROJECT, &libs, &|s| {
        Some(if s.file == "stock.stl" {
            stock.clone()
        } else {
            panel.clone()
        })
    })
    .unwrap();
    let job = &jobs[0].1;
    let tp = marcam::plan_with_mesh(job, Some(&panel)).unwrap().remove(0);
    // the cuts at the top's level, bucketed by 2 mm squares
    let r = 1.5875;
    let mut segs: Vec<[f64; 4]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in &tp.moves {
        if let Move::Pose { tip, feed, .. } = m {
            if let (Some(p), Some(_)) = (prev, feed) {
                if p[2].max(tip[2]) < 12.5 {
                    segs.push([p[0], p[1], tip[0], tip[1]]);
                }
            }
            prev = Some(*tip);
        }
    }
    assert!(segs.len() > 1000, "{} cuts at the top", segs.len());
    let (x0, y0, b) = (-62.0, -22.0, 2.0);
    let (nx, ny) = (28usize, 24usize);
    let mut cells = vec![Vec::new(); nx * ny];
    for (k, s) in segs.iter().enumerate() {
        let lo = |a: f64, b0: f64| (((a - r - b0) / b).floor().max(0.0)) as usize;
        let hi = |a: f64, b0: f64, n: usize| ((((a + r - b0) / b).floor()) as usize).min(n - 1);
        for j in lo(s[1].min(s[3]), y0)..=hi(s[1].max(s[3]), y0, ny) {
            for i in lo(s[0].min(s[2]), x0)..=hi(s[0].max(s[2]), x0, nx) {
                cells[j * nx + i].push(k);
            }
        }
    }
    let gap = |x: f64, y: f64| -> f64 {
        let c = &cells[((y - y0) / b) as usize * nx + ((x - x0) / b) as usize];
        c.iter()
            .map(|&k| {
                let s = segs[k];
                let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
                let l2 = (dx * dx + dy * dy).max(1e-18);
                let t = (((x - s[0]) * dx + (y - s[1]) * dy) / l2).clamp(0.0, 1.0);
                (x - s[0] - t * dx).hypot(y - s[1] - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
            - r
    };
    let mut worst = (f64::NEG_INFINITY, 0.0, 0.0);
    for j in 0..4000 {
        let y = -19.995 + 0.01 * j as f64;
        for i in 0..5000 {
            let x = -59.995 + 0.01 * i as f64;
            let g = gap(x, y);
            if g > worst.0 {
                worst = (g, x, y);
            }
        }
    }
    assert!(
        worst.0 <= 0.0,
        "uncut {:.4} mm past the tool at X {:.3}, Y {:.3}",
        worst.0,
        worst.1,
        worst.2
    );
}
