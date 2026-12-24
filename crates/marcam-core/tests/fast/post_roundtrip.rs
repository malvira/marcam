//! B1, the post round trip: plan each example project, post it for EVERY bundled machine profile,
//! read the NC text back with `gcode_in::read` and check the tool goes where the plan said:
//!
//! - **sound**: every point the reader gets (rapids, feed moves, the chords of an arc) lies within
//!   0.001 mm (and 0.001 degrees of A) of the planned path of the same operation (the operation
//!   whose lines it is on), the path being the planned moves in the machine's frame after the
//!   post's own shifts (the setup's work zero, the probe feature's A origin);
//! - **complete**: every end point of a planned feed move (cut, plunge, 3-axis line) is reached by
//!   a point the reader got, in the planned order (a point inside a run the post folded into one
//!   G2/G3 is checked against the arc's chords, the operation's fit tolerance more).
//!
//! The planned side is built here from the moves, not by the post's or the nc_check interpreter's
//! code: this is the reader's view of the file (the one custom toolpaths, the simulation of a
//! pasted program and the verifier use).
//!
//! Where the reader cannot follow the text, the test says so instead of passing quietly:
//!
//! - **G93** (the `linuxcnc-4axis` profile, inverse-time feeds, written in its preamble):
//!   `gcode_in` deliberately stops reading at the first unsupported G code
//!   (`Program::unread_from`). The test asserts that it did, at that line, naming G93; what is
//!   compared is what comes before that line (nothing: the preamble). Positions do not depend on F,
//!   so the same text is read once more with G93 words written as G94 (a copy made here; nothing
//!   in the reader or the post changes), and that is compared up to the next unsupported code
//!   (G81/G83 drilling cycles, which that profile writes).
//! - **G92 A0** (the rotary re-zero at the top and end of a program, Makera and LinuxCNC): not read
//!   either; the line is blanked in the copy that is read, and A is compared modulo 360 (it is
//!   what G92 at a whole turn changes).
//!
//! Skipped, each said in the run's output and counted: a program with a rotary parallel's Y offset
//! or a tilted pose (the reader's rotary frame refuses Y off the axis, its vise frame refuses A), a
//! custom toolpath's verbatim lines, and a machine whose axis map is not the identity (none of the
//! bundled profiles has one yet: the test says so by asserting that).

#![allow(clippy::needless_range_loop)]

use crate::nc_check;

use marcam::gcode_in::{read, Frame, Program};
use marcam::kinematics::{solve_a, to_machine};
use marcam::machine::FeedMode;
use marcam::post::{offset_poses, post_lines};
use marcam::{load_mesh, plan_with_mesh, Move, Toolpath};
use nc_check::{project_jobs, root};
use std::collections::BTreeMap;

/// What the round trip must hold to (mm, and degrees of A).
const TOL: f64 = 0.001;
/// Unknown on one side: that coordinate is not compared.
const U: f64 = f64::NAN;

/// The example projects (each of its setups' programs) and the small fixtures, posted for every
/// machine. The first group is what `nc_sanity.rs` runs; the fixtures add a probe zero on a bar's
/// feature (A origin) and a turned-over setup.
const PROJECTS: &[&str] = &[
    "examples/knob/knob.job.json",
    "examples/knob/knob.marcam.toml",
    "examples/knob/knob_parting.marcam.toml",
    "examples/knob/knob_indexed.marcam.toml",
    "examples/knob/knob_two_setups.marcam.toml",
    "examples/plate/plate.marcam.toml",
    "examples/ring/ring.marcam.toml",
    "examples/plaque/plaque.marcam.toml",
    "tests/fixtures/probe_feature/probe_bar.marcam.toml",
    "tests/fixtures/probe_feature/probe_feature.marcam.toml",
    "tests/fixtures/flip/flip_before.marcam.toml",
    "tests/fixtures/rest_export/rest_export.marcam.toml",
    "tests/fixtures/rough_flats/rough_flats.marcam.toml",
];

