//! A rotary parallel/finish on picked faces joins its pieces by a low hop (2026-12-19). Kept on
//! the picks (cf912aea), the passes broke wherever the ball's side stood against an unpicked
//! wall, and each break went up to the safe radius and came down at the plunge feed all the
//! way: Mar's impeller circular finish, 443 breaks a fraction of a mm apart, 64 of the op's 78
//! minutes at F60. A break near the next piece is now a hop just over the part and the stock
//! under it, and the dive only from there (`strategy::finish_links`).

use marcam::job::Job;
use marcam::{Mesh, Move, Toolpath};
use std::path::PathBuf;

/// The hop's clearance (`finish_links::HOP`), less the margin the check allows.
const HOP_LEAST: f64 = 0.75 - 0.1;

/// One lift of a finish: its travel, the highest radius it went to, the plunge down to the next
/// piece (mm), the dive from the safe radius it was, and the crossing if it went across by feed
/// below the safe radius: (X, A) from and to, and its radius.
struct Lift {
    gap: f64,
    top: f64,
    dive: f64,
    old: f64,
    across: Option<([f64; 2], [f64; 2], f64)>,
}

impl Lift {
    /// How it joined: a hop (across by feed), a way in from the safe radius with a short dive
    /// (`enter`'s), or as it was planned (the whole way down at the plunge feed).
    fn kind(&self, safe_r: f64) -> &'static str {
        if self.across.is_some() {
            "hop"
        } else if self.top >= safe_r - 1e-6 && self.dive < 0.6 * self.old {
            "way in"
        } else {
            "as planned"
        }
    }
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests")
}

/// op_sculpt's setup 2 and its mesh, with its rotary parallel offset in Y by `y` mm when given.
fn load(y: Option<f64>) -> (Job, Mesh) {
    let dir = dir();
    let bytes = std::fs::read(dir.join("op_sculpt.marcam")).unwrap();
    let (mut text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    if let Some(y) = y {
        let at = text.find("type = \"rotary_parallel\"").unwrap();
        let old = "x_range = [-19.0, -10.0]";
        let k = at + text[at..].find(old).unwrap();
        text.replace_range(k..k + old.len(), &format!("{old}\ny_offset = {y}"));
    }
    let libs = marcam::profiles::builtin_libraries();
    let jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    let job = jobs
        .into_iter()
        .find(|(id, _)| id == "setup2")
        .expect("setup2")
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap().expect("the mesh");
    (job, mesh)
}

/// The lifts of the finishes in `tps`.
fn lifts_of(tps: &[Toolpath]) -> Vec<Lift> {
    let mut lifts = Vec::new();
    let safe_r = tps[0].safe_r;
    for tp in tps {
        let mut on = false;
        let mut at = (f64::NAN, f64::NAN, f64::NAN);
        // x, r, a it went up from, the highest radius, the crossing
        type Up = (f64, f64, f64, f64, Option<([f64; 2], [f64; 2], f64)>);
        let mut lift: Option<Up> = None;
        for m in &tp.moves {
            match m {
                Move::Operation { kind, .. } => {
                    on = kind == "rotary_parallel" || kind == "rotary_finish"
                }
                Move::Rapid { x, r, a } if on => {
                    let (nx, nr, na) = (x.unwrap_or(at.0), r.unwrap_or(at.1), a.unwrap_or(at.2));
                    if nr > at.1 + 1e-6 && lift.is_none() && at.1 < safe_r - 1e-6 {
                        lift = Some((at.0, at.1, at.2, nr, None));
                    }
                    if let Some(l) = lift.as_mut() {
                        l.3 = l.3.max(nr);
                    }
                    at = (nx, nr, na);
                }
                Move::Plunge { r, .. } if on => {
                    if let Some((x, r0, a, top, across)) = lift.take() {
                        lifts.push(Lift {
                            gap: (at.0 - x).abs() + r0.max(*r) * (at.2 - a).abs().to_radians(),
                            top,
                            dive: (at.1 - r).abs(),
                            old: safe_r - r,
                            across,
                        });
                    }
                    at = (at.0, *r, at.2);
                }
                Move::Cut { x, r, a, .. } if on => {
                    // (across at the hop's height: a feed move, not a rapid, which the program
                    // check refuses in X or A below the safe radius)
                    if let Some(l) = lift.as_mut() {
                        l.3 = l.3.max(*r);
                        l.4 = Some(([at.0, *x], [at.2, *a], *r));
                    }
                    at = (*x, *r, *a);
                }
                _ => {}
            }
        }
    }
    lifts
}

struct Planned {
    lifts: Vec<Lift>,
    safe_r: f64,
    off_picks: usize,
    gouge: f64,
    rapids_in_stock: usize,
}

fn plan() -> &'static Planned {
    static P: std::sync::OnceLock<Planned> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        let (job, mesh) = load(None);
        let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
        let rows = marcam::pick_check::pick_check(&job, &tps, &mesh, 0.2);
        let off_picks = rows
            .iter()
            .filter(|r| r.kind == "rotary_parallel" || r.kind == "rotary_finish")
            .map(|r| r.off)
            .sum();
        let gouge = marcam::gouge_check(&job, &tps, Some(&mesh))
            .unwrap()
            .iter()
            .map(|g| g.max_depth)
            .fold(0.0, f64::max);
        let through = marcam::rapids_through_stock(&job, &tps, Some(&mesh), 0.3, 180).unwrap();
        Planned {
            lifts: lifts_of(&tps),
            safe_r: tps[0].safe_r,
            off_picks,
            gouge,
            rapids_in_stock: through.iter().map(|(_, v)| v.len()).sum(),
        }
    })
}

