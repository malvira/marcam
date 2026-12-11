//! Rotary pocket walls (survey item 51): on `tests/fixtures/wall_pass` (a bar with a groove split
//! by four ribs 5 mm wide, cleared with a 3.175 flat over the whole turn), `walls = "pass"` adds
//! a pass along every wall at each level. The clearing alone reaches a wall to within a cell of
//! its grid (0.4 mm), and where its cells fall moves with the level's start; the passes leave
//! the walls even. Measured in 3D (left3d) on the rest of the stock: the points left more than
//! 0.5 mm fall to under a third, the most left too, with no NC check issue; every rib wall has its
//! pass at every level.

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

/// The wall passes along X at one A (a rib's wall, within half a degree), longer than 10 mm, at each radius: (radius,
/// how many).
fn rib_passes(tp: &marcam::Toolpath) -> Vec<(f64, usize)> {
    let mut out: Vec<(f64, usize)> = Vec::new();
    let mut run: Option<(f64, f64, f64, f64)> = None; // (r, a, x from, x to)
    let mut close = |run: &mut Option<(f64, f64, f64, f64)>| {
        if let Some((r, _, x0, x1)) = run.take() {
            if (x1 - x0).abs() > 10.0 {
                match out.iter_mut().find(|o| (o.0 - r).abs() < 0.2) {
                    Some(o) => o.1 += 1,
                    None => out.push((r, 1)),
                }
            }
        }
    };
    // (where the tool is: a pass starts where its plunge left it; only the passes marked along
    // a wall, from their mark to the next rapid after them)
    let mut at: Option<f64> = None;
    let (mut on, mut cutting) = (false, false);
    for m in &tp.moves {
        if let Move::Comment { text } = m {
            on = text.contains("along a wall");
            cutting = false;
            close(&mut run);
            continue;
        }
        match *m {
            Move::Rapid { .. } if on && cutting => on = false,
            Move::Cut { .. } => cutting = true,
            _ => {}
        }
        match *m {
            Move::Cut { x, .. } if !on => at = Some(x),
            Move::Cut { x, r, a, .. } => {
                match run {
                    Some((rr, aa, x0, _)) if (rr - r).abs() < 0.2 && (aa - a).abs() < 0.5 => {
                        run = Some((rr, aa, x0, x))
                    }
                    _ => {
                        close(&mut run);
                        run = Some((r, a, at.unwrap_or(x), x));
                    }
                }
                at = Some(x);
            }
            Move::Rapid { x, .. } => {
                close(&mut run);
                if x.is_some() {
                    at = x;
                }
            }
            Move::Plunge { .. } => close(&mut run),
            _ => {}
        }
    }
    close(&mut run);
    out
}

#[test]
fn a_pass_along_every_wall_leaves_the_walls_even() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/wall_pass");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("wall_pass_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("ribs.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let tp = &tps[0];
        let issues =
            marcam::verify_gcode(&marcam::post(tp, &m.post), &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let secs = marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
        let l = marcam::left3d::left_in_3d(job, &tps, &mesh, 0.1, 1.5875);
        eprintln!(
            "{setup}: {:.1} min, over 0.5 mm {}, most left {:.3}",
            secs / 60.0,
            l.over[3],
            l.max_left
        );
        out.push((secs, l.over[3], l.max_left));
        if setup == "after" {
            // every rib wall at every level: 8 walls (4 ribs), 3 levels (survey results: the
            // first cut dropped two, where the part's grid and the part itself disagreed)
            let mut p = rib_passes(tp);
            p.sort_by(|a, b| b.0.total_cmp(&a.0));
            eprintln!("rib wall passes by level: {p:?}");
            assert_eq!(p.len(), 3, "{p:?}");
            assert!(p.iter().all(|&(_, n)| n == 8), "{p:?}");
        }
    }
    let (b, a) = (out[0], out[1]);
    assert!(a.1 * 3 < b.1, "{out:?}");
    assert!(a.2 < b.2, "{out:?}");
}