/// A straight piece of the planned path, (x, y, z, a) at each end; `U` where never set.
struct Seg {
    a: [f64; 4],
    b: [f64; 4],
}

/// The planned moves, in the machine's frame.
struct Planned {
    /// Each operation (and what comes before the first): its path, and its feed moves' end points.
    groups: Vec<Group>,
    rotary: bool,
}

#[derive(Default)]
struct Group {
    segs: Vec<Seg>,
    ends: Vec<[f64; 4]>,
    /// Moves of it, [first, last).
    moves: (usize, usize),
    /// Its circles may be written as arcs, within this (mm).
    arcs: f64,
    verbatim: bool,
    /// A tilted pose or a Y offset in it: the reader's frames cannot hold its lines.
    off_axis: bool,
}

/// The planned moves as the post gets them, but for the zero shifts (done in `plan_path`): a
/// rotary parallel's Y offset is the post's own pose-making (its operations are left out, but the
/// moves are as many as the file's lines say).
fn as_posted(tp: &Toolpath) -> Vec<Move> {
    if tp.moves.iter().any(|m| matches!(m, Move::YOffset { .. })) {
        offset_poses(&tp.moves, tp.ramp_angle)
    } else {
        tp.moves.clone()
    }
}

fn plan_path(tp: &Toolpath) -> Planned {
    let posted = as_posted(tp);
    let o = tp.post.as_ref().map_or([0.0; 3], |p| p.origin);
    let rotary = tp.reset_a
        || tp.post.as_ref().is_some_and(|p| p.a_origin.is_some())
        || posted.iter().any(|m| match m {
            Move::Rapid { .. } | Move::Cut { .. } | Move::Plunge { .. } => true,
            Move::Pose { axis, .. } => (axis[2] - 1.0).abs() > 1e-9,
            _ => false,
        });
    let a0 = tp.post.as_ref().and_then(|p| p.a_origin).unwrap_or(0.0);
    // (the toolpath starts at the setup's A 0; on the 4th axis the tool is on the axis, Y 0)
    let mut st = [
        U,
        if rotary { 0.0 } else { U },
        U,
        if rotary { -a0 } else { U },
    ];
    let mut a_now = st[3];
    let mut groups = vec![Group::default()];
    for (i, m) in posted.iter().enumerate() {
        let mut to = st;
        let mut feed = false;
        match m {
            Move::Operation { arcs, verbatim, .. } => {
                let g = groups.last_mut().unwrap();
                g.moves.1 = i;
                groups.push(Group {
                    moves: (i, i),
                    arcs: arcs.unwrap_or(0.0),
                    verbatim: verbatim.is_some(),
                    ..Group::default()
                });
                continue;
            }
            // (the work zero moves X, Y and Z of 3-axis moves and only X of the rotary ones; a
            // probe zero's A origin is taken off every A)
            Move::Rapid { x, r, a } => {
                x.map(|v| to[0] = v - o[0]);
                r.map(|v| to[2] = v);
                a.map(|v| to[3] = v - a0);
            }
            Move::Plunge { r, .. } => {
                to[2] = *r;
                feed = true;
            }
            Move::Cut { x, r, a, .. } => {
                to[0] = *x - o[0];
                to[1] = 0.0;
                to[2] = *r;
                to[3] = *a - a0;
                feed = true;
            }
            Move::Rapid3 { x, y, z } => {
                x.map(|v| to[0] = v - o[0]);
                y.map(|v| to[1] = v - o[1]);
                z.map(|v| to[2] = v - o[2]);
            }
            Move::Line3 { x, y, z, .. } => {
                to[..3].copy_from_slice(&[*x - o[0], *y - o[1], *z - o[2]]);
                feed = true;
            }
            Move::Pose { tip, axis, feed: f } => {
                if (axis[2] - 1.0).abs() > 1e-9 {
                    groups.last_mut().unwrap().off_axis = true;
                }
                // (an upright pose, which is all this test posts: A stays as it is)
                let Ok(a) = solve_a(*axis, if a_now.is_nan() { 0.0 } else { a_now }) else {
                    continue;
                };
                let p = to_machine([tip[0] - o[0], tip[1] - o[1], tip[2] - o[2]], a);
                to[..3].copy_from_slice(&p);
                if rotary {
                    to[3] = a;
                }
                feed = f.is_some();
            }
            _ => continue,
        }
        if !to[3].is_nan() {
            a_now = to[3];
        }
        // (an axis not set before: the tool is taken to have been there already)
        let from: [f64; 4] = std::array::from_fn(|k| if st[k].is_nan() { to[k] } else { st[k] });
        let g = groups.last_mut().unwrap();
        // (off the 4th axis in Y: the reader's rotary frame refuses it, its vise frame the A)
        if rotary && to[1].abs() > 1e-6 {
            g.off_axis = true;
        }
        g.segs.push(Seg { a: from, b: to });
        let same = g.ends.last().is_some_and(|e| {
            (0..4).all(|k| e[k].is_nan() || to[k].is_nan() || (e[k] - to[k]).abs() < 1e-9)
        });
        if feed && !same {
            g.ends.push(to);
        }
        st = to;
    }
    groups.last_mut().unwrap().moves.1 = posted.len();
    Planned { groups, rotary }
}

