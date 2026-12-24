//! The exact view's empty cells: a ray through them lands where it did without them, at every
//! playhead, and looks at far fewer pieces; none of the cells known empty has stock in it.

use marcam::exact::{Scene, GRID_H};

fn scene() -> (Scene, u32) {
    let job: marcam::Job =
        serde_json::from_str(include_str!("../../../../examples/knob/knob.job.json")).unwrap();
    let tps = marcam::plan_with_mesh(&job, None).unwrap();
    let segs = marcam::sim::segments(&tps);
    let sc = Scene::of(job.stock.radius, job.stock.length, &segs, &|t| {
        marcam::left3d::solid(&job, t)
    });
    (sc, segs.len() as u32)
}

#[test]
fn rays_land_where_they_did_through_the_empty_cells() {
    let (sc, n) = scene();
    let g = sc.grid(GRID_H);
    let known = g.first.iter().filter(|v| **v != u32::MAX).count();
    assert!(known * 20 > g.first.len(), "{known} of {}", g.first.len());
    let (r, l) = (sc.shape.hi[1], -sc.shape.lo[0]);
    let mut seed = 7u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let (mut hits, mut tests) = (0, [0u64; 2]);
    for cut in [n, n / 2, n / 7, 1, 0] {
        for k in 0..400 {
            // (from all round, from the front, and from inside the bar's own box)
            let eye = match k % 3 {
                0 => [-0.3 * l, -4.0 * r, 3.0 * r],
                1 => [40.0, 2.0 * r * rnd(), -2.0 * r],
                _ => [-l * rnd(), 0.9 * r * rnd(), 1.2 * r],
            };
            let at = [
                -l * rnd() * 0.5,
                r * (2.0 * rnd() - 1.0),
                r * (2.0 * rnd() - 1.0),
            ];
            let d = [0, 1, 2].map(|i| at[i] - eye[i]);
            let m = d.iter().map(|v| v * v).sum::<f64>().sqrt();
            let d = d.map(|v| v / m);
            let (a, b) = (sc.cast(eye, d, cut), sc.cast_through(Some(&g), eye, d, cut));
            match (&a, &b) {
                (Some(a), Some(b)) => {
                    assert!((a.t - b.t).abs() < 1e-5, "cut {cut}: {} {}", a.t, b.t);
                    hits += 1;
                    tests[0] += (a.tests[0] + a.tests[1]) as u64;
                    tests[1] += (b.tests[0] + b.tests[1]) as u64;
                }
                (None, None) => {}
                _ => panic!("cut {cut}: {} {}", a.is_some(), b.is_some()),
            }
        }
    }
    assert!(hits > 300, "{hits}");
    // (the march's one look down the tree a pass already passes empty space fast: the cells save
    // about a sixth of its tests here, a fifth or more before it)
    assert!(tests[1] * 10 < tests[0] * 9, "{tests:?}");
}

#[test]
fn a_cell_known_empty_is_empty() {
    let (sc, _) = scene();
    let g = sc.grid(GRID_H);
    let [nx, ny, nz] = g.n;
    let mut looked = 0;
    for k in (0..g.first.len()).step_by(97) {
        let first = g.first[k];
        if first == u32::MAX {
            continue;
        }
        let (x, y, z) = (k / (ny * nz), (k / nz) % ny, k % nz);
        assert!(x < nx);
        // each corner, and its middle: a piece up to that segment holds it
        for c in 0..9 {
            let off = |b: usize| {
                if c == 8 {
                    0.5
                } else {
                    f64::from(c >> b & 1)
                }
            };
            let p = [
                g.lo[0] + (x as f64 + off(0)) * g.h,
                g.lo[1] + (y as f64 + off(1)) * g.h,
                g.lo[2] + (z as f64 + off(2)) * g.h,
            ];
            let mut held = false;
            sc.query(p, first + 1, &mut |i| {
                let pc = &sc.pieces[i];
                held |= marcam::exact::holds(pc, &sc.tools[pc.tool as usize], p, 1e-9).is_some();
            });
            assert!(held, "cell {x} {y} {z} corner {c}");
        }
        looked += 1;
    }
    assert!(looked > 100, "{looked}");
}

#[test]
fn the_texture_is_the_cells_x_fastest() {
    let (sc, _) = scene();
    let g = sc.grid(1.0);
    let t = g.texture();
    let [nx, ny, nz] = g.n;
    assert_eq!(t.len(), nx * ny * nz);
    for (x, y, z) in [
        (0, 0, 0),
        (nx - 1, 0, 0),
        (1, ny / 2, nz - 1),
        (nx / 2, 1, 2),
    ] {
        let v = g.first[(x * ny + y) * nz + z];
        let w = t[(z * ny + y) * nx + x];
        assert!(if v == u32::MAX {
            w == 1e9
        } else {
            w == v as f32
        });
    }
}

#[test]
fn the_cells_from_the_packed_pieces_are_the_same_ones() {
    let (sc, _) = scene();
    let (pieces, _, _) = sc.packed();
    let tools: Vec<[f64; 4]> = sc
        .tools
        .iter()
        .map(|t| [t.radius, f64::from(t.ball), t.cone, t.tip])
        .collect();
    let (a, b) = (
        sc.grid(GRID_H),
        Scene::of_packed(sc.shape.lo, sc.shape.hi, sc.frames.clone(), &tools, &pieces).grid(GRID_H),
    );
    assert_eq!(a.n, b.n);
    // (32 bits: a cell at the very limit may go either way)
    let off = a.first.iter().zip(&b.first).filter(|(x, y)| x != y).count();
    assert!(off * 1000 < a.first.len(), "{off} of {}", a.first.len());
}
