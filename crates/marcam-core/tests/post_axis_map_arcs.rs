//! A machine whose words are not plain X Y Z A (here X reversed, Z named W): the post writes no
//! arc in X-Z (its I and K were unsigned and G2/G3 not mirrored, so the arc was another circle),
//! and the unwind at the end names the machine's own axes (it wrote a literal `G0 Z` and
//! `G92 A0`). On a plain machine both are written as before.

use marcam::machine::Machine;
use marcam::{post, Toolpath};
use serde_json::json;

/// Rotary cuts on a circle in X-Z at one A (the operation asks for arcs), ending wound past a
/// turn, so the post writes the unwind.
fn tp() -> Toolpath {
    let cut = |x: f64, r: f64, a: f64| json!({"move": "cut", "x": x, "r": r, "a": a, "feed": 300.0, "plunge_cap": 300.0});
    let mut moves = vec![
        json!({"move": "operation", "id": 1, "kind": "rotary_finish", "arcs": 0.01}),
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid", "x": 0.0, "r": 20.0, "a": 0.0}),
        cut(0.0, 10.0, 0.0),
    ];
    // a bead: a half circle of radius 4 about (4, 10) in (X, radius), rising then falling
    for k in 1..=24 {
        let t = std::f64::consts::PI * (1.0 - k as f64 / 24.0);
        moves.push(cut(4.0 + 4.0 * t.cos(), 10.0 + 4.0 * t.sin(), 0.0));
    }
    moves.push(json!({"move": "rapid", "r": 20.0}));
    moves.push(json!({"move": "rapid", "a": 720.0}));
    serde_json::from_value(json!({
        "name": "t", "title": "t", "tool": [1, "ball"], "notes": [], "reset_a": true,
        "safe_r": 20.0, "moves": moves
    }))
    .expect("toolpath")
}

/// The program's lines without its comments (a comment may say "Z" or "A").
fn code(nc: &str) -> Vec<String> {
    nc.lines()
        .map(|l| l.split('(').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn a_plain_machine_writes_the_arc_and_the_unwind_as_before() {
    let nc = post(&tp(), &Machine::makera_z1());
    let code = code(&nc);
    assert!(code.iter().any(|l| l.starts_with("G18 G")), "{nc}");
    let n = code.iter().rposition(|l| l == "G92 A0").expect("unwind");
    assert_eq!(code[n - 1], "G0 A720.000", "{nc}");
    assert!(code[..n].iter().any(|l| l == "G0 Z20.000"), "{nc}");
}

#[test]
fn a_mapped_machine_gets_no_xz_arc_and_its_own_letters_in_the_unwind() {
    let mut m = Machine::makera_z1();
    m.axes.signs[0] = -1.0;
    m.axes.letters[2] = "W".into();
    m.axes.letters[3] = "B".into();
    // (the profile's own templates are the machine's: not what is tested here)
    m.preamble.clear();
    m.postamble.clear();
    m.reset_rotary = Some("G92 B0".into());
    m.tool_change = "T{tool} M6".into();
    let nc = post(&tp(), &m);
    let code = code(&nc);
    assert!(
        !code
            .iter()
            .any(|l| l.contains("G18") || l.starts_with("G2 ") || l.starts_with("G3 ")),
        "an X-Z arc on a mapped machine:\n{nc}"
    );
    for l in &code {
        for w in l.split_whitespace() {
            assert!(
                !(w.starts_with('Z') || w.starts_with('A')),
                "a literal {w} in {l:?}:\n{nc}"
            );
        }
    }
    // the bead is cut all the same, as straight moves, X reversed
    assert!(
        code.iter().any(|l| l.starts_with("G1 X-4.000 W14.000")),
        "{nc}"
    );
    // and the unwind is there, in the machine's words
    let n = code.iter().rposition(|l| l == "G92 B0").expect("unwind");
    assert_eq!(code[n - 1], "G0 B720.000", "{nc}");
}
