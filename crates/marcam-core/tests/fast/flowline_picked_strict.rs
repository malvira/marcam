//! A rotary flowline finishing restricted to picked faces stays on them (2026-12-17): with the
//! impeller's hub picked, the un-fixed flowline rolled over the picks' edge and down the side
//! beyond it (101 off-pick poses of 6916 on op_impeller; 9 with both sides). It now keeps its
//! sides clear and the picked-faces check finds nothing off the picks. A pass beside a blade's root
//! is held off the wall (not dropped): the on-part floors below are what the dropped version
//! (6304, 5151 poses) falls short of.

use std::path::PathBuf;

/// The op_impeller fixture as project text, with the directory the mesh source loads from.
fn bundle() -> (String, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    (text, dir)
}

/// The hub face pick on that fixture (its face region's id, stable across re-meshes).
const HUB: &str = "f5e43e8a0";

/// Plan op3 (the rotary flowline) alone, with its `extra` parameter lines (the pick, and more)
/// after its type line, and run the picked-faces check on its program.
///
/// Returns the check's (off-pick poses, on-part poses); asserts no gouge into an unpicked face.
fn checked(extra: &str) -> (usize, usize) {
    let (text, dir) = bundle();
    checked_in(&text, &dir, extra)
}

/// The fixture with its mesh wound inside out (every facet's corners swapped, its normal
/// reversed), in a directory of its own.
fn inverted() -> (String, PathBuf) {
    inverted_where("inverted", |_| true)
}

/// The fixture with the facets `flip` picks (by their corners' X) wound the other way.
fn inverted_where(tag: &str, flip: impl Fn([f32; 3]) -> bool) -> (String, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, files) = marcam::project_file::read_bundle(&bytes).unwrap();
    let out = std::env::temp_dir().join(format!("marcam_flowline_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    for (name, mut b) in files {
        if name.ends_with(".stl") {
            // (binary STL: 80-byte header, a count, then 50 bytes a facet: normal, 3 corners, 2)
            let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
            assert_eq!(b.len(), 84 + 50 * n, "a binary STL");
            for f in 0..n {
                let at = 84 + 50 * f;
                let v: Vec<u8> = b[at..at + 48].to_vec();
                let c =
                    |k: usize| f32::from_le_bytes(v[12 + 4 * k..16 + 4 * k].try_into().unwrap());
                if !flip([c(0), c(3), c(6)]) {
                    continue;
                }
                for k in 0..12 {
                    // normal (0..12), corners 1 (12..24), 2 (24..36), 3 (36..48)
                    let src = match k / 3 {
                        0 => 0,
                        1 => 1,
                        2 => 3,
                        _ => 2,
                    };
                    let flip = k < 3;
                    let w: [u8; 4] = v[src * 12 + (k % 3) * 4..src * 12 + (k % 3) * 4 + 4]
                        .try_into()
                        .unwrap();
                    let w = if flip {
                        (-f32::from_le_bytes(w)).to_le_bytes()
                    } else {
                        w
                    };
                    b[at + k * 4..at + k * 4 + 4].copy_from_slice(&w);
                }
            }
        }
        std::fs::write(out.join(name), b).unwrap();
    }
    (text, out)
}

fn checked_in(text: &str, dir: &std::path::Path, extra: &str) -> (usize, usize) {
    let at = text.find("type = \"rotary_flowline\"").unwrap();
    let (head, tail) = text.split_at(at);
    let tail = tail.replacen(
        "type = \"rotary_flowline\"",
        &format!("type = \"rotary_flowline\"\n{extra}"),
        1,
    );
    let text = format!("{head}{tail}");
    let out = text.find("[[setups.outputs]]").unwrap();
    let text = format!(
        "{}[[setups.outputs]]\nname = \"flowline\"\ntitle = \"Flowline\"\noperations = [\"op3\"]\n",
        &text[..out]
    );
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, dir)
        .unwrap()
        .expect("the impeller's mesh");
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let rows = marcam::pick_check::pick_check(&job, &tps, &mesh, 0.2);
    // one row, for op3: only operations with picked faces get one, so its absence means the
    // pick never landed in the job
    let row = rows
        .iter()
        .find(|r| r.kind == "rotary_flowline")
        .expect("the flowline is checked (it has picked faces)");
    assert!(
        row.gouge == 0.0,
        "the flowline gouged an unpicked face by {} mm",
        row.gouge
    );
    (row.off, row.on_part)
}

#[test]
fn a_flowline_on_picked_faces_keeps_them() {
    let (off, on_part) = checked(&format!("faces = [\"{HUB}\"]"));
    assert!(
        off == 0 && on_part >= 6600,
        "the flowline left the picked hub, or dropped its last pass beside the blades: {off} off-pick poses of {on_part} on-part"
    );
}

#[test]
fn a_flowline_on_picked_faces_both_sides_keeps_them() {
    let (off, on_part) = checked(&format!("faces = [\"{HUB}\"]\nsides = \"both\""));
    assert!(
        off == 0 && on_part >= 5400,
        "the flowline left the picked hub, or dropped its last pass beside the blades, both sides: {off} off-pick poses of {on_part} on-part"
    );
}

/// A blade's side (the face region whose meeting with the blade's top is a convex edge).
const BLADE_SIDE: &str = "fbc280361";

#[test]
fn a_flowline_on_a_picked_blade_side_keeps_it() {
    let (off, on_part) = checked(&format!("faces = [\"{BLADE_SIDE}\"]\nsides = \"both\""));
    assert!(
        off == 0 && on_part >= 610,
        "the flowline left the picked blade sides: {off} off-pick poses of {on_part} on-part"
    );
}

/// A mesh wound inside out reads as the same part: the picks still hold, hub over the axis and
/// with both blade sides (the walls' sides read by the part's winding, not the file's).
#[test]
fn an_inside_out_mesh_keeps_the_picks_too() {
    let (text, dir) = inverted();
    for (extra, floor) in [
        (format!("faces = [\"{HUB}\"]"), 6600),
        (format!("faces = [\"{HUB}\"]\nsides = \"both\""), 5400),
    ] {
        let (off, on_part) = checked_in(&text, &dir, &extra);
        assert!(
            off == 0 && on_part >= floor,
            "inside out, {extra:?}: {off} off-pick poses, {on_part} on-part"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A mesh wound both ways (the blades' end faces at X -2, beside the picked hub, reversed)
/// still plans the picked hub and stays on it. (A guard, not a reproduction: the 2026-12-18
/// review's case, a reversed wall whose shared edge with the picks is the ball's nearest point,
/// let through as a convex edge, is shut by trusting no normal on such a mesh.)
#[test]
fn a_mesh_wound_both_ways_keeps_the_picks() {
    let (text, dir) = inverted_where("mixed", |x| x.iter().all(|x| (x + 2.0).abs() < 1e-3));
    let (off, _) = checked_in(&text, &dir, &format!("faces = [\"{HUB}\"]"));
    assert!(off == 0, "wound both ways: {off} off-pick poses");
    let _ = std::fs::remove_dir_all(dir);
}
