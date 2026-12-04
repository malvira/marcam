//! The finish test: the project the wizard makes (faced, roughed, every dome with its own
//! scallop and feed) plans clean, without a gouge or a rapid through the stock; the profile its
//! grades give, kept with the tool for the material, is what adaptive finishing then uses.

use marcam::finish_profile::{DomeGrades, FinishProfile};
use marcam::finish_test::{FinishTestProject, FinishTestWizard, Plate};
use marcam::job::{Job, Operation};
use marcam::profiles::{builtin_libraries, builtin_machine, ToolLibrary};
use marcam::strategy::adaptive_finish::target_scallop;
use marcam::{limits_for, plan_with_mesh, post, verify_gcode, Move, Toolpath};
use serde_json::{json, Value};

const BALL: &str = "ball-metal-3.175x10";
const MACHINE: &str = "makera-z1-4axis";

fn wizard() -> FinishTestWizard {
    serde_json::from_value(json!({
        "ball": {"library": "my-tools", "tool": BALL},
        "flat": {"library": "my-tools", "tool": "spiral-o-metal-3.175x12"},
        "material": "Aluminium", "rpm": 12000, "feed": 400.0, "machine": MACHINE,
    }))
    .unwrap()
}

/// The person's own library: the starter tools, the ball's finish profiles `with` it.
fn libraries(with: Vec<FinishProfile>) -> Vec<ToolLibrary> {
    let mut l = builtin_libraries().remove(0);
    l.id = "my-tools".into();
    l.tools.iter_mut().find(|t| t.id == BALL).unwrap().finish = with;
    // (as the browser keeps it: through JSON, checked)
    vec![ToolLibrary::from_json(&serde_json::to_string(&l).unwrap()).unwrap()]
}

fn made() -> FinishTestProject {
    wizard()
        .run(&libraries(vec![]), builtin_machine(MACHINE).as_ref())
        .unwrap()
}

fn job(p: &Value, libs: &[ToolLibrary], mesh: &marcam::Mesh) -> Job {
    let bytes = mesh.to_stl();
    let mut jobs =
        marcam::project::jobs_from_any_with(&p.to_string(), libs, &|s| s.mesh(&bytes).ok())
            .unwrap();
    jobs.remove(0).1
}

