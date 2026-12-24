//! (Review of C1, 2026-12-25) `coverage::check` refuses a part that is not a closed solid or whose
//! facets do not all face the same way. Every mesh of the examples and `tests/fixtures` is a part
//! it measures (cracks between facets, T-junctions and fins set on a hub let by) but one whose
//! pocket's walls face in, and so is every mesh of Mar's own projects (the `fixtures-local` folder
//! beside the checkout, or MARCAM_FIXTURES_LOCAL; skipped without it), impeller-13 among them.

use marcam::{coverage, Mesh};
use std::path::{Path, PathBuf};

use crate::common::root;

/// The .stl and .3mf files under `dir`, sorted.
fn meshes_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd {
        let p = e.unwrap().path();
        if p.is_dir() {
            meshes_in(&p, out);
        } else if p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("stl") || e.eq_ignore_ascii_case("3mf"))
        {
            out.push(p);
        }
    }
}

fn refused(name: &str, mesh: &Mesh) -> Option<String> {
    coverage::check(mesh, &coverage::Opts::default())
        .err()
        .map(|e| format!("{name}: {e}"))
}

#[test]
fn every_example_and_fixture_mesh_is_measured() {
    let mut files = Vec::new();
    for d in ["examples", "tests/fixtures"] {
        meshes_in(&root().join(d), &mut files);
    }
    files.sort();
    assert!(files.len() >= 70, "only {} meshes", files.len());
    // (its pocket's walls face into the block: the floor and the walls wound alike along their
    // edges)
    let turned = "rough_flats/pocket_block.stl";
    let mut bad = Vec::new();
    for f in &files {
        let e = refused(&f.display().to_string(), &Mesh::load(f).unwrap());
        if f.ends_with(turned) {
            let e = e.expect("pocket_block refused");
            assert!(e.contains("do not all face the same way"), "{e}");
        } else {
            bad.extend(e);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_mesh_of_mars_projects_is_measured() {
    let local = std::env::var("MARCAM_FIXTURES_LOCAL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root().join("../fixtures-local"));
    let Ok(dir) = std::fs::read_dir(&local) else {
        eprintln!("no {}: skipped", local.display());
        return;
    };
    let mut bundles: Vec<_> = dir
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "marcam"))
        .collect();
    bundles.sort();
    let tmp = std::env::temp_dir().join(format!("marcam-covmesh-{}", std::process::id()));
    let mut bad = Vec::new();
    let mut n = 0;
    for b in &bundles {
        let (_, files) = marcam::project_file::read_bundle(&std::fs::read(b).unwrap()).unwrap();
        for (name, bytes) in &files {
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".stl") || lower.ends_with(".3mf")) {
                continue;
            }
            std::fs::create_dir_all(&tmp).unwrap();
            let f = tmp.join(name.replace(['/', '\\'], "_"));
            std::fs::write(&f, bytes).unwrap();
            n += 1;
            bad.extend(refused(
                &format!("{} {name}", b.display()),
                &Mesh::load(&f).unwrap(),
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    eprintln!("{n} meshes in {} projects", bundles.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A closed cylinder 1000 mm long and 20 mm in radius along (1, 1, 1), 1024 sides (4,097
/// facets: one side facet split in two, a T-junction): its long side facets cross the open-mesh
/// check's grid on the slant. They are filed under the cells along them, not every cell of their
/// boxes (20 s and 3 GB when they were): the check takes well under a second (the test allows 5 s under load), lets the
/// T-junction by, and says so.
#[test]
fn the_open_mesh_check_of_a_long_slanted_cylinder_is_quick() {
    let s3 = 3f64.sqrt();
    let a = [1.0 / s3, 1.0 / s3, 1.0 / s3];
    let u = [
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
        0.0,
    ];
    // (v = a x u: u x v = a, the sides wound out)
    let v = [
        a[1] * u[2] - a[2] * u[1],
        a[2] * u[0] - a[0] * u[2],
        a[0] * u[1] - a[1] * u[0],
    ];
    let (n, len, r) = (1024, 1000.0, 20.0);
    let at = |i: usize, t: f64| {
        let th = 2.0 * std::f64::consts::PI * (i % n) as f64 / n as f64;
        [0, 1, 2].map(|k| t * a[k] + r * (th.cos() * u[k] + th.sin() * v[k]))
    };
    let (c0, c1) = ([0.0; 3], a.map(|x| x * len));
    let mut triangles = Vec::new();
    for i in 0..n {
        triangles.push([at(i, 0.0), at(i + 1, 0.0), at(i + 1, len)]);
        triangles.push([at(i, 0.0), at(i + 1, len), at(i, len)]);
        triangles.push([c1, at(i, len), at(i + 1, len)]);
        triangles.push([c0, at(i + 1, 0.0), at(i, 0.0)]);
    }
    // (the first facet's far edge split on its side only)
    let [p, q, w] = triangles[0];
    let m = [0, 1, 2].map(|k| 0.5 * (q[k] + w[k]));
    triangles[0] = [p, q, m];
    triangles.push([p, m, w]);
    assert_eq!(triangles.len(), 4097);
    let mesh = Mesh {
        triangles,
        faces: vec![],
    };
    let t = std::time::Instant::now();
    let notes = coverage::check_notes(&mesh, &coverage::Opts::default()).unwrap();
    let secs = t.elapsed().as_secs_f64();
    // (0.3 s alone; 5 s leaves room for the gate running every test at once, against 20 s before)
    assert!(secs < 5.0, "{secs:.2} s");
    // (its three open edges let by and said: the long one as a T-junction; the short ones
    // each lie within 0.1 mm of the 0.12 mm wide side facet beside them, so as covered)
    assert!(
        notes.len() == 2
            && notes[0].contains("2 open edges let by as covered")
            && notes[1].contains("1 open edges let by as cracks and T-junctions"),
        "{notes:?}"
    );
}
