//! An NC file checked as a machine would run it (Mar, 2026-12-04: the impeller's flowline file had
//! no Y word, while the simulation, which plays the toolpath and not the file, was right). A
//! deliberately simple G-code interpreter of its own (not the post's or the verifier's code) runs
//! the text from an unknown machine position, the position unknown again after every tool change,
//! and:
//!
//! - **replay**: where the file puts the tool after each move's line is where the planned toolpath
//!   (what the simulation plays) has it, within the printed digits;
//! - **rules**: every axis written (X Y Z, and A in a program that turns A) before the first feed
//!   move after the start and each M6; no G1/G2/G3 without the spindle on (M3/M4 with S > 0 since
//!   the last M6 or M5) and a positive F; arcs in the plane G17/G18/G19 chose, with its centre words
//!   (I J, I K, J K), several moves on one arc on its circle in that plane; no word that is not a letter and a
//!   finite number, no letter or G/M code outside what marcam writes (metric, absolute); A turned by
//!   a rapid only at the clearance height; G92 only for A, at a whole turn, at the clearance height;
//!   a rotary program on a Makera post ends with A in [0, 360) (the wrap); the program ends with M5
//!   then M30; every axis inside the planned toolpath's extents (the file goes nowhere the plan did
//!   not).
//!
//! Used by `nc_sanity.rs` (the fast gate's subset) and `nc_sanity_full.rs`.

#![allow(dead_code, clippy::needless_range_loop, clippy::option_map_unit_fn)]

use marcam::kinematics::{solve_a, to_part};
use marcam::machine::FeedMode;
use marcam::post::{offset_poses, post_lines, shift_work_zero};
use marcam::{Job, Machine, Move, Toolpath};
use std::path::{Path, PathBuf};

/// One problem found: the 1-based line (0: the file as a whole) and what.
#[derive(Debug, Clone)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

/// What the interpreter knows after each line: the toolpath axes X, Y, Z, A (the machine's words
/// mapped back through its axis map), `None` while unknown.
pub type Pos = [Option<f64>; 4];

/// The file run line by line. `pos[i]` is the place after line `i + 1`; `motion[i]` the motion
/// mode that line ran in (0..=3, 81/83 a drilling cycle), if it moved.
pub struct Run {
    pub pos: Vec<Pos>,
    pub motion: Vec<Option<u32>>,
    /// An arc's centre, in its plane's two axes (G17 X Y, G18 X Z, G19 Y Z), and the plane (17,
    /// 18 or 19).
    pub arc_centre: Vec<Option<[f64; 2]>>,
    pub arc_plane: Vec<u32>,
    pub problems: Vec<Problem>,
}

const LETTERS: &str = "GMTSFXYZAIJKRQPHN";
const G_OK: [u32; 27] = [
    0, 1, 2, 3, 4, 17, 18, 19, 21, 43, 49, 54, 55, 56, 57, 58, 59, 64, 80, 81, 83, 90, 92, 93, 94,
    98, 99,
];

/// The words of a line, comments out; a word that is not a letter and a finite number is a problem.
fn words(line: &str) -> Result<Vec<(char, f64)>, String> {
    let mut code = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            // (LinuxCNC stops on a comment in a comment)
            '(' if depth > 0 => return Err("a comment inside a comment".into()),
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ')' => return Err("a ) with no comment open".into()),
            ';' if depth == 0 => break,
            _ if depth == 0 => code.push(c),
            _ => {}
        }
    }
    if depth != 0 {
        return Err("a comment not closed".into());
    }
    let ch: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i].is_whitespace() {
            i += 1;
            continue;
        }
        let c = ch[i].to_ascii_uppercase();
        if !LETTERS.contains(c) {
            return Err(format!("'{}' is not a word marcam writes", ch[i]));
        }
        let mut j = i + 1;
        while j < ch.len() && (ch[j].is_ascii_digit() || matches!(ch[j], '.' | '-' | '+')) {
            j += 1;
        }
        let s: String = ch[i + 1..j].iter().collect();
        // (a number as a controller reads it: digits, at most one point, a sign first)
        let ok = !s.is_empty()
            && s.chars().filter(|c| *c == '.').count() <= 1
            && s.chars().skip(1).all(|c| c != '-' && c != '+')
            && s.chars().any(|c| c.is_ascii_digit());
        match s.parse::<f64>() {
            Ok(v) if ok && v.is_finite() => out.push((c, v)),
            _ => return Err(format!("{c}{s}: not a number")),
        }
        i = j;
    }
    Ok(out)
}