#[test]
fn the_wizards_project_faces_roughs_and_cuts_every_dome_its_own_way() {
    let t = made();
    assert!(t.notes.is_empty(), "{:?}", t.notes);
    // through its file's text and back, the layout with it
    let text = serde_json::to_string(&t.project).unwrap();
    let (back, _) = marcam::project::Project::from_json_any(&text).unwrap();
    assert_eq!(back.finish_test, t.project.finish_test);
    let toml = marcam::project_file::project_to_toml(&back).unwrap();
    let (back, _) = marcam::project::Project::from_json_any(&toml).unwrap();
    assert_eq!(back.finish_test, t.project.finish_test);
    let s = &t.project.setups[0];
    // (its work zero the block's top lower left corner, as a new vise setup's)
    assert_eq!(
        s.post.as_ref().and_then(|p| p.zero.clone()),
        Some(marcam::work_zero::WorkZero::vise_default())
    );
    let kinds: Vec<_> = s
        .operations
        .iter()
        .map(|o| marcam::ops::kind_of(&o.op))
        .collect();
    assert_eq!(kinds[..2], ["face", "rough3d"]);
    assert_eq!(kinds.len(), 10);
    // a column of domes for each scallop, a row for each feed, the first by the mark; the
    // dishes the same, to the right of them
    let g = Plate::default();
    for (k, o) in s.operations[2..].iter().enumerate() {
        let Operation::AdaptiveFinish(r) = &o.op else {
            panic!("{o:?}")
        };
        let (dish, c, row) = (k >= 4, k % 2, k % 4 / 2);
        // (adaptive finishing as it comes, but for the scallop and the feed)
        let scallop = [0.004, 0.01][c];
        assert!((target_scallop(r.finish) - scallop).abs() < 1e-9);
        assert_eq!(r.feed, [400.0, 520.0][row]);
        assert!(r.no_profile);
        assert_eq!(
            (
                r.slope_shallow,
                r.slope_steep,
                r.overlap,
                r.finish_depth,
                r.smoothing
            ),
            (35.0, 55.0, 0.3, 0.0, None)
        );
        let m = g.dome(dish, c, row);
        assert_eq!(m[0] > 0.0, dish);
        assert!((0.5 * (r.x_range[0] + r.x_range[1]) - m[0]).abs() < 1e-9);
        assert!((0.5 * (r.y_range[0] + r.y_range[1]) - m[1]).abs() < 1e-9);
        assert_eq!(
            o.name,
            format!(
                "{} {},{}: {} mm, {:.0}%",
                if dish { "Dish" } else { "Dome" },
                c + 1,
                row + 1,
                scallop,
                r.feed / 4.0
            )
        );
    }
    let j = job(&json!(t.project), &libraries(vec![]), &t.mesh);
    let tps = plan_with_mesh(&j, Some(&t.mesh)).unwrap();
    assert_eq!(tps.len(), 2);
    let gouge = marcam::gouge_check(&j, &tps, Some(&t.mesh)).unwrap();
    assert!(gouge.iter().all(|r| r.max_depth < 0.01), "{gouge:?}");
    let profile = builtin_machine(MACHINE).unwrap();
    let cutters = |n: u32| j.tool(n).and_then(|d| marcam::cutter_for(n, d.shape).ok());
    let mut hm = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.15);
    for tp in &tps {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.first().map(|i| i.to_string())
        );
        let hits = hm.cut(tp, &cutters, 0.1);
        assert!(hits.is_empty(), "{} rapids through stock", hits.len());
        eprintln!(
            "{}: {:.0} min",
            tp.name,
            marcam::estimate::estimate_toolpath(tp, &profile)
                .estimate
                .total_s
                / 60.0
        );
    }
    let limits = marcam::profiles::check_limits(&j, &tps, &profile);
    assert!(limits.iter().all(|l| l.severity != "error"), "{limits:?}");
    // the mark is in the block: cut down to within the roughing's leave, the corner across not
    let at = |x: f64, y: f64| hm.at(x, y);
    assert!(at(-44.5, -23.5) < -0.7, "{}", at(-44.5, -23.5));
    assert!(at(44.5, 23.5).abs() < 0.01, "{}", at(44.5, 23.5));
    // what the roughing left for the ball: nowhere more than half of it
    let mut rough = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.15);
    rough.cut(&tps[0], &cutters, 0.1);
    let mut most = 0.0f64;
    for k in 0..rough.nx * rough.ny {
        let (i, q) = (k % rough.nx, k / rough.nx);
        let (x, y) = rough.centre(i, q);
        // (over the domes, the dishes and the floor between them: not up the pockets' walls)
        let cell = (0..8).any(|c| {
            let m = g.dome(c >= 4, c % 2, c % 4 / 2);
            (x - m[0]).abs() < 7.0 && (y - m[1]).abs() < 7.0
        });
        // (measured up: where the surface is no steeper than 45 degrees)
        let flat = i > 1
            && q > 1
            && i + 2 < hm.nx
            && q + 2 < hm.ny
            && [(1i64, 0i64), (0, 1)].iter().all(|&(a, b)| {
                let n = (a + b * hm.nx as i64) * 2;
                let (p, m) = (hm.z[(k as i64 + n) as usize], hm.z[(k as i64 - n) as usize]);
                (p - m).abs() < 4.0 * hm.cell && (p - hm.z[k]).abs() < 2.0 * hm.cell
            });
        if cell && flat {
            most = most.max(rough.z[k] - hm.z[k]);
        }
    }
    eprintln!("the most the roughing left, up: {most:.2} mm");
    assert!(most < 1.8, "{most}");
    // a dome stands, a dish is as deep
    let (d, b) = (g.dome(false, 0, 0), g.dome(true, 0, 0));
    assert!((at(d[0], d[1]) + 1.0).abs() < 0.05, "{}", at(d[0], d[1]));
    assert!((at(b[0], b[1]) + 6.0).abs() < 0.05, "{}", at(b[0], b[1]));
}