fn wrap(d: f64) -> f64 {
    d - 360.0 * (d / 360.0).round()
}

/// How far `p` is from the segment: (mm in X Y Z, degrees of A), at the point of the segment
/// nearest in all four. A is taken modulo 360 (a G92 at a whole turn). `U` coordinates are left
/// out.
fn off(p: &[f64; 4], s: &Seg) -> (f64, f64) {
    let mut best = (f64::INFINITY, f64::INFINITY);
    for base in [s.a[3], s.b[3]] {
        let pa = if p[3].is_nan() || base.is_nan() {
            U
        } else {
            base + wrap(p[3] - base)
        };
        let q = [p[0], p[1], p[2], pa];
        let (mut num, mut den) = (0.0, 0.0);
        for k in 0..4 {
            if q[k].is_nan() || s.a[k].is_nan() || s.b[k].is_nan() {
                continue;
            }
            let d = s.b[k] - s.a[k];
            num += (q[k] - s.a[k]) * d;
            den += d * d;
        }
        let t = if den > 0.0 {
            (num / den).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (mut d2, mut da) = (0.0, 0.0f64);
        for k in 0..4 {
            if q[k].is_nan() || s.a[k].is_nan() || s.b[k].is_nan() {
                continue;
            }
            let d = q[k] - (s.a[k] + t * (s.b[k] - s.a[k]));
            if k < 3 {
                d2 += d * d;
            } else {
                da = d.abs();
            }
        }
        let c = (d2.sqrt(), da);
        if c.0.max(c.1) < best.0.max(best.1) {
            best = c;
        }
    }
    best
}

fn within(d: (f64, f64), tol: f64) -> bool {
    d.0 <= tol + 1e-9 && d.1 <= tol + 1e-9
}

/// The reader's places of a program as 4-vectors (`U` where not yet written).
fn pts(p: &Program) -> Vec<[f64; 4]> {
    p.steps
        .iter()
        .map(|s| [s.x, s.y, s.z, s.a].map(|v| v.unwrap_or(U)))
        .collect()
}

/// `text` as the reader can follow it: the G92 re-zero lines blanked (and the line count kept);
/// with `no_g93`, G93 words written G94 (the feed words are not read, only the places).
fn readable(text: &str, no_g93: bool) -> String {
    text.lines()
        .map(|l| {
            if l.split_whitespace().next() == Some("G92") {
                String::new()
            } else if no_g93 {
                l.split(' ')
                    .map(|w| if w == "G93" { "G94" } else { w })
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// What one program's read came to.
#[derive(Default)]
struct Stats {
    bad: Vec<String>,
    /// Points the reader got that were checked on the path.
    points: usize,
    /// Planned feed end points checked as reached, and of those the ones inside an arc.
    ends: usize,
    in_arcs: usize,
    /// Operations left out (their lines are off the 4th axis or verbatim), and the line the reader
    /// stopped at.
    left_out: usize,
    unread: Option<usize>,
}

/// One program read against its plan. `no_g93`: G93 words read as G94.
fn compare(tp: &Toolpath, text: &str, lines: &[usize], no_g93: bool) -> Stats {
    let plan = plan_path(tp);
    let frame = if plan.rotary {
        Frame::Rotary
    } else {
        Frame::Three
    };
    let prog = read(&readable(text, no_g93), frame);
    let mut st = Stats {
        unread: prog.unread_from,
        ..Stats::default()
    };
    let places = pts(&prog);
    let arc_line = |ln: usize| {
        prog.lines[ln - 1]
            .split_whitespace()
            .any(|w| w == "G2" || w == "G3")
    };
    let unread = prog.unread_from.unwrap_or(usize::MAX);
    // the lines of each group: after the last of the one before, up to its own last move's
    let mut first = 1usize;
    let mut skipped_lines: Vec<std::ops::RangeInclusive<usize>> = Vec::new();
    for (gi, g) in plan.groups.iter().enumerate() {
        let last = if g.moves.1 > g.moves.0 {
            lines[g.moves.1 - 1].max(first - 1)
        } else {
            first - 1
        };
        let range = first..=last;
        first = last + 1;
        if g.verbatim || g.off_axis {
            st.left_out += 1;
            skipped_lines.push(range);
            continue;
        }
        if g.segs.is_empty() {
            continue;
        }
        let idx: Vec<usize> = (0..prog.steps.len())
            .filter(|&j| range.contains(&prog.steps[j].line))
            .collect();
        let tol_of = |j: usize| {
            TOL + if arc_line(prog.steps[j].line) {
                2.0 * g.arcs + marcam::gcode_in::ARC_TOL
            } else {
                0.0
            }
        };
        // sound: each point on the group's path (the path is walked in step with the points)
        let mut c = 0usize;
        for &j in &idx {
            if st.bad.len() >= 12 {
                break;
            }
            let mut at = c;
            while at < g.segs.len() && !within(off(&places[j], &g.segs[at]), tol_of(j)) {
                at += 1;
            }
            if at == g.segs.len() {
                if st.bad.len() < 12 {
                    let near = g
                        .segs
                        .iter()
                        .map(|s| off(&places[j], s))
                        .fold((f64::INFINITY, 0.0), |m, d| if d.0 < m.0 { d } else { m });
                    st.bad.push(format!(
                        "group {gi}: line {} ({}) {:?} is off the planned path (nearest {:.4} mm, {:.4} deg)",
                        prog.steps[j].line,
                        prog.lines[prog.steps[j].line - 1],
                        places[j],
                        near.0,
                        near.1
                    ));
                }
            } else {
                c = at;
            }
            st.points += 1;
        }
        // complete: each planned feed end point reached, in order (a group the reader stopped in
        // is not: its end is not read)
        if last >= unread {
            continue;
        }
        let mut cur = 0usize;
        for e in &g.ends {
            if st.bad.len() >= 12 {
                break;
            }
            st.ends += 1;
            let point = Seg { a: *e, b: *e };
            // the first point of the program from here on that is the end point, or (a run of
            // moves the post folded into one G2/G3) whose arc passes through it
            let hit = (cur..idx.len()).find_map(|k| {
                if within(off(&places[idx[k]], &point), TOL) {
                    return Some((k, false));
                }
                let j = idx[k];
                if k > 0 && arc_line(prog.steps[j].line) {
                    let chord = Seg {
                        a: places[idx[k - 1]],
                        b: places[j],
                    };
                    if within(
                        off(e, &chord),
                        TOL + 2.0 * g.arcs + marcam::gcode_in::ARC_TOL,
                    ) {
                        return Some((k, true));
                    }
                }
                None
            });
            match hit {
                Some((k, arc)) => {
                    cur = k;
                    st.in_arcs += arc as usize;
                }
                None => {
                    if st.bad.len() < 12 {
                        st.bad.push(format!(
                            "group {gi}: planned feed end {e:?} is not reached after step {cur}"
                        ));
                    }
                }
            }
        }
    }
    // (what the reader refused is in the groups left out, or is a problem)
    for e in &prog.errors {
        let ln: usize = e
            .strip_prefix("line ")
            .and_then(|r| r.split(':').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        if !skipped_lines.iter().any(|r| r.contains(&ln)) {
            st.bad.push(format!("the reader's error: {e}"));
        }
    }
    st
}

/// The planned toolpaths of a project's setups, with their names.
fn plans(rel: &str) -> Vec<(String, Toolpath)> {
    let f = root().join(rel);
    let mut out = Vec::new();
    for (name, job) in project_jobs(&f) {
        let mesh = load_mesh(&job, f.parent().unwrap()).unwrap();
        for tp in plan_with_mesh(&job, mesh.as_ref()).unwrap() {
            out.push((format!("{rel} {name} {}", tp.name), tp));
        }
    }
    out
}

#[test]
fn every_profile_posts_what_was_planned() {
    let machines = marcam::profiles::builtin_machines();
    assert!(
        machines.len() >= 4,
        "the bundled profiles: {}",
        machines.len()
    );
    let mut log: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let (mut points, mut ends, mut in_arcs, mut programs) = (0usize, 0usize, 0usize, 0usize);
    for rel in PROJECTS {
        let t0 = std::time::Instant::now();
        let mut all = plans(rel);
        // (and each rotary program once more with a probe zero on the bar: A 0 at A 120 of the
        // part, which the post takes off every A word)
        let zeroed: Vec<(String, Toolpath)> = all
            .iter()
            .filter(|(_, tp)| tp.moves.iter().any(|m| matches!(m, Move::Cut { .. })))
            .map(|(w, tp)| {
                let mut t = tp.clone();
                t.post.get_or_insert_with(Default::default).a_origin = Some(120.0);
                (format!("{w} (A origin 120)"), t)
            })
            .collect();
        all.extend(zeroed);
        for (what, tp) in all {
            for m in &machines {
                if !m.post.axes.is_identity() {
                    log.entry("skipped: a machine with a renamed or flipped axis".into())
                        .or_default()
                        .push(format!("{what} on {}", m.id));
                    continue;
                }
                let (text, _, lines) = post_lines(&tp, &m.post);
                let inverse = m.post.feed_mode == FeedMode::InverseTime;
                if inverse {
                    // (the reader stops at G93, naming it: that is what it is for)
                    let rotary = tp.reset_a || text.lines().any(|l| l.contains(" A"));
                    let p = read(
                        &readable(&text, false),
                        if rotary { Frame::Rotary } else { Frame::Three },
                    );
                    let at = p
                        .unread_from
                        .unwrap_or_else(|| panic!("{what} on {}: G93 read as plain feeds", m.id));
                    assert!(
                        p.warnings.iter().any(|w| w.contains("G93")),
                        "{what} on {}: {:?}",
                        m.id,
                        p.warnings
                    );
                    assert!(text.lines().nth(at - 1).is_some_and(|l| l.contains("G93")));
                    assert!(p.steps.iter().all(|s| s.line < at));
                }
                let s = compare(&tp, &text, &lines, inverse);
                programs += 1;
                if m.id == "makera-z1-4axis" || m.id == "linuxcnc-4axis" {
                    log.entry("per program".into()).or_default().push(format!(
                        "{} on {}: {} points, {} feed ends{}",
                        what,
                        m.id,
                        s.points,
                        s.ends,
                        s.unread
                            .map_or(String::new(), |l| format!(", read to line {l}"))
                    ));
                }
                points += s.points;
                ends += s.ends;
                in_arcs += s.in_arcs;
                if s.left_out > 0 {
                    log.entry(
                        "operations left out: off the 4th axis (a tilted pose, a Y offset), or verbatim".into(),
                    )
                    .or_default()
                    .push(format!("{what} on {}: {}", m.id, s.left_out));
                }
                if let Some(at) = s.unread {
                    log.entry(format!("read up to an unsupported code ({})", m.id))
                        .or_default()
                        .push(format!("{what}: line {at}"));
                }
                for b in s.bad {
                    failures.push(format!("{what} on {}: {b}", m.id));
                }
            }
        }
        eprintln!("{rel}: {:.1} s", t0.elapsed().as_secs_f64());
    }
    for (k, v) in &log {
        eprintln!("{k}: {}", v.len());
        if k.starts_with("skipped") || k.starts_with("operations") || k.starts_with("per") {
            for s in v {
                eprintln!("    {s}");
            }
        }
    }
    eprintln!("{programs} programs, {points} points read, {ends} planned feed ends reached ({in_arcs} inside arcs)");
    assert!(
        failures.is_empty(),
        "{} mismatch(es):\n{}",
        failures.len(),
        failures[..failures.len().min(30)].join("\n")
    );
    assert!(
        points > 100_000 && ends > 50_000,
        "{points} points, {ends} ends: too few"
    );
}

/// The matcher is no rubber stamp: a file with a point moved 2 microns too far, or a cut line
/// dropped, is found.
#[test]
fn the_matcher_finds_a_wrong_file() {
    let z1 = marcam::profiles::builtin_machines()
        .into_iter()
        .find(|m| m.id == "makera-z1-4axis")
        .unwrap();
    let (_, tp) = plans("examples/plate/plate.marcam.toml").remove(0);
    let (text, _, lines) = post_lines(&tp, &z1.post);
    assert!(compare(&tp, &text, &lines, false).bad.is_empty());
    let cuts: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with("G1 ") || l.starts_with("X") || l.starts_with("Y"))
        .map(|(i, _)| i)
        .collect();
    assert!(cuts.len() > 20, "{} cut lines", cuts.len());
    let at = cuts[cuts.len() / 2];
    let all: Vec<&str> = text.lines().collect();
    eprintln!("line {}: {}", at + 1, all[at]);
    // (dropped: the file goes straight to the next point, off the planned path or short of a end)
    let mut dropped = all.clone();
    dropped.remove(at);
    let s = compare(&tp, &(dropped.join("\n") + "\n"), &lines, false);
    assert!(
        !s.bad.is_empty(),
        "a dropped cut line not found: {}",
        all[at]
    );
    // (moved: the first number of the line, 0.002 on)
    let mut moved = all.clone();
    let line = moved[at].to_string();
    let w = line
        .split(' ')
        .find(|w| w.starts_with('X') || w.starts_with('Y') || w.starts_with('Z'))
        .unwrap_or_else(|| panic!("no axis word in {line}"))
        .to_string();
    let v: f64 = w[1..].parse().unwrap();
    let bumped = format!("{}{:.3}", &w[..1], v + 0.002);
    let new = line.replacen(&w, &bumped, 1);
    moved[at] = &new;
    let s = compare(&tp, &(moved.join("\n") + "\n"), &lines, false);
    assert!(!s.bad.is_empty(), "{line} -> {new} not found");
    // (and 0.0004, inside the printed digits' own error, is not)
    let ok = line.replacen(&w, &format!("{}{:.3}", &w[..1], v + 0.0004), 1);
    let mut near = all.clone();
    near[at] = &ok;
    assert!(compare(&tp, &(near.join("\n") + "\n"), &lines, false)
        .bad
        .is_empty());
}