/// Run `gcode` as written for `machine`. `rotary`: the program turns A (its A must be known
/// before a cut). `safe`: the clearance height (Z) rapids turn A at.
pub fn run(gcode: &str, machine: &Machine, safe: f64) -> Run {
    let rotary = gcode
        .lines()
        .any(|l| words(l).is_ok_and(|w| w.iter().any(|(c, _)| *c == letter(machine, 3))));
    let mut r = Run {
        pos: Vec::new(),
        motion: Vec::new(),
        arc_centre: Vec::new(),
        arc_plane: Vec::new(),
        problems: Vec::new(),
    };
    let mut p: Pos = [None; 4];
    let mut motion: Option<u32> = None;
    let mut feed: Option<f64> = None;
    let mut speed = 0.0;
    let mut spindle = false;
    let mut cycle: Option<(u32, f64, f64)> = None; // (81/83, bottom, R)
    let mut return_initial = true;
    // (the arcs' plane: G17 X-Y, G18 X-Z, G19 Y-Z)
    let mut plane = 17u32;
    let mut last_code = Vec::<String>::new();
    let problem = |line: usize, what: String, r: &mut Run| r.problems.push(Problem { line, what });
    for (i, line) in gcode.lines().enumerate() {
        let n = i + 1;
        let w = match words(line) {
            Ok(w) => w,
            Err(e) => {
                problem(n, format!("{e}: {line}"), &mut r);
                r.pos.push(p);
                r.motion.push(None);
                r.arc_centre.push(None);
                r.arc_plane.push(plane);
                continue;
            }
        };
        if !w.is_empty() {
            last_code.push(line.to_string());
        }
        let val = |c: char| w.iter().find(|(k, _)| *k == c).map(|(_, v)| *v);
        let gs: Vec<u32> = w
            .iter()
            .filter(|(c, _)| *c == 'G')
            .map(|(_, v)| (v * 10.0).round() as u32)
            .collect();
        let ms: Vec<u32> = w
            .iter()
            .filter(|(c, _)| *c == 'M')
            .map(|(_, v)| v.round() as u32)
            .collect();
        for g in &gs {
            if g % 10 != 0 || !G_OK.contains(&(g / 10)) {
                problem(
                    n,
                    format!("G{}: not a code marcam writes", *g as f64 / 10.0),
                    &mut r,
                );
            }
        }
        for m in &ms {
            if ![0, 1, 2, 3, 4, 5, 6, 8, 9, 30].contains(m) {
                problem(n, format!("M{m}: not a code marcam writes"), &mut r);
            }
        }
        if let Some(s) = val('S') {
            if s < 0.0 {
                problem(n, format!("S{s}"), &mut r);
            }
            speed = s;
        }
        if let Some(f) = val('F') {
            if f <= 0.0 {
                problem(n, format!("F{f}: not a positive feed"), &mut r);
            }
            feed = Some(f);
        }
        if ms.contains(&6) {
            // (the tool changed and measured: the machine anywhere, the spindle stopped)
            p = [None; 4];
            spindle = false;
        }
        if ms.contains(&5) || ms.contains(&30) || ms.contains(&2) {
            spindle = false;
        }
        if ms.contains(&3) || ms.contains(&4) {
            if speed <= 0.0 {
                problem(n, "spindle on without a speed".into(), &mut r);
            }
            spindle = speed > 0.0;
        }
        for (g, pl) in [(170, 17), (180, 18), (190, 19)] {
            if gs.contains(&g) {
                plane = pl;
            }
        }
        if gs.contains(&980) {
            return_initial = true;
        }
        if gs.contains(&990) {
            return_initial = false;
        }
        // the axis words, as toolpath axes
        let mut t: Pos = [None; 4];
        for k in 0..4 {
            if let Some(v) = val(letter(machine, k)) {
                t[k] = Some(v * machine.axes.signs[k]);
            }
        }
        let any = t.iter().any(Option::is_some);
        if gs.contains(&920) {
            // G92: only A, at a whole turn, at the clearance height
            if t[0].is_some() || t[1].is_some() || t[2].is_some() {
                problem(n, "G92 of a linear axis".into(), &mut r);
            }
            if let Some(a) = t[3] {
                // (A not known yet, at the start: it names where A is, nothing to wind)
                match p[3] {
                    None => {}
                    Some(a0) if (a0 / 360.0 - (a0 / 360.0).round()).abs() * 360.0 < 1e-6 => {}
                    _ => problem(
                        n,
                        format!("G92 A{a} with A at {:?}, not a whole turn", p[3]),
                        &mut r,
                    ),
                }
                if p[3].is_some() && p[2].is_none_or(|z| z < safe - 1e-3) {
                    problem(
                        n,
                        format!("G92 A with Z at {:?}, below the clearance", p[2]),
                        &mut r,
                    );
                }
                p[3] = Some(a);
            }
            r.pos.push(p);
            r.motion.push(None);
            r.arc_centre.push(None);
            r.arc_plane.push(plane);
            continue;
        }
        let non_motion = gs.iter().any(|g| [40, 430, 490].contains(g));
        for g in &gs {
            match g {
                0 | 10 | 20 | 30 => {
                    motion = Some(g / 10);
                    cycle = None;
                }
                800 => {
                    motion = None;
                    cycle = None;
                }
                810 | 830 => {
                    motion = Some(g / 10);
                    cycle = Some((
                        g / 10,
                        t[2].unwrap_or(f64::NAN),
                        val('R').unwrap_or(f64::NAN),
                    ));
                }
                _ => {}
            }
        }
        let mut centre = None;
        if !any || non_motion {
            r.pos.push(p);
            r.motion.push(None);
            r.arc_centre.push(None);
            r.arc_plane.push(plane);
            continue;
        }
        let Some(m) = motion else {
            problem(n, "axis words with no motion mode".into(), &mut r);
            r.pos.push(p);
            r.motion.push(None);
            r.arc_centre.push(None);
            r.arc_plane.push(plane);
            continue;
        };
        let feed_move = m != 0;
        if feed_move {
            let need = if rotary { 4 } else { 3 };
            let missing: String = (0..need)
                .filter(|&k| p[k].is_none())
                .map(|k| ['X', 'Y', 'Z', 'A'][k])
                .collect();
            if !missing.is_empty() {
                problem(
                    n,
                    format!(
                        "a cut with {missing} not yet written since the start or the tool change"
                    ),
                    &mut r,
                );
            }
            if !spindle {
                problem(n, "a cut with the spindle off".into(), &mut r);
            }
            if feed.is_none_or(|f| f <= 0.0) {
                problem(n, "a cut with no feed".into(), &mut r);
            }
        }
        let mut q = p;
        match m {
            81 | 83 => {
                // a hole: at X Y, down to its bottom and back to R or where it started
                let (_, _bottom, rr) = cycle.unwrap_or((m, f64::NAN, f64::NAN));
                q[0] = t[0].or(p[0]);
                q[1] = t[1].or(p[1]);
                let start = p[2];
                q[2] = Some(if return_initial {
                    start.map_or(rr, |z| z.max(rr))
                } else {
                    rr
                });
            }
            2 | 3 => {
                // (the plane's two axes and their centre words: G17 X Y by I J, G18 X Z by I K,
                // G19 Y Z by J K)
                let (u, v, cu, cv) = match plane {
                    18 => (0, 2, 'I', 'K'),
                    19 => (1, 2, 'J', 'K'),
                    _ => (0, 1, 'I', 'J'),
                };
                let (ii, jj) = (val(cu), val(cv));
                if ii.is_none() && jj.is_none() {
                    problem(
                        n,
                        format!("an arc in G{plane} without {cu} or {cv}"),
                        &mut r,
                    );
                }
                if let (Some(x0), Some(y0)) = (p[u], p[v]) {
                    centre = Some([x0 + ii.unwrap_or(0.0), y0 + jj.unwrap_or(0.0)]);
                }
                for k in 0..4 {
                    q[k] = t[k].or(p[k]);
                }
            }
            _ => {
                for k in 0..4 {
                    q[k] = t[k].or(p[k]);
                }
            }
        }
        // A turned by a rapid only up at the clearance height
        if m == 0 && rotary {
            if let (Some(a0), Some(a1)) = (p[3], q[3]) {
                if (a1 - a0).abs() > 1e-6 {
                    let low = [p[2], q[2]]
                        .into_iter()
                        .map(|z| z.unwrap_or(f64::NEG_INFINITY))
                        .fold(f64::INFINITY, f64::min);
                    // (off the axis in Y the tip of a ball over it is a little lower: its
                    // distance from the axis is what clears the stock)
                    let yy = [p[1], q[1]]
                        .map(|y| y.unwrap_or(0.0).abs())
                        .iter()
                        .cloned()
                        .fold(0.0, f64::max);
                    if low.hypot(yy) < safe - 1e-3 {
                        problem(
                            n,
                            format!(
                                "A turned by a rapid at Z {low:.3}, below the clearance {safe:.3}"
                            ),
                            &mut r,
                        );
                    }
                }
            }
        }
        p = q;
        r.pos.push(p);
        r.motion.push(Some(m));
        r.arc_centre.push(centre);
        r.arc_plane.push(plane);
    }
    // the end: the spindle stopped, the program ended; a rotary program wound back into a turn
    let tail: Vec<&String> = last_code.iter().rev().take(4).collect();
    if !tail
        .first()
        .is_some_and(|l| l.contains("M30") || l.contains("M2"))
    {
        r.problems.push(Problem {
            line: 0,
            what: "the program does not end with M30".into(),
        });
    }
    if !tail.iter().any(|l| l.contains("M5")) {
        r.problems.push(Problem {
            line: 0,
            what: "the spindle is not stopped (M5) at the end".into(),
        });
    }
    if rotary && machine.reset_rotary.is_some() && machine.feed_mode != FeedMode::InverseTime {
        if let Some(a) = p[3] {
            if !(-1e-6..360.0).contains(&a) {
                r.problems.push(Problem {
                    line: 0,
                    what: format!("the program ends with A at {a}, not wound back into a turn"),
                });
            }
        }
    }
    r
}