#[test]
fn pieces_near_each_other_are_joined_by_a_low_hop() {
    let p = plan();
    let near: Vec<&Lift> = p.lifts.iter().filter(|l| l.gap <= 8.0).collect();
    let count = |k: &str| near.iter().filter(|l| l.kind(p.safe_r) == k).count();
    println!(
        "{} lifts, {} near: {} hops, {} ways in, {} as planned",
        p.lifts.len(),
        near.len(),
        count("hop"),
        count("way in"),
        count("as planned")
    );
    for l in &p.lifts {
        println!(
            "gap {:.2} top {:.2} dive {:.2}: {}",
            l.gap,
            l.top,
            l.dive,
            l.kind(p.safe_r)
        );
    }
    assert!(
        near.len() >= 5,
        "the part has no pieces near each other to join"
    );
    // (the tool does not go to the safe radius, nor dive from it, between near pieces: the dive
    // is of the height of the part under the hop, well under the way down from the safe radius;
    // and none of them is left as planned, a silent fallback)
    assert_eq!(count("hop"), near.len(), "links that were not hops");
    for l in &near {
        assert!(
            l.top < p.safe_r - 1e-6,
            "a link over {:.1} mm went to the safe radius",
            l.gap
        );
        assert!(
            l.dive <= 0.6 * l.old,
            "a link over {:.1} mm dived {:.1} mm at the plunge feed (from the safe radius: {:.1})",
            l.gap,
            l.dive,
            l.old
        );
    }
}

#[test]
fn the_links_cut_nothing_they_should_not() {
    let p = plan();
    assert_eq!(p.off_picks, 0, "poses left the picked faces");
    assert!(p.gouge < 0.02, "gouge {:.3} mm", p.gouge);
    assert_eq!(p.rapids_in_stock, 0, "rapids went through the stock");
}

/// Each hop's crossing stays `HOP` (less 0.1 mm) over the whole part, picked or not, at every
/// point of it (sampled every 0.05 mm of travel, at the hop's own radius): the tool's tip over
/// the part's drop-cutter, the ball swept over every face.
#[test]
fn every_hop_crosses_over_the_whole_part() {
    let (job, mesh) = load(None);
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let lifts = lifts_of(&tps);
    let tool = tps[0]
        .moves
        .iter()
        .find_map(|m| match m {
            Move::ToolChange { tool, .. } => Some(*tool),
            _ => None,
        })
        .expect("a tool");
    let cutter = marcam::tool_cutter(&job, tool).unwrap();
    let dc = marcam::dropcutter::DropCutter::new(&mesh, cutter);
    let mut crossings = 0;
    for l in &lifts {
        let Some(([x0, x1], [a0, a1], r)) = l.across else {
            continue;
        };
        crossings += 1;
        let travel = (x1 - x0).abs() + r * (a1 - a0).abs().to_radians();
        let n = ((travel / 0.05).ceil() as usize).max(1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let (x, a) = (x0 + (x1 - x0) * t, a0 + (a1 - a0) * t);
            let part = dc.radius_at(x, a, -1.0);
            assert!(
                r >= part + HOP_LEAST,
                "a hop at radius {r:.2} passes {:.2} mm over the part at X {x:.2}, A {a:.1} ({part:.2})",
                r - part
            );
        }
    }
    assert!(crossings >= 5, "{crossings} hops to check");
}

/// With the tool offset in Y the shank and holder are checked over the axis while the machine
/// has them off it: the lifts stand as they were planned, to the safe radius.
#[test]
fn no_hops_while_the_tool_is_offset_in_y() {
    let (job, mesh) = load(Some(0.5));
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let lifts = lifts_of(&tps);
    assert!(
        tps[0]
            .moves
            .iter()
            .any(|m| matches!(m, Move::YOffset { y, .. } if *y != 0.0)),
        "the parallel is not offset"
    );
    let p = tps[0].safe_r;
    let near: Vec<_> = lifts.iter().filter(|l| l.gap <= 8.0).collect();
    assert!(!near.is_empty(), "no near pieces with the offset");
    for l in &near {
        assert!(
            l.across.is_none() && l.top >= p - 1e-6,
            "a hop with the tool offset in Y (top {:.2})",
            l.top
        );
    }
}

/// The links are kept in the plan cache for the moves before them: the same plan again is the
/// same moves with nothing new kept, and equal to a plan from scratch.
#[test]
fn the_linked_path_is_cached_for_the_moves_before_it() {
    let (job, mesh) = load(None);
    let mut cache = marcam::PlanCache::new();
    let first = marcam::plan_with_mesh_cached(&job, Some(&mesh), &mut cache).unwrap();
    assert_eq!(first, marcam::plan_with_mesh(&job, Some(&mesh)).unwrap());
    assert!(
        lifts_of(&first).iter().any(|l| l.across.is_some()),
        "no hops planned"
    );
    let kept = cache.len();
    let again = marcam::plan_with_mesh_cached(&job, Some(&mesh), &mut cache).unwrap();
    assert_eq!(again, first);
    assert_eq!(cache.len(), kept, "the same plan kept more");
}
