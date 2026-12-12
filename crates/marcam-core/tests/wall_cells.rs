//! The 3-axis simulation's part height where a cell centre lies on a vertical wall: a tool beside
//! the wall, only touching it, is no cut into the part (the app's steep-walls check read 0.251 mm
//! there); one that does go into the wall still is.

use marcam::dropcutter::Cutter;
use marcam::job::StockBox;
use marcam::mesh::Mesh;
use marcam::sim3::{deviation3, deviation3_mesh, part_top, simulate3, Heightmap3};
use marcam::{Move, Toolpath};

fn quad(t: &mut Vec<[[f64; 3]; 3]>, p: [[f64; 3]; 4]) {
    t.push([p[0], p[1], p[2]]);
    t.push([p[0], p[2], p[3]]);
}

/// A 64 x 28 block, its top at -0.5, with a pocket X 24..38, Y 8..20, its floor at -5.5.
fn block() -> Mesh {
    let (xs, ys) = ([0.0, 24.0, 38.0, 64.0], [0.0, 8.0, 20.0, 28.0]);
    let h = |i: usize, j: usize| if i == 1 && j == 1 { -5.5 } else { -0.5 };
    let mut t = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            let z = h(i, j);
            let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
            quad(&mut t, [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]]);
            // the walls up to the cells beside (where they are higher)
            if i + 1 < 3 && h(i + 1, j) > z {
                quad(
                    &mut t,
                    [[x1, y0, z], [x1, y1, z], [x1, y1, -0.5], [x1, y0, -0.5]],
                );
            }
            if i > 0 && h(i - 1, j) > z {
                quad(
                    &mut t,
                    [[x0, y1, z], [x0, y0, z], [x0, y0, -0.5], [x0, y1, -0.5]],
                );
            }
            if j + 1 < 3 && h(i, j + 1) > z {
                quad(
                    &mut t,
                    [[x1, y1, z], [x0, y1, z], [x0, y1, -0.5], [x1, y1, -0.5]],
                );
            }
            if j > 0 && h(i, j - 1) > z {
                quad(
                    &mut t,
                    [[x0, y0, z], [x1, y0, z], [x1, y0, -0.5], [x0, y0, -0.5]],
                );
            }
        }
    }
    Mesh {
        triangles: t,
        faces: vec![],
    }
}

/// [`block`] as a closed solid, its faces wound outward (for measures in 3D): down to -16.5.
fn solid() -> Mesh {
    let (x0, x1, y0, y1, b, t) = (0.0, 64.0, 0.0, 28.0, -16.5, -0.5);
    let (px0, px1, py0, py1, f) = (24.0, 38.0, 8.0, 20.0, -5.5);
    let mut tr = Vec::new();
    // the top round the pocket (up), the pocket's floor (up), the bottom (down)
    for (a, c) in [
        ([x0, y0], [x1, py0]),
        ([x0, py1], [x1, y1]),
        ([x0, py0], [px0, py1]),
        ([px1, py0], [x1, py1]),
    ] {
        quad(
            &mut tr,
            [
                [a[0], a[1], t],
                [c[0], a[1], t],
                [c[0], c[1], t],
                [a[0], c[1], t],
            ],
        );
    }
    quad(
        &mut tr,
        [[px0, py0, f], [px1, py0, f], [px1, py1, f], [px0, py1, f]],
    );
    quad(
        &mut tr,
        [[x0, y0, b], [x0, y1, b], [x1, y1, b], [x1, y0, b]],
    );
    // a wall from p to q (seen with the solid on the right of p -> q when looking down: outward
    // to the left), from `lo` up to `hi`
    let mut wall = |p: [f64; 2], q: [f64; 2], lo: f64, hi: f64| {
        quad(
            &mut tr,
            [
                [p[0], p[1], lo],
                [q[0], q[1], lo],
                [q[0], q[1], hi],
                [p[0], p[1], hi],
            ],
        );
    };
    // the outer sides (counter-clockwise from above: outward to the right of travel)
    wall([x0, y0], [x1, y0], b, t);
    wall([x1, y0], [x1, y1], b, t);
    wall([x1, y1], [x0, y1], b, t);
    wall([x0, y1], [x0, y0], b, t);
    // the pocket's walls (clockwise from above: facing into the pocket)
    wall([px0, py0], [px0, py1], f, t);
    wall([px0, py1], [px1, py1], f, t);
    wall([px1, py1], [px1, py0], f, t);
    wall([px1, py0], [px0, py0], f, t);
    Mesh {
        triangles: tr,
        faces: vec![],
    }
}

