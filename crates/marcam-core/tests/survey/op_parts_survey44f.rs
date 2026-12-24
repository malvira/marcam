//! (survey item 44: text in a TrueType font) on the op test part `op_block`: its V-carve's text
//! replaced by "Ok" in DejaVu Sans (`engrave::font_text`, pasted as the operation's paths, as the
//! app's `fontPaths` gives them), after the facing. Plans clean, and the font's letters are its
//! own: lower case and the O's counter. Skips where DejaVu Sans is not installed.

use crate::op_parts;

use serde_json::json;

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

#[test]
fn op_block_v_carves_a_fonts_text() {
    let Some(font) = dejavu() else {
        eprintln!("DejaVu Sans is not installed: skipped");
        return;
    };
    let paths = marcam::engrave::font_text(&font, "Ok", 3.5, [28.0, 22.5], 0.0, 0.01).unwrap();
    // O (outside and its counter), k: three closed outlines
    assert_eq!(paths.len(), 3);
    let p = op_parts::project("op_block");
    let mut v = op_parts::op(&p, "setup1", "op16");
    v["id"] = json!("survey44f");
    v.as_object_mut().unwrap().remove("text");
    v["paths"] = json!(paths);
    let own = op_parts::run(&op_parts::only(&p, "setup1", &["op1", "op16"], &[]));
    let font = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[v]));
    eprintln!(
        "own font OK: {} lines, {:.0} s; DejaVu Ok: {} lines, {:.0} s, deepest {:.4}",
        own.lines, own.secs, font.lines, font.secs, font.gouge
    );
    op_parts::assert_clean(&font, "the font's V-carve", 0.05);
    // (2,410 lines on 12-13, the app's own font 2,544: a change of more than a fifth is looked
    // at. 5,984 on 12-12, before main's facing crossed the flat's holes in one pass, v6.2)
    assert!((1930..2900).contains(&font.lines), "{} lines", font.lines);
    // the V-carve itself is there: more than the facing alone
    let face = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[]));
    assert!(
        font.lines > face.lines + 200,
        "{} against {}",
        font.lines,
        face.lines
    );
}
