//! Material left beside a wall that runs out nearly along the ray from the axis (2026-12-12):
//! the simulation measured it along the ray, many times what is on the wall (26f's ruled blades
//! read 1.67 mm where 0.16 was left; op_impeller 3.18 where left3d found 0.62).

use marcam::job::Profile;
use marcam::sim::{deviation, Grid, Part, RadialMap};
use marcam::Mesh;

/// A box `y` and `z` either side of the X axis over X -20..0, as a closed mesh, faces out.
fn fin(y: f64, z0: f64, z1: f64) -> Mesh {
    let (x0, x1) = (-20.0, 0.0);
    let c = |i: usize| -> [f64; 3] {
        [
            if i & 1 == 0 { x0 } else { x1 },
            if i & 2 == 0 { -y } else { y },
            if i & 4 == 0 { z0 } else { z1 },
        ]
    };
    // (each face's corners round its outward normal)
    let quads = [
        [0, 2, 3, 1], // z0
        [4, 5, 7, 6], // z1
        [0, 1, 5, 4], // -y
        [2, 6, 7, 3], // +y
        [0, 4, 6, 2], // x0
        [1, 3, 7, 5], // x1
    ];
    let mut m = Mesh::default();
    for q in quads {
        m.triangles.push([c(q[0]), c(q[1]), c(q[2])]);
        m.triangles.push([c(q[0]), c(q[2]), c(q[3])]);
    }
    m
}

/// A hub of radius 5 over X -20..0 with a fin `half` thick either side of the Y=0 plane out to
/// radius 15 (on +Z).
fn finned(half: f64) -> Mesh {
    let hub = Mesh::revolve(
        &Profile {
            points: vec![[0.0, 0.0], [0.0, 5.0], [-20.0, 5.0], [-20.0, 0.0]],
            beyond_front: None,
        },
        360,
    );
    // (wound out, as the fin)
    let volume: f64 = hub
        .triangles
        .iter()
        .map(|[a, b, c]| {
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    let mut m = fin(half, 4.0, 15.0);
    m.triangles
        .extend(
            hub.triangles
                .into_iter()
                .map(|[a, b, c]| if volume < 0.0 { [a, c, b] } else { [a, b, c] }),
        );
    m
}

#[test]
fn material_on_a_wall_along_the_ray_is_measured_off_the_wall() {
    let grid = Grid::new(-20.0, 0.0, 0.1, 720);
    let part = Part::from_mesh(grid, &finned(1.5));
    // the stock: the fin 0.1 mm thicker each side, all else finished
    let stock = RadialMap::from_mesh(grid, &finned(1.6));
    let d = deviation(&stock, &part, -19.0, -1.0, 0.02);
    // (along the ray beside the fin's face, at radius r its 0.1 mm reads about 0.1 r / 1.5 more:
    // 1 mm at radius 15)
    let radial = (0..grid.nx)
        .flat_map(|i| (0..grid.na).map(move |j| (i, j)))
        .filter(|&(i, _)| (-19.0..=-1.0).contains(&grid.x(i)) && part.hi.at(i, 0) > 0.0)
        .map(|(i, j)| stock.at(i, j) - part.hi.at(i, j))
        .fold(0.0, f64::max);
    assert!(radial > 0.5, "along the ray {radial}");
    assert!(
        d.max_left > 0.09 && d.max_left < 0.12,
        "most left {} (along the ray {radial})",
        d.max_left
    );
}