#[test]
fn a_bigger_ball_gets_domes_far_enough_apart_and_bad_input_is_refused() {
    let mut w = wizard();
    w.ball = json!({"description": "6 ball", "kind": "ball", "diameter": 6.0, "flute_length": 20});
    let t = w.run(&libraries(vec![]), None).unwrap();
    let mut big = wizard();
    big.ball =
        json!({"description": "9 ball", "kind": "ball", "diameter": 9.0, "flute_length": 20});
    assert!(big
        .run(&libraries(vec![]), None)
        .unwrap_err()
        .contains("dishes"));
    let Operation::AdaptiveFinish(r) = &t.project.setups[0].operations[2].op else {
        panic!()
    };
    assert!(r.x_range[1] - r.x_range[0] > 14.0);
    let mut w = wizard();
    w.material = " ".into();
    assert!(w
        .run(&libraries(vec![]), None)
        .unwrap_err()
        .contains("material"));
    let mut w = wizard();
    w.ball = w.flat.clone();
    assert!(w
        .run(&libraries(vec![]), None)
        .unwrap_err()
        .contains("ball"));
    let mut w = wizard();
    w.scallops = vec![0.01, 0.005];
    assert!(w.run(&libraries(vec![]), None).is_err());
    let mut w = wizard();
    w.scallops = vec![0.01, 0.05];
    assert!(w
        .run(&libraries(vec![]), None)
        .unwrap_err()
        .contains("0.02"));
    // a tool with a profile already: the test cut without it, the same
    let with = wizard().run(&libraries(vec![profile()]), None).unwrap();
    let without = wizard().run(&libraries(vec![]), None).unwrap();
    assert_eq!(with.project, without.project);
    let plan = |p: &FinishTestProject, l: Vec<FinishProfile>| {
        let j = job(&json!(p.project), &libraries(l), &p.mesh);
        plan_with_mesh(&j, Some(&p.mesh)).unwrap()[1].moves.clone()
    };
    assert_eq!(plan(&with, vec![profile()]), plan(&without, vec![]));
}

/// What is left over the plate's domes and dishes, and the floor round them, once `tps` are all
/// cut (mm): the most, where the surface is no steeper than 45 degrees.
fn left_over_cells(j: &Job, tps: &[Toolpath], mesh: &marcam::Mesh) -> f64 {
    let cutters = |n: u32| j.tool(n).and_then(|d| marcam::cutter_for(n, d.shape).ok());
    let mut hm = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.15);
    for tp in tps {
        hm.cut(tp, &cutters, 0.1);
    }
    let part = marcam::sim3::part_top(&hm, mesh);
    let g = Plate::default();
    let mut most = 0.0f64;
    for k in 0..hm.nx * hm.ny {
        let (i, q) = (k % hm.nx, k / hm.nx);
        let (x, y) = hm.centre(i, q);
        let cell = (0..8).any(|c| {
            let m = g.dome(c >= 4, c % 2, c % 4 / 2);
            (x - m[0]).abs() < 6.5 && (y - m[1]).abs() < 6.5
        });
        let flat = i > 1
            && q > 1
            && i + 2 < hm.nx
            && q + 2 < hm.ny
            && [(1i64, 0i64), (0, 1)].iter().all(|&(a, b)| {
                let n = (a + b * hm.nx as i64) * 2;
                let at = |k: i64| part[k as usize].unwrap_or(f64::NAN);
                let (p, m, z) = (at(k as i64 + n), at(k as i64 - n), at(k as i64));
                (p - m).abs() < 4.0 * hm.cell && (p - z).abs() < 2.0 * hm.cell
            });
        if let (true, true, Some(p)) = (cell, flat, part[k]) {
            most = most.max(hm.z[k] - p);
        }
    }
    most
}