fn letter(m: &Machine, k: usize) -> char {
    m.axes.letters[k]
        .chars()
        .next()
        .unwrap_or('?')
        .to_ascii_uppercase()
}

/// `tp` as the post writes it: its work zero moved, its tool off the axis.
fn as_posted(tp: &Toolpath) -> Toolpath {
    let mut t = match tp.post.as_ref().map(|p| p.origin) {
        Some(o) if o != [0.0; 3] => shift_work_zero(tp, o),
        _ => tp.clone(),
    };
    if t.moves.iter().any(|m| matches!(m, Move::YOffset { .. })) {
        t.moves = offset_poses(&t.moves, t.ramp_angle);
    }
    t
}

/// The planned moves' extents in X, Y, Z (the machine's frame).
fn extents(tp: &Toolpath) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut put = |k: usize, v: f64| {
        lo[k] = lo[k].min(v);
        hi[k] = hi[k].max(v);
    };
    let mut a_now = 0.0;
    put(2, tp.safe_r);
    for m in &tp.moves {
        match *m {
            Move::Rapid { x, r, a } => {
                x.map(|v| put(0, v));
                r.map(|v| put(2, v));
                if let Some(a) = a {
                    a_now = a;
                }
            }
            Move::Plunge { r, .. } => put(2, r),
            Move::Cut { x, r, a, .. } => {
                put(0, x);
                put(1, 0.0);
                put(2, r);
                a_now = a;
            }
            Move::Rapid3 { x, y, z } => {
                x.map(|v| put(0, v));
                y.map(|v| put(1, v));
                z.map(|v| put(2, v));
            }
            Move::Line3 { x, y, z, .. } => {
                put(0, x);
                put(1, y);
                put(2, z);
            }
            Move::Pose { tip, axis, .. } => {
                if let Ok(a) = solve_a(axis, a_now) {
                    a_now = a;
                    let m = marcam::kinematics::to_machine(tip, a);
                    for k in 0..3 {
                        put(k, m[k]);
                    }
                }
            }
            Move::Operation {
                cycle: Some(ref c), ..
            } => {
                for p in &c.points {
                    put(0, p[0]);
                    put(1, p[1]);
                }
                put(2, c.bottom);
                put(2, c.r);
                put(2, c.safe);
            }
            _ => {}
        }
    }
    // (Y 0 where nothing put it elsewhere: the axis, or the post's first move)
    put(1, 0.0);
    (lo, hi)
}

