//! A new rotary pocket starts from what the operations before it left (op test parts,
//! 2026-12-10): op_impeller's pocket after its roughing took as long as from the whole bar
//! (1 h 13 min), cutting the roughing's work again in the air. From what was left: minutes,
//! the same left on the part, no gouge.

use std::path::PathBuf;

fn op_tests() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests")
}

#[test]
fn a_new_rotary_pocket_starts_from_what_is_left() {
    let dir = op_tests();
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let setup = &p.setups[0];
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |id: &str| p.model_source_in(setup, id)?.load(&dir).ok();
    let d = p
        .op_defaults(
            "rotary_pocket",
            &setup.id,
            Some(2),
            &[],
            &libs,
            None,
            &meshes,
        )
        .unwrap();
    assert_eq!(d["rest"], serde_json::json!(true), "{d}");

    // its roughing, then its pocket from the bar (rest = false) and from what is left
    // (full-30, Windows: the project made again in the app, v6.2.5, its pocket has rest = true as
    // a new one does since v6.2.1, and "rest = false" was replaced in nothing: both timed the
    // same; the pocket's own line set either way)
    let out = text.find("[[setups.outputs]]").unwrap();
    let pocket = text.find("type = \"rotary_pocket\"").unwrap();
    let line = pocket + text[pocket..].find("\nrest = ").unwrap() + 1;
    let end = line + text[line..].find('\n').unwrap();
    assert!(end < out, "the pocket's rest line");
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let pocket_time = |rest: bool| {
        let t = format!("{}rest = {rest}{}", &text[..line], &text[end..out]);
        let t = format!(
            "{t}[[setups.outputs]]\nname = \"rp\"\ntitle = \"rough, pocket\"\noperations = [\"op1\", \"op2\"]\n"
        );
        let job = marcam::project::jobs_from_any_with(&t, &libs, &|src| src.load(&dir).ok())
            .unwrap()
            .remove(0)
            .1;
        let mesh = marcam::load_mesh(&job, &dir).unwrap();
        let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
        let g = marcam::gouge_check(&job, &tps, mesh.as_ref()).unwrap();
        assert!(g[0].max_depth < 0.01, "gouge {}", g[0].max_depth);
        // (machine safety) an NC export of the pocket without the roughing: refused when it starts
        // from what the roughing left, not when it takes the bar
        let alone = marcam::export::left_out(&tps, &|k| k == 1, &|_| false);
        assert_eq!(alone, if rest { vec![(1, vec![0])] } else { vec![] });
        let pt = marcam::estimate::estimate_toolpath(&tps[0], &profile);
        pt.ops.iter().find(|o| o.1 == "rotary_pocket").unwrap().2
    };
    let (whole, left) = (pocket_time(false), pocket_time(true));
    assert!(
        left < 0.2 * whole,
        "from what is left {left} s, from the bar {whole} s"
    );
}