/// (Mar: "the 3.175 mm flat is too big for the plate's cells", refused) a flat bigger than the
/// ball roughs what it reaches, the ball roughs again what it left (from the stock it left), and
/// the domes and dishes are finished as clean as after a flat that fits.
#[test]
fn a_flat_bigger_than_the_ball_roughs_what_it_can_and_the_finish_cleans_up_the_rest() {
    let mut w = wizard();
    w.flat = json!({"description": "6 flat", "kind": "flat", "diameter": 6.0, "flute_length": 20});
    let big = w.run(&libraries(vec![]), None).unwrap();
    assert!(big.notes.is_empty(), "{:?}", big.notes);
    let s = &big.project.setups[0];
    let kinds: Vec<_> = s
        .operations
        .iter()
        .map(|o| marcam::ops::kind_of(&o.op))
        .collect();
    assert_eq!(kinds[..3], ["face", "rough3d", "rough3d"]);
    assert!(
        kinds[3..].iter().all(|k| *k == "adaptive_finish"),
        "{kinds:?}"
    );
    // (the ball's, from what the flat left, first in the ball's own file)
    let Operation::Rough3d(r) = &s.operations[2].op else {
        panic!()
    };
    assert!(r.rest);
    assert_eq!(r.tool, 2);
    assert_eq!(s.outputs[1].operations[0], s.operations[2].id);
    // (a flat that fits: no rest roughing, as before)
    let fits = made();
    let n = fits.project.setups[0].operations.len();
    assert_eq!(n, kinds.len() - 1);
    let libs = libraries(vec![]);
    let jb = job(&json!(big.project), &libs, &big.mesh);
    let tb = plan_with_mesh(&jb, Some(&big.mesh)).unwrap();
    let gouge = marcam::gouge_check(&jb, &tb, Some(&big.mesh)).unwrap();
    assert!(gouge.iter().all(|r| r.max_depth < 0.01), "{gouge:?}");
    // (its G-code checks clean: Mar's plate in the page said 1132 issues, the rest roughing's
    // crossings and its slower plunge setting the file's limit for the finishes' descents)
    let profile = builtin_machine(MACHINE).unwrap();
    for tp in &tb {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{}: {} issues, {:?}",
            tp.name,
            issues.len(),
            issues.first().map(|i| i.to_string())
        );
    }
    // what the flat alone leaves, and what is left when all is cut, against the flat that fits
    let after_flat = left_over_cells(&jb, &tb[..1], &big.mesh);
    let jf = job(&json!(fits.project), &libs, &fits.mesh);
    let tf = plan_with_mesh(&jf, Some(&fits.mesh)).unwrap();
    let (left_big, left_fits) = (
        left_over_cells(&jb, &tb, &big.mesh),
        left_over_cells(&jf, &tf, &fits.mesh),
    );
    eprintln!("the 6 mm flat leaves {after_flat:.2} mm; finished: {left_big:.3} mm (a 3.175 mm flat: {left_fits:.3} mm)");
    assert!(after_flat > 1.0, "{after_flat}");
    assert!(left_big < left_fits + 0.02, "{left_big} vs {left_fits}");
    assert!(left_big < 0.1, "{left_big}");
}

/// The test graded: 5, 5, 4, 3 along the scallops, one worse at the fastest feed, the tip and
/// the sides one worse again.
fn profile() -> FinishProfile {
    let mut f = made().project.finish_test.unwrap();
    f.grades = (0..8)
        .map(|k| {
            // (the dishes one worse)
            let g = [5u8, 4][k % 2] - u8::from(k % 4 >= 2) - u8::from(k >= 4);
            DomeGrades {
                top: Some(g - 1),
                floor: Some(g - 1),
                sides: Some(g - 1),
                ..DomeGrades::all(g)
            }
        })
        .collect();
    f.derive().unwrap()
}