/// `tp` posted for `machine` and run: the rules, and the replay against the planned moves. Every
/// problem found.
pub fn check(tp: &Toolpath, machine: &Machine) -> Vec<Problem> {
    let (text, _, lines) = post_lines(tp, machine);
    check_text(tp, machine, &text, &lines)
}

/// [`check`] of a given text (`lines`: each move's line, as `post_lines` says).
pub fn check_text(tp: &Toolpath, machine: &Machine, text: &str, lines: &[usize]) -> Vec<Problem> {
    let text = text.to_string();
    let posted = as_posted(tp);
    let r = run(&text, machine, posted.safe_r);
    let mut out = r.problems.clone();
    assert_eq!(
        lines.len(),
        posted.moves.len(),
        "{}: a line for every move",
        tp.name
    );
    let q = 0.5 * 10f64.powi(-(machine.decimals as i32));
    let tol = 2.0 * q + 1e-9;
    // the ops written as their own lines (a drilling cycle, a custom toolpath as given): not replayed
    let mut own = false;
    let mut a_now = 0.0f64;
    let (lo, hi) = extents(&posted);
    for (i, mv) in posted.moves.iter().enumerate() {
        let line = lines[i];
        if let Move::Operation {
            cycle, verbatim, ..
        } = mv
        {
            own = (cycle.is_some() && machine.canned_cycles && machine.axes.is_identity())
                || verbatim.is_some();
            continue;
        }
        if own || line == 0 {
            continue;
        }
        let at = r.pos[line - 1];
        let mode = r.motion[line - 1];
        let last_on_line = lines.get(i + 1).is_none_or(|&l| l != line);
        let mut bad = |what: String| {
            out.push(Problem {
                line,
                what: format!("move {i} ({mv:?}): {what}"),
            })
        };
        // (several moves written as one arc: those along it are on its circle)
        if matches!(mode, Some(2 | 3)) && !last_on_line {
            // (the move's place in the arc's plane: a 3-axis move's X Y (G17); a rotary cut's X
            // and its radius, the machine's X Z (G18, at one A))
            let plane = r.arc_plane[line - 1];
            let (u, v) = match plane {
                18 => (0, 2),
                19 => (1, 2),
                _ => (0, 1),
            };
            let along = match (mv, plane) {
                (Move::Line3 { x, y, .. }, 17) => Some([*x, *y]),
                (Move::Line3 { x, z, .. }, 18) => Some([*x, *z]),
                (Move::Line3 { y, z, .. }, 19) => Some([*y, *z]),
                (Move::Cut { x, r: rr, .. }, 18) => Some([*x, *rr]),
                _ => None,
            };
            if let (Some(q), Some(c), Some(pu), Some(pv)) =
                (along, r.arc_centre[line - 1], at[u], at[v])
            {
                let rad = (pu - c[0]).hypot(pv - c[1]);
                if ((q[0] - c[0]).hypot(q[1] - c[1]) - rad).abs() > 0.01 {
                    bad(format!(
                        "not on the G{plane} arc written for it (centre {c:?}, radius {rad:.4})"
                    ));
                }
            } else if along.is_none() {
                bad(format!("a move on a G{plane} arc this check cannot place"));
            }
            continue;
        }
        let near = |k: usize, want: f64| at[k].is_some_and(|v| (v - want).abs() <= tol);
        match *mv {
            Move::Rapid { x, r: rr, a } => {
                for (k, v) in [(0, x), (2, rr), (3, a)] {
                    if let Some(v) = v {
                        if !near(k, v) {
                            bad(format!("axis {k} at {:?}, planned {v}", at[k]));
                        }
                    }
                }
                if let Some(a) = a {
                    a_now = a;
                }
            }
            Move::Plunge { r: rr, .. } => {
                if !near(2, rr) {
                    bad(format!("Z at {:?}, planned {rr}", at[2]));
                }
            }
            Move::Cut { x, r: rr, a, .. } => {
                for (k, v) in [(0, x), (2, rr), (3, a)] {
                    if !near(k, v) {
                        bad(format!("axis {k} at {:?}, planned {v}", at[k]));
                    }
                }
                // (on the rotation axis: no Y offset in these moves)
                if !near(1, 0.0) {
                    bad(format!(
                        "Y at {:?}, the rotary moves are on the axis",
                        at[1]
                    ));
                }
                a_now = a;
            }
            Move::Rapid3 { x, y, z } => {
                for (k, v) in [(0, x), (1, y), (2, z)] {
                    if let Some(v) = v {
                        if !near(k, v) {
                            bad(format!("axis {k} at {:?}, planned {v}", at[k]));
                        }
                    }
                }
            }
            Move::Line3 { x, y, z, .. } => {
                for (k, v) in [(0, x), (1, y), (2, z)] {
                    if !near(k, v) {
                        bad(format!("axis {k} at {:?}, planned {v}", at[k]));
                    }
                }
            }
            Move::Pose { tip, axis, .. } => {
                // in the part's frame: the tip the file puts the tool at, the tool's direction
                let Ok(a) = solve_a(axis, a_now) else {
                    continue;
                };
                a_now = a;
                let (Some(x), Some(y), Some(z), Some(fa)) = (at[0], at[1], at[2], at[3]) else {
                    bad(format!("the tool's place not all known: {at:?}"));
                    continue;
                };
                let got = to_part([x, y, z], fa);
                let d = ((got[0] - tip[0]).powi(2)
                    + (got[1] - tip[1]).powi(2)
                    + (got[2] - tip[2]).powi(2))
                .sqrt();
                let dir = to_part([0.0, 0.0, 1.0], fa);
                let n = (axis[0].powi(2) + axis[1].powi(2) + axis[2].powi(2)).sqrt();
                let dot = (dir[0] * axis[0] + dir[1] * axis[1] + dir[2] * axis[2]) / n;
                if d > 3.0 * tol + 1e-4 * tip[1].hypot(tip[2]) || dot < 1.0 - 1e-6 {
                    bad(format!(
                        "the tip {d:.4} mm off the planned one (direction {dot:.7})"
                    ));
                }
            }
            _ => {}
        }
    }
    // the file goes nowhere the plan did not (X, Y, Z: within the printed digits)
    for (n, p) in r.pos.iter().enumerate() {
        if r.motion[n].is_none() {
            continue;
        }
        for k in 0..3 {
            if let Some(v) = p[k] {
                if lo[k].is_finite() && (v < lo[k] - 2.0 * tol || v > hi[k] + 2.0 * tol) {
                    out.push(Problem {
                        line: n + 1,
                        what: format!("axis {k} at {v}, outside the planned {}..{}", lo[k], hi[k]),
                    });
                }
            }
        }
    }
    out
}

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The jobs of a project file (or a 0.1 job).
pub fn project_jobs(file: &Path) -> Vec<(String, Job)> {
    let d = file.parent().unwrap().to_path_buf();
    let text = std::fs::read_to_string(file).unwrap();
    if file.extension().is_some_and(|e| e == "json") && !text.contains("schema_version") {
        return vec![(String::new(), Job::from_json(&text).unwrap())];
    }
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&text, &libs, &|s| s.load(&d).ok()).unwrap()
}

