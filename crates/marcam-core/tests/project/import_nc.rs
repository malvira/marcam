//! Import NC (`import_nc`): a `.nc` file imported whole into a setup. Its coordinates are the
//! setup's, its tool changes are the project's tools by number (changed in the middle of the
//! operation), it cuts the project's stock, and it is simulated, checked and posted like any
//! operation. The round trip: a project's own program exported, imported into the same
//! setup, cuts the same stock the same way with the same tools.

use crate::nc_check;

use marcam::job::{Job, Operation};
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, load_mesh, plan_with_mesh, post, verify_gcode, Move};
use nc_check::{check_all, project_jobs, root};
use serde_json::json;

fn op(gcode: &str, tool: u32) -> Operation {
    serde_json::from_value(json!({
        "id": "imp", "type": "import_nc", "tool": tool, "gcode": gcode,
        "feed": 300.0, "plunge_feed": 60.0
    }))
    .unwrap()
}

/// The plate's first program (its tools are T1, T3 and T4: not 1, 2, 3).
fn plate() -> (Job, std::path::PathBuf) {
    let f = root().join("examples/plate/plate.marcam.toml");
    let (_, job) = project_jobs(&f).remove(0);
    (job, f)
}

fn with_program(job: &Job, ops: Vec<Operation>) -> Job {
    let mut j = job.clone();
    let mut p = j.programs[0].clone();
    p.operations = ops;
    j.programs = vec![p];
    j
}

fn tool_changes(tp: &marcam::Toolpath) -> Vec<u32> {
    tp.moves
        .iter()
        .filter_map(|m| match m {
            Move::ToolChange { tool, .. } => Some(*tool),
            _ => None,
        })
        .collect()
}

/// Two tools of the plate's, by their numbers: a slot with T1, a chamfer line with T4.
const TWO: &str = "%\nG21 G90 G17\nT1 M6\nS12000 M3\nG0 X10 Y10 Z5\nG1 Z-1 F60\nG1 X40 F400\nG0 Z5\nT4 M6\nS12000 M3\nG0 X10 Y30 Z5\nG1 Z-0.5 F60\nG1 X40 F400\nG0 Z5\nM5\nM30\n%\n";

#[test]
fn its_tool_changes_are_the_projects_tools_by_number() {
    let (job, f) = plate();
    let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
    let j = with_program(&job, vec![op(TWO, 1)]);
    let tps = plan_with_mesh(&j, mesh.as_ref()).unwrap();
    // T1 to begin with (the operation's), then T4 in the middle of the operation: no T2
    assert_eq!(tool_changes(&tps[0]), vec![1, 4]);
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis")
        .unwrap()
        .post;
    let text = post(&tps[0], &m);
    let issues = verify_gcode(&text, &marcam::limits_for(&tps[0], &m));
    assert!(issues.is_empty(), "{issues:?}\n{text}");
    let t: Vec<&str> = text.lines().filter(|l| l.contains("M6")).collect();
    assert_eq!(t.len(), 2, "{text}");
    assert!(t[0].contains("T1") && t[1].contains("T4"), "{t:?}");
    // cut in the project's stock, each with its own tool: the V-bit's line shallower than
    // the slot beside it
    let mut hm = Heightmap3::new(j.stock_box.as_ref().unwrap(), 0.1);
    let cutter = |n: u32| cutter_for(n, j.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.05);
    assert!(st.rapid_hits.is_empty());
    assert!(hm.at(25.0, 10.0) < -0.9, "{}", hm.at(25.0, 10.0));
    assert!(hm.at(25.0, 30.0) < -0.2 && hm.at(25.0, 30.0) > -0.8);
    // and every machine's interpreter finds nothing wrong with the file, or its pieces
    check_all("import nc", &tps);
}

#[test]
fn a_tool_the_project_lacks_is_a_warning_and_the_tool_stays() {
    let (job, f) = plate();
    let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
    let nc = TWO.replace("T4 M6", "T2 M6");
    let tps = plan_with_mesh(&with_program(&job, vec![op(&nc, 1)]), mesh.as_ref()).unwrap();
    assert_eq!(tool_changes(&tps[0]), vec![1]);
    let warned = tps[0]
        .notes
        .iter()
        .any(|w| w.contains("T2 is not one of the project's tools"));
    assert!(warned, "{:?}", tps[0].notes);
}