/// One dome's square.
const RANGE: [f64; 2] = [-39.0, -25.0];

fn finish_moves(tp: &Toolpath) -> (f64, usize, Vec<String>) {
    let mut on = false;
    let (mut feed, mut n) = (0.0f64, 0);
    let mut said = Vec::new();
    for m in &tp.moves {
        match m {
            Move::Operation { kind, .. } => on = kind == "adaptive_finish",
            Move::Line3 { feed: f, .. } if on => {
                feed = feed.max(*f);
                n += 1;
            }
            Move::Comment { text } => said.push(text.clone()),
            _ => {}
        }
    }
    (feed, n, said)
}

#[test]
fn adaptive_finishing_takes_the_tools_profile_in_the_setups_material() {
    let t = made();
    let mesh = &t.mesh;
    // an adaptive finish of one dome with the tool tested
    let with = |material: Value, finish: f64, set: Value, profiles: Vec<FinishProfile>| {
        let mut p = json!(t.project);
        p["setups"][0]["material"] = material;
        let mut o = json!({"id": "op1", "type": "adaptive_finish", "tool": 2,
            "x_range": RANGE, "y_range": [-14.0, 0.0], "finish": finish,
            "floor": -6.0, "feed": 400.0, "plunge_feed": 120.0});
        for (k, v) in set.as_object().unwrap() {
            o[k.as_str()] = v.clone();
        }
        p["setups"][0]["operations"] = json!([o]);
        p["setups"][0]["outputs"] = json!([{"name": "a", "title": "a", "operations": ["op1"]}]);
        let libs = libraries(profiles);
        let j = job(&p, &libs, mesh);
        let tps = plan_with_mesh(&j, Some(mesh)).unwrap();
        let g = marcam::gouge_check(&j, &tps, Some(mesh)).unwrap();
        assert!(g.iter().all(|r| r.max_depth < 0.01), "{g:?}");
        (j, finish_moves(&tps[0]))
    };
    let prof = profile();
    assert!(!prof.grades.is_empty());
    let al = || json!("aluminium");
    let (_, plain) = with(al(), 1.0, json!({}), vec![]);
    let (j, cal) = with(al(), 1.0, json!({}), vec![prof.clone()]);
    assert_eq!(j.tool(2).unwrap().finish.as_deref(), Some(&prof));
    assert!(cal
        .2
        .iter()
        .any(|s| s.contains("finish profile: Aluminium")));
    assert!(!plain.2.iter().any(|s| s.contains("finish profile")));
    // its feed is what the grade allows, its passes another spacing
    let at = prof.point(1.0, 3.175 / 2.0);
    assert!(
        (cal.0 - prof.feed_for(at.feed, 400.0, 12000.0)).abs() < 1.0,
        "{} {at:?}",
        cal.0
    );
    assert!(cal.1 != plain.1);
    // the slider's two ends differ, the best end finer
    let (_, best) = with(al(), 0.0, json!({}), vec![prof.clone()]);
    assert!(best.1 > cal.1);
    // another material: as without one
    let (j, other) = with(json!("brass"), 1.0, json!({}), vec![prof.clone()]);
    assert!(j.tool(2).unwrap().finish.is_none());
    assert_eq!((other.0, other.1), (plain.0, plain.1));
    // a feed typed lower is never raised past it times the grade's share
    let (_, slow) = with(
        al(),
        1.0,
        json!({"feed": 100.0, "plunge_feed": 20.0}),
        vec![prof.clone()],
    );
    assert!((slow.0 - at.feed * 100.0).abs() < 1.0);
    // (as the app asks: the tool in a setup)
    let libs = libraries(vec![prof.clone()]);
    let (tool, rpm) = t.project.tool_in("finish_test", 2, &libs).unwrap();
    assert_eq!((tool.finish.as_deref(), rpm), (Some(&prof), 12000.0));
}

