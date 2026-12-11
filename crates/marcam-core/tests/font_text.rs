//! Text in a TrueType font (survey item 44): `engrave::font_text` turns a line of text in a
//! font file into closed outlines for a V-carve. marcam's own font has capitals (lower case drawn
//! as them), digits and a few signs; a font has every letter it draws. On `tests/fixtures/font_text` (a plaque,
//! `plaque.scad`) the before setup V-carves "MARCAM 4-AXIS" in marcam's own font, the after
//! setup "Marcam 4-axis" from DejaVu Sans's outlines (pasted as paths: the font file is not in
//! the project). The tests that read the font skip where it is not installed.

use marcam::engrave::{font_text, text_paths};
use std::path::PathBuf;

fn dejavu() -> Option<Vec<u8>> {
    [
        std::env::var("MARCAM_TEST_FONT").unwrap_or_default(),
        "C:/Windows/Fonts/DejaVuSans.ttf".into(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(),
        "/usr/share/fonts/TTF/DejaVuSans.ttf".into(),
    ]
    .iter()
    .filter(|p| !p.is_empty())
    .find_map(|p| std::fs::read(p).ok())
}

fn bundle() -> (String, PathBuf) {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/font_text");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("font_text_before_after.marcam")).unwrap(),
    )
    .unwrap();
    (text, d)
}

#[test]
fn a_fonts_letters_as_outlines() {
    // marcam's own font draws lower case as capitals, and has no "&"
    assert_eq!(
        text_paths("m", 6.0, [0.0; 2], 0.0).unwrap(),
        text_paths("M", 6.0, [0.0; 2], 0.0).unwrap()
    );
    assert!(text_paths("A & B", 6.0, [0.0; 2], 0.0).is_err());
    let Some(font) = dejavu() else {
        eprintln!("DejaVu Sans is not installed: skipped");
        return;
    };
    let paths = font_text(&font, "Marcam 4-axis", 6.0, [4.0, 7.0], 0.0, 0.01).unwrap();
    // M a(2) r c a(2) m 4(2) - a(2) x i(2) s: 17 contours, each closed
    assert_eq!(paths.len(), 17);
    assert!(paths.iter().all(|p| p.len() > 3 && p.first() == p.last()));
    // the M: on the baseline, 6 mm high (the cap height)
    let ys: Vec<f64> = paths[0].iter().map(|q| q[1]).collect();
    let lo = ys.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (lo - 7.0).abs() < 1e-6 && (hi - 13.0).abs() < 0.01,
        "{lo} {hi}"
    );
    // turned 90 degrees: X and Y swap about the start
    let turned = font_text(&font, "M", 6.0, [0.0, 0.0], 90.0, 0.01).unwrap();
    let flat = font_text(&font, "M", 6.0, [0.0, 0.0], 0.0, 0.01).unwrap();
    for (a, b) in turned[0].iter().zip(&flat[0]) {
        assert!((a[0] + b[1]).abs() < 1e-9 && (a[1] - b[0]).abs() < 1e-9);
    }
    assert!(font_text(b"not a font", "M", 6.0, [0.0; 2], 0.0, 0.01).is_err());
    // the after setup's paths are these (to 3 decimals)
    let (text, _) = bundle();
    let v: serde_json::Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    let got: Vec<Vec<[f64; 2]>> =
        serde_json::from_value(v["setups"][1]["operations"][0]["paths"].clone()).unwrap();
    assert_eq!(got.len(), paths.len());
    for (g, p) in got.iter().zip(&paths) {
        assert_eq!(g.len(), p.len());
        for (a, b) in g.iter().zip(p) {
            assert!((a[0] - b[0]).abs() < 6e-4 && (a[1] - b[1]).abs() < 6e-4);
        }
    }
}

#[test]
fn both_plaques_plan_clean() {
    let (text, d) = bundle();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::Mesh::load(&d.join("plaque.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for (id, job) in &jobs {
        let tp = marcam::plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
        let nc = marcam::post(&tp, &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post));
        assert!(
            issues.is_empty(),
            "{id}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let cuts = tp
            .moves
            .iter()
            .filter(|m| matches!(m, marcam::toolpath::Move::Line3 { .. }))
            .count();
        assert!(cuts > 1000, "{id}: {cuts}");
    }
}
