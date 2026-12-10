//! Stock and setup suggestions (survey item 35): the suggest fixture (a 50 x 30 x 12 block with a
//! top pocket, a bottom recess and a hole along X, drawn on its side and turned 30 degrees)
//! gets the smallest stock laid flat, and setups from the top, the bottom and along the hole.

use marcam::mesh::Mesh;
use marcam::suggest::{suggest_setups, suggest_stock};
use std::path::PathBuf;

fn part() -> Mesh {
    let p =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/suggest/suggest.stl");
    Mesh::load(&p).unwrap()
}

fn turned(m: &Mesh, r: [f64; 3]) -> Mesh {
    let rm = marcam::carry_mesh::rotation(r);
    Mesh {
        triangles: m
            .triangles
            .iter()
            .map(|t| [0, 1, 2].map(|k| marcam::carry_mesh::apply(rm, t[k])))
            .collect(),
        faces: Vec::new(),
    }
}

#[test]
fn the_smallest_stock_lays_the_part_flat() {
    let m = part();
    let (lo, hi) = m.bounds().unwrap();
    let as_drawn = (hi[0] - lo[0] + 4.0) * (hi[1] - lo[1] + 4.0) * (hi[2] - lo[2] + 2.0);
    let s = suggest_stock(&m, 2.0).unwrap();
    eprintln!("as drawn {as_drawn:.0} mm3 -> {:?}", s);
    let mut part = s.part;
    part.sort_by(|a, b| a.total_cmp(b));
    assert!(
        (part[0] - 12.0).abs() < 0.05
            && (part[1] - 30.0).abs() < 0.05
            && (part[2] - 50.0).abs() < 0.05,
        "{part:?}"
    );
    assert_eq!(s.size, [55.0, 35.0, 15.0]);
    assert!(s.size[0] * s.size[1] * s.size[2] < 0.5 * as_drawn);
}

#[test]
fn setups_from_the_top_the_bottom_and_along_the_hole_reach_it_all() {
    let m = part();
    let s = suggest_stock(&m, 2.0).unwrap();
    let flat = turned(&m, s.rotate);
    let r = suggest_setups(&flat, 0.0);
    eprintln!("{r:?}");
    let from: Vec<&str> = r.setups.iter().map(|s| s.from.as_str()).collect();
    assert!(from.len() >= 2 && from.len() <= 4, "{from:?}");
    assert!(
        from[..2].contains(&"+Z") && from[..2].contains(&"-Z"),
        "{from:?}"
    );
    assert!(
        from.iter().any(|f| f.ends_with('X')),
        "the hole along X: {from:?}"
    );
    assert!(r.unreached < 0.01, "{}", r.unreached);
    // a short reach (4 mm): the hole's middle and the pocket's floor sides out of reach
    let short = suggest_setups(&flat, 4.0);
    assert!(short.unreached > r.unreached + 0.01, "{short:?}");
}