#[test]
fn a_dish_goes_by_the_dishes_grades_a_dome_by_the_domes() {
    let t = made();
    let g = Plate::default();
    // (one dome's, one dish's square, with a profile whose dishes were graded alike or worse)
    let moves = |dish: bool, prof: FinishProfile| {
        let m = g.dome(dish, 0, 0);
        let mut p = json!(t.project);
        p["setups"][0]["operations"] = json!([{"id": "op1", "type": "adaptive_finish", "tool": 2,
            "x_range": [m[0] - 5.5, m[0] + 5.5], "y_range": [m[1] - 5.5, m[1] + 5.5],
            "finish": 0.0, "floor": -6.0, "feed": 400.0, "plunge_feed": 120.0}]);
        p["setups"][0]["outputs"] = json!([{"name": "a", "title": "a", "operations": ["op1"]}]);
        let j = job(&p, &libraries(vec![prof]), &t.mesh);
        let tps = plan_with_mesh(&j, Some(&t.mesh)).unwrap();
        let gouge = marcam::gouge_check(&j, &tps, Some(&t.mesh)).unwrap();
        assert!(gouge.iter().all(|r| r.max_depth < 0.01), "{gouge:?}");
        finish_moves(&tps[0]).1
    };
    let alike = {
        let mut f = made().project.finish_test.unwrap();
        f.grades = (0..8)
            .map(|k| DomeGrades::all([5u8, 4][k % 2] - u8::from(k % 4 >= 2)))
            .collect();
        f.derive().unwrap()
    };
    let mut finer = alike.clone();
    for h in finer.hollow.as_mut().unwrap() {
        h.scallop *= 0.25;
    }
    // (a dome: but for the hollow at its foot)
    let (a, b) = (moves(false, alike.clone()), moves(false, finer.clone()));
    assert!((b as f64 / a as f64 - 1.0).abs() < 0.08, "{b} {a}");
    let (a, b) = (moves(true, alike), moves(true, finer));
    assert!(b as f64 > 1.3 * a as f64, "{b} {a}");
}

#[test]
fn a_profile_out_of_order_is_refused_by_the_library() {
    let mut p = profile();
    p.grades.reverse();
    let mut l = builtin_libraries().remove(0);
    l.tools[0].finish = vec![p];
    assert!(ToolLibrary::from_json(&serde_json::to_string(&l).unwrap()).is_err());
}

#[test]
#[ignore]
fn the_whole_block_timed() {
    let t = made();
    for (finish, profs) in [
        (0.5, vec![]),
        (0.5, vec![profile()]),
        (0.0, vec![profile()]),
    ] {
        let mut p = json!(t.project);
        p["setups"][0]["operations"] = json!([{"id": "op1", "type": "adaptive_finish", "tool": 2,
            "x_range": [-46.0, 46.0], "y_range": [-25.0, 25.0], "finish": finish,
            "floor": -11.0, "feed": 400.0, "plunge_feed": 120.0}]);
        p["setups"][0]["outputs"] = json!([{"name": "a", "title": "a", "operations": ["op1"]}]);
        let j = job(&p, &libraries(profs), &t.mesh);
        let t0 = std::time::Instant::now();
        let r = plan_with_mesh(&j, Some(&t.mesh)).map(|t| t[0].moves.len());
        eprintln!("{finish}: {:.1} s {r:?}", t0.elapsed().as_secs_f64());
    }
}

#[test]
#[ignore]
fn the_blocks_volume() {
    let m = Plate::default().mesh();
    let v: f64 = m
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = *t;
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum();
    eprintln!("{} triangles, {v:.2} mm3", m.triangles.len());
}

fn bar() -> FinishTestProject {
    let mut w = wizard();
    w.bar = Some(25.4);
    w.run(&libraries(vec![]), builtin_machine(MACHINE).as_ref())
        .unwrap()
}