/// How deep a ball (radius 1.5) run down the wall at X 38 along Y, its centre `off` from the wall,
/// cuts into the part as the simulation has it, on cells `cell` wide.
fn gouge(cell: f64, off: f64) -> f64 {
    cut(cell, off, Cutter::Ball { radius: 1.5 }, -4.5, false)
}

/// [`gouge`] for any cutter, its tip at `z`; `mesh`: measured in 3D against the part.
fn cut(cell: f64, off: f64, cutter: Cutter, z: f64, mesh: bool) -> f64 {
    let m = block();
    let sb = StockBox {
        min: [0.0, 0.0, -16.5],
        max: [64.0, 28.0, 0.0],
    };
    let x = 38.0 - off;
    let moves = vec![
        Move::Rapid3 {
            x: Some(x),
            y: Some(10.0),
            z: Some(3.0),
        },
        Move::Line3 {
            x,
            y: 10.0,
            z,
            axis: [0.0, 0.0, 1.0],
            feed: 300.0,
        },
        Move::Line3 {
            x,
            y: 18.0,
            z,
            axis: [0.0, 0.0, 1.0],
            feed: 300.0,
        },
    ];
    let mut tp: Toolpath = serde_json::from_value(serde_json::json!({
        "name": "t", "title": "t", "tool": null, "notes": [], "reset_a": false, "safe_r": 3.0, "moves": []
    }))
    .unwrap();
    tp.moves = std::iter::once(Move::ToolChange {
        tool: 1,
        rpm: 12000,
    })
    .chain(moves)
    .collect();
    let mut hm = Heightmap3::new(&sb, cell);
    simulate3(&mut hm, &tp, &|_| Some(cutter), 0.05);
    let part = part_top(&hm, &m);
    if mesh {
        deviation3_mesh(&hm, &part, 0.02, &|_| false, Some(&solid())).max_gouge
    } else {
        deviation3(&hm, &part, 0.02).max_gouge
    }
}

#[test]
fn a_tool_touching_a_wall_on_a_row_of_cell_centres_is_no_gouge() {
    // (64 / 240: a row of centres at X 38.000, on the wall; the tool within a micron or two of it,
    // as a finish leaves it)
    let on = 64.0 / 240.0;
    for cell in [on, 0.25, 0.1] {
        let g = gouge(cell, 1.5 - 1e-4);
        assert!(g < 0.01, "cell {cell}: {g} mm into the part");
    }
    // into the wall by 0.3: said
    for cell in [on, 0.25, 0.1] {
        let g = gouge(cell, 1.2);
        assert!(g > 0.2, "cell {cell}: only {g}");
    }
}

#[test]
fn a_flat_grazing_a_wall_is_as_deep_as_it_goes_in_not_the_walls_height() {
    // (the toolpath survey, 2026-12-10: "4.0 mm below the part" in 2 cells where the tool went
    // hundredths into a wall 4 mm high; along Z a cell beside a wall reads the wall's height)
    let flat = Cutter::Flat { radius: 1.5 };
    // 0.08 into the wall (X 38), the cells' centres at X 38.05: 0.05 in it
    let along_z = cut(0.1, 1.5 - 0.08, flat, -4.5, false);
    let in_3d = cut(0.1, 1.5 - 0.08, flat, -4.5, true);
    assert!(along_z > 3.9, "along Z {along_z}");
    assert!((0.02..0.1).contains(&in_3d), "in 3D {in_3d}");
    // still said: 0.3 into the wall, and 0.3 into the floor away from the walls
    let wall = cut(0.1, 1.2, flat, -4.5, true);
    assert!((0.25..0.4).contains(&wall), "0.3 into the wall: {wall}");
    let floor = cut(0.1, 4.0, flat, -5.8, true);
    assert!((0.25..0.35).contains(&floor), "0.3 into the floor: {floor}");
    // and touching it, nothing
    let touch = cut(0.1, 1.5 - 1e-4, flat, -4.5, true);
    assert!(touch < 0.01, "touching: {touch}");
}