/// Each program, each of its operations exported by itself (as the app's NC exports), and (with
/// two or more) the first two together.
pub fn files(tps: &[Toolpath]) -> Vec<Toolpath> {
    let mut out: Vec<Toolpath> = tps.to_vec();
    let ids: Vec<u32> = tps
        .iter()
        .flat_map(|t| t.moves.iter())
        .filter_map(|m| match m {
            Move::Operation { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    for id in &ids {
        if let Some(t) = marcam::export::splice(tps, &|k| k == *id, &format!("export_op{id}")) {
            out.push(t);
        }
    }
    if ids.len() >= 2 {
        let two = [ids[0], ids[1]];
        if let Some(t) = marcam::export::splice(tps, &|k| two.contains(&k), "export_first_two") {
            out.push(t);
        }
    }
    out
}

/// Every file of `tps` checked on every built-in machine; how many files.
pub fn check_all(what: &str, tps: &[Toolpath]) -> usize {
    let mut n = 0;
    let mut found = Vec::new();
    for m in marcam::profiles::builtin_machines() {
        for tp in files(tps) {
            for p in check(&tp, &m.post) {
                found.push(format!("{what} / {} on {}: {p}", tp.name, m.id));
            }
            n += 1;
        }
    }
    assert!(
        found.is_empty(),
        "{} problem(s), the first ones:\n{}",
        found.len(),
        found[..found.len().min(20)].join("\n")
    );
    n
}