#[test]
fn the_bars_project_roughs_and_cuts_every_dome_and_dish_round_it() {
    let t = bar();
    assert!(t.project.finish_test.as_ref().unwrap().bar);
    let toml = marcam::project_file::project_to_toml(&t.project).unwrap();
    let (back, _) = marcam::project::Project::from_json_any(&toml).unwrap();
    assert_eq!(back.finish_test, t.project.finish_test);
    let s = &t.project.setups[0];
    assert_eq!(s.operations.len(), 9);
    assert_eq!(s.operations[2].name, "Dome 2 (A90): 0.01 mm, 100%");
    assert_eq!(s.operations[8].name, "Dish 4 (A270): 0.01 mm, 130%");
    for (k, o) in s.operations[1..].iter().enumerate() {
        let Operation::RotaryAdaptiveFinish(r) = &o.op else {
            panic!("{o:?}")
        };
        assert!((target_scallop(r.finish) - [0.004, 0.01][k % 2]).abs() < 1e-9);
        assert_eq!(r.feed, [400.0, 520.0][k % 4 / 2]);
        assert_eq!(0.5 * (r.a_range[0] + r.a_range[1]), 90.0 * (k % 4) as f64);
        assert_eq!(
            0.5 * (r.x_range[0] + r.x_range[1]),
            if k < 4 { -15.0 } else { -35.0 }
        );
        assert!(r.no_profile && r.y_offset.is_none());
    }
    let j = job(&json!(t.project), &libraries(vec![]), &t.mesh);
    let tps = plan_with_mesh(&j, Some(&t.mesh)).unwrap();
    assert_eq!(tps.len(), 2);
    let gouge = marcam::gouge_check(&j, &tps, Some(&t.mesh)).unwrap();
    assert!(gouge.iter().all(|r| r.max_depth < 0.03), "{gouge:?}");
    let profile = builtin_machine(MACHINE).unwrap();
    let cutters = |n: u32| j.tool(n).and_then(|d| marcam::cutter_for(n, d.shape).ok());
    let bodies = |n: u32| j.tool(n).map(marcam::collision::ToolBody::of);
    let grid = marcam::sim::Grid::new(-55.0, 2.0, 0.2, 360);
    let mut st = marcam::sim::RadialMap::of_job(grid, &j);
    for tp in &tps {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.first().map(|i| i.to_string())
        );
        assert!(
            !tp.notes.iter().any(|n| n.contains("Warning")),
            "{:?}",
            tp.notes
        );
        let (stats, rep) = marcam::collision::simulate_rotary(
            &mut st,
            tp,
            &cutters,
            &bodies,
            0.1,
            (12.7, -61.0, 0.0),
            false,
            j.fixture.as_ref(),
        );
        assert!(stats.rapid_hits.is_empty(), "{:?}", stats.rapid_hits);
        assert_eq!(rep.count, 0, "{:?}", rep.collisions.first());
        eprintln!(
            "{}: {:.0} min",
            tp.name,
            marcam::estimate::estimate_toolpath(tp, &profile)
                .estimate
                .total_s
                / 60.0
        );
    }
    let limits = marcam::profiles::check_limits(&j, &tps, &profile);
    assert!(limits.iter().all(|l| l.severity != "error"), "{limits:?}");
}

#[test]
fn a_bar_takes_a_fourth_axis_a_flat_that_fits_and_room_round_it() {
    let refused = |set: &dyn Fn(&mut FinishTestWizard)| {
        let mut w = wizard();
        w.bar = Some(25.4);
        set(&mut w);
        w.run(&libraries(vec![]), None).unwrap_err()
    };
    let e = refused(&|w| w.bar = Some(16.0));
    assert!(e.contains("do not fit") && e.contains("mm or more"), "{e}");
    let e = refused(&|w| {
        w.flat =
            json!({"description": "6 flat", "kind": "flat", "diameter": 6.0, "flute_length": 20})
    });
    assert!(e.contains("too big"), "{e}");
    let mut vise = builtin_machine(MACHINE).unwrap();
    vise.kinematics.rotary.clear();
    let mut w = wizard();
    w.bar = Some(25.4);
    let e = w.run(&libraries(vec![]), Some(&vise)).unwrap_err();
    assert!(e.contains("4th axis"), "{e}");
}

