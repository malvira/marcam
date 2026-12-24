//! (survey item 35: stock and setup suggestions, `suggest::suggest_stock` / `suggest_setups`) on
//! the op test part `op_block`. Not a toolpath: the suggestion for the part as drawn (flat) and
//! for the same part stood on its side and turned 30 degrees, against the project's own block.

use crate::op_parts;

use marcam::mesh::Mesh;
use marcam::suggest::{suggest_setups, suggest_stock};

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
fn op_block_stock_and_setups() {
    let m = Mesh::load(&op_parts::dir().join("op_block.stl")).unwrap();
    let flat = suggest_stock(&m, 2.0).unwrap();
    let stood = turned(&m, [-90.0, 0.0, 30.0]);
    let (lo, hi) = stood.bounds().unwrap();
    let box_stood = (0..3).map(|k| hi[k] - lo[k]).collect::<Vec<_>>();
    let from_stood = suggest_stock(&stood, 2.0).unwrap();
    eprintln!("as drawn: {flat:?}\nstood and turned (box {box_stood:?}): {from_stood:?}");
    let laid = turned(&m, flat.rotate);
    let s = suggest_setups(&laid, 0.0);
    eprintln!("setups: {s:?}");
    let laid2 = turned(&stood, from_stood.rotate);
    let s2 = suggest_setups(&laid2, 0.0);
    eprintln!("setups, from stood: {s2:?}");
    // (12-12: the part 50 x 38 x 10 either way, a 55 x 45 x 12 block; from +Z 71.7% of the
    // part reached, with -Z all of it; the project's own block is 60 x 48 x 15, larger for its
    // cut-out tool and the vise's jaws)
    for st in [&flat, &from_stood] {
        let mut part = st.part;
        part.sort_by(|a, b| a.total_cmp(b));
        assert!(
            (part[0] - 10.0).abs() < 0.05
                && (part[1] - 38.0).abs() < 0.05
                && (part[2] - 50.0).abs() < 0.05,
            "{part:?}"
        );
        assert_eq!(st.size, [55.0, 45.0, 12.0]);
    }
    // stood on its side the box was 48 x 34 x 38: laid flat again
    assert!(box_stood[2] > 30.0);
    assert_eq!(flat.rotate, [0.0, 0.0, 0.0]);
    for r in [&s, &s2] {
        let from: Vec<&str> = r.setups.iter().map(|x| x.from.as_str()).collect();
        assert_eq!(from, ["+Z", "-Z"]);
        assert!((0.57..0.86).contains(&r.setups[0].covered), "{r:?}");
        assert!(r.setups[1].covered > 0.999 && r.unreached < 1e-6, "{r:?}");
    }
}