#[test]
fn it_starts_with_its_own_first_tool() {
    let (job, f) = plate();
    let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
    // the operation says T1, the program T3 first: one change to T3, not T1 then T3
    let nc = TWO.replace("T1 M6", "T3 M6").replace("T4 M6", "T1 M6");
    let tps = plan_with_mesh(&with_program(&job, vec![op(&nc, 1)]), mesh.as_ref()).unwrap();
    assert_eq!(tool_changes(&tps[0]), vec![3, 1]);
}

#[test]
fn a_following_operation_changes_from_the_tool_it_left() {
    let (job, f) = plate();
    let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
    // the first ends in T4; a second import starting with T4 makes no change of its own
    let second = "G21 G90\nT4 M6\nS12000 M3\nG0 X10 Y20 Z5\nG1 Z-0.3 F60\nG1 X40 F400\nG0 Z5\n";
    let tps = plan_with_mesh(
        &with_program(&job, vec![op(TWO, 1), op(second, 4)]),
        mesh.as_ref(),
    )
    .unwrap();
    assert_eq!(tool_changes(&tps[0]), vec![1, 4]);
}

/// A grid of the stock after `tp`: its heights, to compare two plans' cuts.
fn cut(job: &Job, tp: &marcam::Toolpath) -> Vec<f64> {
    let sb = job.stock_box.as_ref().unwrap();
    let mut hm = Heightmap3::new(sb, 0.25);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    simulate3(&mut hm, tp, &cutter, 0.05);
    let mut out = Vec::new();
    let mut x = sb.min[0] + 0.5;
    while x < sb.max[0] {
        let mut y = sb.min[1] + 0.5;
        while y < sb.max[1] {
            out.push(hm.at(x, y));
            y += 1.0;
        }
        x += 1.0;
    }
    out
}

#[test]
fn a_projects_own_program_exported_and_imported_cuts_the_same() {
    let (job, f) = plate();
    let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
    // (the plate's flat operations with T1 and its dome with T3, in one program)
    let all: Vec<Operation> = job
        .programs
        .iter()
        .flat_map(|p| p.operations.clone())
        .collect();
    let job = with_program(&job, all);
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis")
        .unwrap()
        .post;
    let own = &tps[0];
    let nc = post(own, &m);
    let wanted = tool_changes(own);
    assert!(wanted.len() >= 2, "{wanted:?}");
    // import the exported file in place of the program's operations
    let j = with_program(&job, vec![op(&nc, wanted[0])]);
    let back = plan_with_mesh(&j, mesh.as_ref()).unwrap();
    assert_eq!(tool_changes(&back[0]), wanted);
    let (a, b) = (cut(&job, own), cut(&job, &back[0]));
    assert_eq!(a.len(), b.len());
    let worst = a
        .iter()
        .zip(&b)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f64::max);
    assert!(worst < 0.05, "the stock differs by {worst} mm");
    // and posted again it is the same path: its cutting length within 0.2 % (its arcs come
    // back as chords within 0.002 mm, so more lines)
    let again = post(&back[0], &m);
    let length = |t: &str| {
        let p = marcam::gcode_in::read(t, marcam::gcode_in::Frame::Three);
        let mut at = [0.0; 3];
        let mut len = 0.0;
        for s in &p.steps {
            let to = [
                s.x.unwrap_or(at[0]),
                s.y.unwrap_or(at[1]),
                s.z.unwrap_or(at[2]),
            ];
            if !s.rapid {
                len += at
                    .iter()
                    .zip(&to)
                    .map(|(a, b)| (a - b) * (a - b))
                    .sum::<f64>()
                    .sqrt();
            }
            at = to;
        }
        len
    };
    let (n, k) = (length(&nc), length(&again));
    assert!((n - k).abs() < 0.002 * n, "{n} mm of cutting, then {k}");
}