/// The bar's grades give a profile of its own: a setup on the 4th axis takes it, one in a vise the
/// block's, each the other's where it has none of its own.
#[test]
fn the_bars_profile_is_the_fourth_axis_own() {
    let block = profile();
    let mut f = bar().project.finish_test.unwrap();
    f.grades = (0..8).map(|k| DomeGrades::all([5u8, 3][k % 2])).collect();
    let on_bar = f.derive().unwrap();
    assert!(on_bar.test.bar);
    let taken = |p: &FinishTestProject, with: Vec<FinishProfile>| {
        job(&json!(p.project), &libraries(with), &p.mesh)
            .tool(2)
            .unwrap()
            .finish
            .as_deref()
            .cloned()
    };
    let (vise, rotary) = (made(), bar());
    let both = vec![block.clone(), on_bar.clone()];
    assert_eq!(taken(&vise, both.clone()), Some(block.clone()));
    assert_eq!(taken(&rotary, both), Some(on_bar.clone()));
    assert_eq!(taken(&rotary, vec![block.clone()]), Some(block));
    assert_eq!(taken(&vise, vec![on_bar.clone()]), Some(on_bar.clone()));
    // and it is what rotary adaptive finishing then cuts by
    let mut p = json!(rotary.project);
    let ops = &mut p["setups"][0]["operations"];
    let mut o = ops[1].clone();
    o["finish"] = json!(1.0);
    o["feed"] = json!(2000.0);
    o.as_object_mut().unwrap().remove("no_profile");
    ops[1] = o;
    let j = job(&p, &libraries(vec![on_bar.clone()]), &rotary.mesh);
    let tps = plan_with_mesh(&j, Some(&rotary.mesh)).unwrap();
    let said: Vec<_> = tps[1]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Comment { text } if text.contains("finish profile") => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
}

/// (Mar's finish test, a dome cell boxed off the block: "nothing to cut in its area", yet its tool
/// change and its moves to the safe height were in the program, 63 s) an operation that cuts
/// nothing keeps its marker only: no tool change, no move; the next one changes to the tool.
#[test]
fn an_operation_that_cuts_nothing_puts_nothing_in_the_program() {
    let t = made();
    let mut p = serde_json::to_value(&t.project).unwrap();
    let ops = p["setups"][0]["operations"].as_array_mut().unwrap();
    let k = ops
        .iter()
        .position(|o| o["type"] == "adaptive_finish")
        .unwrap();
    ops[k]["x_range"] = json!([200.0, 210.0]);
    let libs = libraries(vec![]);
    let j = job(&p, &libs, &t.mesh);
    let tps = plan_with_mesh(&j, Some(&t.mesh)).unwrap();
    let moves = &tps[1].moves;
    let at = |n: usize| {
        moves
            .iter()
            .enumerate()
            .filter(|(_, m)| matches!(m, Move::Operation { .. }))
            .nth(n)
            .unwrap()
            .0
    };
    let (first, second) = (at(0), at(1));
    assert_eq!(
        second,
        first + 1,
        "the empty operation's marker alone: {:?}",
        &moves[first..second.min(first + 6)]
    );
    // the tool changed once, by the next operation
    assert_eq!(
        moves
            .iter()
            .filter(|m| matches!(m, Move::ToolChange { .. }))
            .count(),
        1
    );
    assert!(
        matches!(moves[second + 1], Move::ToolChange { tool: 2, .. }),
        "{:?}",
        &moves[second..second + 3]
    );
}
