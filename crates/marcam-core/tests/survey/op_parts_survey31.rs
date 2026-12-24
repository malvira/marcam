//! (survey item 31: workholding check and automatic tabs) on the op test part `op_block`: its
//! cut-out (a contour right through, 10.7 deep, round the 50 x 38 outline with corners r 3) with
//! its 4 tabs placed evenly (as before: each lands on one of the outline's corners) and with
//! `tab_place = "auto"` (moved clear of them). Both plan clean and the jaw check finds the part
//! held. The cut stops short of the stock's bottom, so with no tabs it is held too; cut right
//! through (15.7 deep) with no tabs the check says the part is cut free, with tabs it does not.

use crate::op_parts;

use marcam::{Move, Toolpath};
use serde_json::{json, Value};

/// The tabs of the last level (where the tool rises off the bottom, 10.7 deep, onto the tabs'
/// top, 1 mm up): how far each one's middle is from the nearest of the outline's corners.
fn tabs_from_corners(tps: &[Toolpath]) -> Vec<f64> {
    let moves: Vec<[f64; 3]> = tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter_map(|m| match *m {
            Move::Line3 { x, y, z, .. } => Some([x, y, z]),
            _ => None,
        })
        .collect();
    let last = moves
        .iter()
        .rposition(|p| p[2] > -10.7 + 0.5)
        .and_then(|k| moves[..k].iter().rposition(|p| (p[2] + 10.7).abs() < 1e-6))
        .expect("the last level");
    let start = moves[..last]
        .iter()
        .rposition(|p| (p[2] + 10.7).abs() > 1e-6 && (p[2] + 9.7).abs() > 1e-6)
        .unwrap_or(0);
    let mut out = Vec::new();
    let mut run: Vec<[f64; 3]> = Vec::new();
    for p in &moves[start..] {
        if (p[2] + 9.7).abs() < 1e-6 {
            run.push(*p);
        } else if !run.is_empty() {
            let (a, b) = (run[0], run[run.len() - 1]);
            let (x, y) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
            out.push(
                [[5.0, 5.0], [55.0, 5.0], [55.0, 43.0], [5.0, 43.0]]
                    .iter()
                    .map(|c| (c[0] - x).hypot(c[1] - y))
                    .fold(f64::INFINITY, f64::min),
            );
            run.clear();
        }
    }
    out
}

/// The jaw check's warnings for the setup [`op_parts::only`] chose.
fn jaws(p: &Value, tps: &[Toolpath]) -> Vec<String> {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    marcam::jaw_check(job, tps)
        .into_iter()
        .map(|(_, w)| w)
        .collect()
}

#[test]
fn op_block_tabs_and_the_jaws() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op17");
    let mut got = Vec::new();
    for (place, tabs, depth) in [
        ("even", 4, 10.7),
        ("auto", 4, 10.7),
        ("even", 0, 10.7),
        ("even", 0, 15.7),
        ("auto", 4, 15.7),
    ] {
        let mut o = own.clone();
        o["depth"] = json!(depth);
        o["id"] = json!("survey31");
        o["tabs"] = json!(tabs);
        o["tab_place"] = json!(place);
        let q = op_parts::only(&p, "setup1", &[], &[o]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, place, 0.01);
        let d = if tabs > 0 && depth < 11.0 {
            tabs_from_corners(&r.tps)
        } else {
            Vec::new()
        };
        let w = jaws(&q, &r.tps);
        eprintln!(
            "{tabs} tabs {place}, {depth} deep: {} lines, {:.0} s, tabs from the corners {d:.1?}; jaws {w:?}",
            r.lines, r.secs
        );
        got.push((d, w));
    }
    let free = |w: &[String]| w.iter().any(|w| w.contains("free of what the jaws hold"));
    let (even, auto) = (&got[0], &got[1]);
    // as the part has it the cut stops 4.8 mm short of the stock's bottom: held, tabs or none;
    // right through, it is loose without tabs (its whole outline's area) and held with them
    assert!(
        !free(&even.1) && !free(&auto.1) && !free(&got[2].1) && !free(&got[4].1),
        "{got:?}"
    );
    assert!(
        got[3]
            .1
            .iter()
            .any(|w| w.contains("free of what the jaws hold") && w.contains("1892 mm2")),
        "{got:?}"
    );
    assert_eq!((even.0.len(), auto.0.len()), (4, 4), "{got:?}");
    // evenly: each on a corner's round; auto: each clear of it (a tab's half length and the
    // tool's radius past where the round starts, 3 mm along from the corner)
    assert!(even.0.iter().all(|&d| d < 4.0), "{got:?}");
    // (8.1 mm on 12-12: a change of more than a fifth is looked at)
    assert!(auto.0.iter().all(|&d| (6.5..9.7).contains(&d)), "{got:?}");
}
