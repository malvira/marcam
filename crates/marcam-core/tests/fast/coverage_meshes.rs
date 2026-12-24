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
