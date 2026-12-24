//! Reading G-code someone else wrote (a custom toolpath: an AI through MCP, a person's
//! Python script, another CAM) into steps marcam plans, simulates, checks and posts like its
//! own moves.
//!
//! What it reads: G0 G1 G2 G3 (arcs in G17/G18/G19, by I J K or R, helical too; by I J K with
//! no X Y Z word a full circle), G90 G91, G20 G21, F, S, A, M3 M4 M5, T and M6, the work
//! offsets G54..G59 (taken as the setup's WCS), G4 (a dwell: no motion), the harmless modal
//! codes (G40 G49 G64 G80 G94 G17..G19 and the like), comments `( )` and `;`, block numbers
//! `N`, `O` names and `%`. Everything else is a warning with its line number: nothing is
//! dropped silently. A word or M code that is not read is left out. A G code that is not read
//! (inverse time G93, a canned cycle, G53, G28, absolute arc centres G90.1, ...) changes what
//! the lines after it mean or where the machine is, so the program is not read from that line
//! on ([`Program::unread_from`]): it is not simulated or checked past it, and the warning says
//! so.
//!
//! Frames: on a vise (3-axis) X Y Z are the setup's work coordinates (the tool tip). On the
//! 4th axis, as the posts write it: X along the bar, Z the radius from the axis, A degrees
//! about +X; Y must stay 0 (moves off the axis are refused, and arcs that leave it between their
//! ends: those of G17 and G19).

use std::fmt::Write as _;

/// Which setup the program is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// A vise (or any 3-axis setup): X Y Z, the tool along +Z.
    Three,
    /// The 4th axis: X along the bar, Z the radius, A about +X.
    Rotary,
}

/// One motion read from the program: where it goes (every axis known so far, `None` until
/// first given), a rapid or a feed, and the line it came from (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub line: usize,
    pub rapid: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub a: Option<f64>,
    /// mm/min (a feed move's; None for rapids, or a feed move before any F).
    pub feed: Option<f64>,
}

/// A program read: its motion, the tools and spindle speeds it names, and what it could not
/// read (`line N: ...`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub steps: Vec<Step>,
    /// T words, in order (each once).
    pub tools: Vec<u32>,
    /// S words, in order (each once).
    pub speeds: Vec<f64>,
    /// Where the program changes tool: (index into `steps` of the first move made with it,
    /// the T number). An `M6` takes the last T word before it (or on its line); a program with
    /// no `M6` at all takes each T word as a change (some posts write only that).
    pub tool_changes: Vec<(usize, u32)>,
    pub warnings: Vec<String>,
    /// Errors: the program can't be planned as it is (a move off the 4th axis, a feed move
    /// before the position is known, an arc that doesn't close).
    pub errors: Vec<String>,
    /// The program's lines, as given.
    pub lines: Vec<String>,
    /// The line (1-based) of a G code that is not read: nothing from that line on is in
    /// `steps` (see `warnings`).
    pub unread_from: Option<usize>,
}

/// How finely arcs become lines: the most a chord strays from the arc (mm).
pub const ARC_TOL: f64 = 0.002;

/// The most steps a program's arcs of more than [`ARC_ORDINARY_RADIUS`] may become: this many,
/// and [`ARC_STEPS_PER_BYTE`] more for each byte of the program (a full circle of a very large
/// radius is over 6,000 steps from a line of 14 bytes, and no machine turns it). The arc that
/// would pass it ends the reading at its line ([`Program::unread_from`], a warning).
pub const ARC_STEPS: usize = 200_000;

/// The most steps a program's other arcs may become (those a machine turns: a radius of
/// [`ARC_ORDINARY_RADIUS`] at most), counted apart from the larger ones: this many, and
/// [`ARC_STEPS_ORDINARY_PER_BYTE`] more for each byte. Above a real program's: 5,000 helical
/// turns of 30 mm radius, each a line of 13 bytes, are 1,365,000 steps (21 a byte); a pocket
/// of 8,000 circles up to 200 mm, 308 KiB, is 3,764,440 (12 a byte). Past it the reading ends
/// as for [`ARC_STEPS`].
pub const ARC_STEPS_ORDINARY: usize = 2_000_000;

/// See [`ARC_STEPS`].
pub const ARC_STEPS_PER_BYTE: usize = 4;

/// See [`ARC_STEPS_ORDINARY`].
pub const ARC_STEPS_ORDINARY_PER_BYTE: usize = 8;

/// The largest radius (mm) of an arc counted as an ordinary one ([`ARC_STEPS_ORDINARY`]): a
/// full circle of it is 1,571 steps.
pub const ARC_ORDINARY_RADIUS: f64 = 1000.0;

/// What an arc was unrolled to.
enum Unrolled {
    Points(Vec<[Option<f64>; 4]>),
    /// More points than there is room for (none is made): of the arcs over
    /// [`ARC_ORDINARY_RADIUS`] (`large`), or of the others.
    Over {
        large: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Plane {
    Xy,
    Zx,
    Yz,
}

/// Read `text` for `frame`.
pub fn read(text: &str, frame: Frame) -> Program {
    let mut p = Program {
        lines: text.lines().map(str::to_string).collect(),
        ..Program::default()
    };
    // modal state
    let mut motion: Option<u8> = None;
    let mut absolute = true;
    let mut inch = false;
    let mut plane = Plane::Xy;
    let mut feed: Option<f64> = None;
    let mut pos: [Option<f64>; 4] = [None; 4];
    let mut offset_noted = false;
    let mut ended = false;
    // tool changes: T words with where they stand, and the M6s with the tool each takes
    let mut pending_t: Option<u32> = None;
    let mut bare_t: Vec<(usize, u32)> = Vec::new();
    let mut m6: Vec<(usize, u32)> = Vec::new();
    // what the arcs may still become: the ordinary ones, and those of a larger radius (see
    // ARC_STEPS_ORDINARY, ARC_STEPS)
    let arc_steps = [
        ARC_STEPS_ORDINARY.saturating_add(text.len().saturating_mul(ARC_STEPS_ORDINARY_PER_BYTE)),
        ARC_STEPS.saturating_add(text.len().saturating_mul(ARC_STEPS_PER_BYTE)),
    ];
    let mut arc_room = arc_steps;
    for (n, raw) in text.lines().enumerate() {
        let ln = n + 1;
        let (words, bad) = words(raw);
        if let Some(b) = bad {
            p.warnings.push(format!("line {ln}: {b}"));
            continue;
        }
        if words.is_empty() {
            continue;
        }
        if ended {
            p.warnings.push(format!(
                "line {ln}: after the program's end (M2/M30): not read"
            ));
            continue;
        }
        let mut axis: [Option<f64>; 4] = [None; 4];
        let (mut ijk, mut rword): ([Option<f64>; 3], Option<f64>) = ([None; 3], None);
        let mut dwell = false;
        let mut new_motion: Option<u8> = None;
        // modal G codes first (units and distance mode apply to this line's words)
        for (l, v) in &words {
            if *l != 'G' {
                continue;
            }
            match g_code(*v) {
                Some(20) => inch = true,
                Some(21) => inch = false,
                Some(90) => absolute = true,
                Some(91) => absolute = false,
                Some(17) => plane = Plane::Xy,
                Some(18) => plane = Plane::Zx,
                Some(19) => plane = Plane::Yz,
                Some(c @ 0..=3) => new_motion = Some(c as u8),
                Some(4) => dwell = true,
                Some(54..=59) => {
                    if !offset_noted {
                        p.warnings.push(format!(
                            "line {ln}: G{} read as the setup's work offset (its WCS)",
                            v
                        ));
                        offset_noted = true;
                    }
                }
                // harmless: cancel cutter and length compensation, cycles; feed per minute;
                // path control; length compensation (the machine's lengths)
                Some(40 | 43 | 49 | 61 | 64 | 80 | 94) => {}
                // (arc centres from the arc's start: what is read anyway)
                None if (*v - 91.1).abs() < 1e-9 => {}
                _ => {
                    // (decimal codes like G90.1 and anything else: not read. What the lines
                    // after it mean (G93's F, a cycle's holes, G90.1's centres) or where the
                    // machine is (G53, G28) is not what is held here: they are not read as
                    // plain moves)
                    if p.unread_from.is_none() {
                        p.warnings.push(format!(
                            "line {ln}: G{} not supported: the program is not read from this line on (not simulated or checked)",
                            fmt_num(*v)
                        ));
                        p.unread_from = Some(ln);
                    }
                }
            }
        }
        if p.unread_from.is_some() {
            break;
        }
        let scale = if inch { 25.4 } else { 1.0 };
        let mut has_m6 = false;
        for (l, v) in &words {
            match l {
                'G' => {}
                'X' => axis[0] = Some(*v * scale),
                'Y' => axis[1] = Some(*v * scale),
                'Z' => axis[2] = Some(*v * scale),
                'A' => axis[3] = Some(*v),
                'I' => ijk[0] = Some(*v * scale),
                'J' => ijk[1] = Some(*v * scale),
                'K' => ijk[2] = Some(*v * scale),
                'R' => rword = Some(*v * scale),
                'F' => feed = Some(*v * scale),
                'S' => {
                    if !p.speeds.contains(v) {
                        p.speeds.push(*v);
                    }
                }
                'T' => {
                    let t = *v as u32;
                    if !p.tools.contains(&t) {
                        p.tools.push(t);
                    }
                    pending_t = Some(t);
                    bare_t.push((p.steps.len(), t));
                }
                'M' => match *v as i64 {
                    6 => has_m6 = true,
                    // spindle on (M4: reverse, read as on), off, coolant,
                    // optional and program stops
                    3 | 5 | 7 | 8 | 9 | 0 | 1 => {}
                    4 => p
                        .warnings
                        .push(format!("line {ln}: M4 (reverse spindle) read as M3")),
                    2 | 30 => ended = true,
                    m => p
                        .warnings
                        .push(format!("line {ln}: M{m} not supported: ignored")),
                },
                'N' | 'O' | 'H' | 'D' => {}
                'P' if dwell => {}
                c => p.warnings.push(format!(
                    "line {ln}: word {c}{} not supported: ignored",
                    fmt_num(*v)
                )),
            }
        }
        if has_m6 {
            match pending_t {
                Some(t) => m6.push((p.steps.len(), t)),
                None => p
                    .warnings
                    .push(format!("line {ln}: M6 with no T word before it: not read")),
            }
        }
        if let Some(m) = new_motion {
            motion = Some(m);
        }
        let moves_axes = axis.iter().any(Option::is_some);
        // (an arc's words with no axis word, under G2 or G3: a full circle when they are its
        // centre. Under G0 or G1, or with a dwell, they are no motion)
        let arc_words = matches!(motion, Some(2 | 3))
            && !dwell
            && (rword.is_some() || ijk.iter().any(Option::is_some));
        if dwell || !(moves_axes || arc_words) {
            continue;
        }
        if !moves_axes && rword.is_some() {
            // (which of the circles of that radius through the point is not said: controllers
            // refuse it)
            p.warnings.push(format!(
                "line {ln}: G{} with R and no X, Y or Z: a full circle is written with its centre (I J K), not its radius: not read",
                motion.unwrap_or(2)
            ));
            continue;
        }
        let Some(m) = motion else {
            p.warnings.push(format!(
                "line {ln}: axis words with no G0/G1/G2/G3 yet: not read"
            ));
            continue;
        };
        // the target (with no axis word, an arc by its centre: where it starts, a full circle)
        let mut target = pos;
        for k in 0..4 {
            if let Some(v) = axis[k] {
                target[k] = Some(if absolute {
                    v
                } else {
                    match pos[k] {
                        Some(cur) => cur + v,
                        None => {
                            p.errors.push(format!(
                                "line {ln}: an incremental {} before its position is known",
                                ['X', 'Y', 'Z', 'A'][k]
                            ));
                            v
                        }
                    }
                });
            }
        }
        // (the 4th axis: the tool on the axis's plane, Y 0)
        if frame == Frame::Rotary {
            if let Some(y) = target[1] {
                if y.abs() > 1e-6 {
                    p.errors.push(format!(
                        "line {ln}: Y{} is off the 4th axis: a custom toolpath on it moves in X, Z (the radius) and A only",
                        fmt_num(y)
                    ));
                    continue;
                }
            }
        } else if let Some(a) = target[3] {
            if a.abs() > 1e-9 {
                p.errors.push(format!(
                    "line {ln}: A{} on a vise setup (no rotary axis)",
                    fmt_num(a)
                ));
                continue;
            }
        }
        match m {
            0 | 1 => {
                if m == 1 && feed.is_none() {
                    p.warnings.push(format!(
                        "line {ln}: G1 with no F yet: the operation's feed is used"
                    ));
                }
                p.steps
                    .push(step(ln, m == 0, target, if m == 1 { feed } else { None }));
            }
            _ => {
                if ijk.iter().all(Option::is_none) && rword.is_none() {
                    p.errors.push(format!("line {ln}: G{m} with no I/J/K or R"));
                    continue;
                }
                if axis[3].is_some() && target[3] != pos[3] {
                    p.errors
                        .push(format!("line {ln}: A changes along an arc: not supported"));
                    continue;
                }
                if !moves_axes {
                    if let Some(why) = centre_only_circle_refused(m, &pos, plane, ijk) {
                        p.errors.push(format!("line {ln}: {why}"));
                        continue;
                    }
                }
                // (the 4th axis: the whole arc on Y 0, not its end only)
                let on_axis = frame == Frame::Rotary;
                match arc(
                    &pos,
                    &target,
                    plane,
                    m == 2,
                    ijk,
                    rword,
                    on_axis,
                    &mut arc_room,
                ) {
                    Ok(Unrolled::Points(points)) => {
                        for q in points {
                            p.steps.push(step(ln, false, q, feed));
                        }
                    }
                    Ok(Unrolled::Over { large }) => {
                        // (as after a G code that is not read: the program up to here)
                        let (which, most, base, a_byte) = if large {
                            (
                                format!(" of more than {ARC_ORDINARY_RADIUS} mm radius"),
                                arc_steps[1],
                                ARC_STEPS,
                                ARC_STEPS_PER_BYTE,
                            )
                        } else {
                            (
                                String::new(),
                                arc_steps[0],
                                ARC_STEPS_ORDINARY,
                                ARC_STEPS_ORDINARY_PER_BYTE,
                            )
                        };
                        p.warnings.push(format!(
                            "line {ln}: the program's arcs{which} are more than {most} steps of lines ({base}, and {a_byte} for each byte of the program): the program is not read from this line on (not simulated or checked)"
                        ));
                        p.unread_from = Some(ln);
                        break;
                    }
                    Err(e) => {
                        p.errors.push(format!("line {ln}: {e}"));
                        continue;
                    }
                }
            }
        }
        pos = target;
    }
    // (the tool changes, each once in a row: a T repeated is no change)
    let mut changes = if m6.is_empty() { bare_t } else { m6 };
    changes.dedup_by_key(|c| c.1);
    p.tool_changes = changes;
    p
}

fn step(line: usize, rapid: bool, t: [Option<f64>; 4], feed: Option<f64>) -> Step {
    Step {
        line,
        rapid,
        x: t[0],
        y: t[1],
        z: t[2],
        a: t[3],
        feed,
    }
}

/// THE POLICY for a full circle written by its centre only (G2 or G3 with I J K and no X Y Z
/// word; review item A15) that can't be read. Both cases are in this one function:
///
/// 1. before the position is known in the arc's plane (there is no start to turn about);
/// 2. no centre word in the active plane (`G2 K5` in G17: the centre is the start, radius 0).
///
/// Each is an **error** (`Some`: what is wrong, to be said with its line), which stops the
/// program from being planned, as an arc written with its end is stopped for the same
/// (`an arc before X is known`, `an arc of radius 0`). Before A15 these lines were left out
/// with no word. The alternative is warn-and-skip (a warning with its line, the tool stays
/// where it is and the rest is read, as [`read`] does for `G2 R10` with no end): to change
/// to it, push what this returns to the warnings there, not the errors.
///
/// A centre word out of the plane beside one in it (`G2 I5 K5` in G17) is not refused: the
/// K is not looked at, as in an arc written with its end.
fn centre_only_circle_refused(
    m: u8,
    pos: &[Option<f64>; 4],
    plane: Plane,
    ijk: [Option<f64>; 3],
) -> Option<String> {
    const AXES: [char; 3] = ['X', 'Y', 'Z'];
    const WORDS: [char; 3] = ['I', 'J', 'K'];
    // (the plane's two axes, as indices into XYZ and IJK, and its G code)
    let (u, v, g) = match plane {
        Plane::Xy => (0, 1, 17),
        Plane::Zx => (2, 0, 18),
        Plane::Yz => (1, 2, 19),
    };
    let (first, second) = (u.min(v), u.max(v));
    if let Some(k) = [first, second].into_iter().find(|&k| pos[k].is_none()) {
        return Some(format!(
            "G{m} with its centre and no X, Y or Z (a full circle) before {} is known",
            AXES[k]
        ));
    }
    if ijk[u].is_none() && ijk[v].is_none() {
        let given: Vec<String> = (0..3)
            .filter(|&k| ijk[k].is_some())
            .map(|k| WORDS[k].to_string())
            .collect();
        return Some(format!(
            "G{m} with {} and no {} or {} in G{g}: a full circle's centre is written in the arc's plane",
            given.join(" "),
            WORDS[first],
            WORDS[second]
        ));
    }
    None
}

/// The points along an arc from `from` to `to` (both its ends known in the plane's axes),
/// clockwise (`cw`) about the centre given by `ijk` (from the start, incremental) or by the
/// radius `r` (negative: the larger arc); the plane's normal axis (and A) moves linearly
/// (a helix). The last point is `to`. The points are taken from `room`: the ordinary arcs'
/// (its first) or, for a radius over [`ARC_ORDINARY_RADIUS`], the larger arcs'; an arc of
/// more points than are left there is [`Unrolled::Over`] (none is made). With `on_axis` (the
/// 4th axis) an arc that leaves Y 0 anywhere along it is an error, as a line to that Y is:
/// in G17 and G19 Y is one of the circle's own axes, so all but the flattest do.
#[allow(clippy::too_many_arguments)]
fn arc(
    from: &[Option<f64>; 4],
    to: &[Option<f64>; 4],
    plane: Plane,
    cw: bool,
    ijk: [Option<f64>; 3],
    r: Option<f64>,
    on_axis: bool,
    room: &mut [usize; 2],
) -> Result<Unrolled, String> {
    // the plane's axes (u, v) and the normal (w), as indices into XYZ, and the centre words
    let (u, v, w, iu, iv) = match plane {
        Plane::Xy => (0, 1, 2, 0, 1),
        // G18: Z X, the arc turned from Z towards X
        Plane::Zx => (2, 0, 1, 2, 0),
        Plane::Yz => (1, 2, 0, 1, 2),
    };
    let need = |k: usize, at: &[Option<f64>; 4]| {
        at[k].ok_or_else(|| format!("an arc before {} is known", ['X', 'Y', 'Z'][k]))
    };
    let (su, sv) = (need(u, from)?, need(v, from)?);
    let (eu, ev) = (need(u, to)?, need(v, to)?);
    // cw as seen from the normal's positive side (G2 in G17: clockwise looking down -Z)
    let (cu, cv) = if let Some(rad) = r {
        let (dx, dy) = (eu - su, ev - sv);
        let d = (dx * dx + dy * dy).sqrt();
        if d < 1e-9 {
            return Err("an R arc whose ends are the same point".into());
        }
        let h2 = rad * rad - d * d / 4.0;
        if h2 < -1e-6 {
            return Err(format!("R{} is too small for the arc's ends", fmt_num(rad)));
        }
        let h = h2.max(0.0).sqrt();
        let (mx, my) = (su + dx / 2.0, sv + dy / 2.0);
        // the centre to the right of the chord for a cw minor arc
        let side = if cw == (rad > 0.0) { 1.0 } else { -1.0 };
        (mx + side * h * dy / d, my - side * h * dx / d)
    } else {
        (su + ijk[iu].unwrap_or(0.0), sv + ijk[iv].unwrap_or(0.0))
    };
    let rs = ((su - cu).powi(2) + (sv - cv).powi(2)).sqrt();
    let re = ((eu - cu).powi(2) + (ev - cv).powi(2)).sqrt();
    if rs < 1e-9 {
        return Err("an arc of radius 0".into());
    }
    if (rs - re).abs() > 0.01_f64.max(rs * 1e-4) {
        return Err(format!(
            "the arc's ends are {} and {} from its centre: not one circle",
            fmt_num(rs),
            fmt_num(re)
        ));
    }
    let a0 = (sv - cv).atan2(su - cu);
    let a1 = (ev - cv).atan2(eu - cu);
    let tau = std::f64::consts::TAU;
    let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
    if sweep <= 1e-9 {
        sweep += tau; // (same ends: a full circle)
    }
    if on_axis && (u == 1 || v == 1) {
        // Y along the circle is furthest from 0 at an end or where the circle turns back in
        // Y: looked for on the circle itself, not on its chords (a small arc is one step)
        let turns = if u == 1 {
            [0.0, tau / 2.0]
        } else {
            [tau / 4.0, -tau / 4.0]
        };
        let (centre, mut far) = (if u == 1 { cu } else { cv }, 0.0_f64);
        for (ang, at) in turns.map(|c| (c, true)).into_iter().chain([(a0, false)]) {
            // (how far round from the start the turn is, the way the arc goes)
            let round = if cw { a0 - ang } else { ang - a0 }.rem_euclid(tau);
            if at && round > sweep {
                continue;
            }
            let y = centre + rs * if u == 1 { ang.cos() } else { ang.sin() };
            if y.abs() > far.abs() {
                far = y;
            }
        }
        if far.abs() > 1e-6 {
            return Err(format!(
                "the arc goes to Y{}, off the 4th axis: a custom toolpath on it moves in X, Z (the radius) and A only",
                fmt_num(far)
            ));
        }
    }
    let step = 2.0 * (1.0 - ARC_TOL / rs).clamp(-1.0, 1.0).acos();
    let n = ((sweep / step.max(1e-3)).ceil() as usize).clamp(1, 100_000);
    let large = rs > ARC_ORDINARY_RADIUS;
    let room = &mut room[large as usize];
    if n > *room {
        return Ok(Unrolled::Over { large });
    }
    *room -= n;
    let (sw, ew) = (from[w], to[w]);
    let (sa, ea) = (from[3], to[3]);
    let mut out = Vec::with_capacity(n);
    for k in 1..=n {
        let t = k as f64 / n as f64;
        let ang = if cw { a0 - sweep * t } else { a0 + sweep * t };
        let mut q = *to;
        if k < n {
            q[u] = Some(cu + rs * ang.cos());
            q[v] = Some(cv + rs * ang.sin());
            q[w] = match (sw, ew) {
                (Some(a), Some(b)) => Some(a + (b - a) * t),
                (a, b) => b.or(a),
            };
            q[3] = match (sa, ea) {
                (Some(a), Some(b)) => Some(a + (b - a) * t),
                (a, b) => b.or(a),
            };
        }
        out.push(q);
    }
    Ok(Unrolled::Points(out))
}

/// A G code's integer number (G1, G01, G17), or None for decimal ones (G90.1).
fn g_code(v: f64) -> Option<i64> {
    ((v - v.round()).abs() < 1e-9).then(|| v.round() as i64)
}

fn fmt_num(v: f64) -> String {
    let mut s = String::new();
    let _ = write!(s, "{}", (v * 1e6).round() / 1e6);
    s
}

/// A line's words (letter, number), its comments and block delete left out; or what is
/// wrong with it.
fn words(line: &str) -> (Vec<(char, f64)>, Option<String>) {
    let mut out = Vec::new();
    let mut s = String::with_capacity(line.len());
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ';' if depth == 0 => break,
            _ if depth > 0 => {}
            _ => s.push(c),
        }
    }
    let s = s.trim();
    if s.is_empty() || s == "%" {
        return (out, None);
    }
    if s.starts_with('/') {
        return (out, Some("block delete (/): not read".into()));
    }
    let b: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0;
    while i < b.len() {
        let l = b[i].to_ascii_uppercase();
        if !l.is_ascii_alphabetic() {
            return (
                Vec::new(),
                Some(format!("unexpected {:?}: the line is not read", b[i])),
            );
        }
        let mut j = i + 1;
        while j < b.len() && (b[j].is_ascii_digit() || matches!(b[j], '.' | '-' | '+')) {
            j += 1;
        }
        let num: String = b[i + 1..j].iter().collect();
        if l == 'O' {
            // a program's name: the rest of the line
            break;
        }
        match num.parse::<f64>() {
            Ok(v) => out.push((l, v)),
            Err(_) => {
                return (
                    Vec::new(),
                    Some(format!("{l}{num}: not a number: the line is not read")),
                )
            }
        }
        i = j;
    }
    (out, None)
}

/// JSON moves for a custom toolpath (an alternative to G-code): each `{rapid?, x?, y?, z?,
/// a?, f?}` in the same frame and units (mm, degrees, mm/min), every axis absolute.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JsonMove {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rapid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f: Option<f64>,
}

/// JSON moves as a [`Program`] (each its own "line", 1-based), with the same checks.
pub fn from_json(moves: &[JsonMove], frame: Frame) -> Program {
    let mut text = String::new();
    for m in moves {
        let mut l = String::from(if m.rapid { "G0" } else { "G1" });
        for (c, v) in [('X', m.x), ('Y', m.y), ('Z', m.z), ('A', m.a), ('F', m.f)] {
            if let Some(v) = v {
                let _ = write!(l, " {c}{}", fmt_num(v));
            }
        }
        text.push_str(&l);
        text.push('\n');
    }
    let mut p = read(&text, frame);
    // (G90 G21 assumed: the defaults)
    p.lines.clear();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_rapids_feeds_units_and_modes() {
        let p = read(
            "%\nO1000 (demo)\nG21 G90 G17\nG54\nT1 M6\nS12000 M3\nG0 X0 Y0 Z5\nG1 Z-1 F300\nX10\nG91 Y5\nG20 G90 X1\nM5\nM30\n",
            Frame::Three,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.tools, vec![1]);
        assert_eq!(p.speeds, vec![12000.0]);
        let s: Vec<_> = p
            .steps
            .iter()
            .map(|s| (s.rapid, s.x, s.y, s.z, s.feed))
            .collect();
        assert_eq!(
            s,
            vec![
                (true, Some(0.0), Some(0.0), Some(5.0), None),
                (false, Some(0.0), Some(0.0), Some(-1.0), Some(300.0)),
                (false, Some(10.0), Some(0.0), Some(-1.0), Some(300.0)),
                (false, Some(10.0), Some(5.0), Some(-1.0), Some(300.0)),
                (false, Some(25.4), Some(5.0), Some(-1.0), Some(300.0)),
            ]
        );
        // the work offset noted, nothing else
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    }

    #[test]
    fn arcs_by_ijk_and_r_stay_on_their_circle() {
        // a full circle (same ends) and a quarter by R
        let p = read(
            "G0 X10 Y0 Z0\nG2 X10 Y0 I-10 J0 F100\nG3 X0 Y10 R10\n",
            Frame::Three,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let on = |s: &Step| ((s.x.unwrap()).hypot(s.y.unwrap()) - 10.0).abs();
        assert!(p.steps[1..].iter().all(|s| on(s) < 1e-9));
        // the full circle clockwise: through (0,-10) first
        let q = p
            .steps
            .iter()
            .find(|s| s.line == 2 && s.y.unwrap() < -9.99)
            .unwrap();
        assert!(q.x.unwrap().abs() < 0.2);
        // the quarter ends at (0, 10), counter-clockwise from (10, 0): through (7.07, 7.07)
        let last = p.steps.last().unwrap();
        assert!((last.x.unwrap()).abs() < 1e-9 && (last.y.unwrap() - 10.0).abs() < 1e-9);
        assert!(p
            .steps
            .iter()
            .filter(|s| s.line == 3)
            .all(|s| s.x.unwrap() >= -1e-9 && s.y.unwrap() >= -1e-9));
        // chords within the tolerance: the middle of each within ARC_TOL of the circle
        for w in p.steps[1..].windows(2) {
            let (mx, my) = (
                (w[0].x.unwrap() + w[1].x.unwrap()) / 2.0,
                (w[0].y.unwrap() + w[1].y.unwrap()) / 2.0,
            );
            assert!(10.0 - mx.hypot(my) <= ARC_TOL + 1e-9);
        }
    }

    #[test]
    fn a_helix_descends_linearly() {
        let p = read("G0 X5 Y0 Z0\nG3 X5 Y0 Z-2 I-5 F200\n", Frame::Three);
        let zs: Vec<f64> = p.steps[1..].iter().map(|s| s.z.unwrap()).collect();
        assert!(zs.windows(2).all(|w| w[1] < w[0]));
        assert!((zs.last().unwrap() + 2.0).abs() < 1e-12);
    }

    #[test]
    fn the_4th_axis_reads_x_z_a_and_refuses_y() {
        let p = read(
            "G0 X0 Z15 A0\nG1 Z9 F100\nG1 X-20 A720\nG18 G2 X-24 Z5 R4\n",
            Frame::Rotary,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.steps[2].a, Some(720.0));
        let bad = read("G0 X0 Y2 Z15\n", Frame::Rotary);
        assert_eq!(bad.errors.len(), 1, "{:?}", bad.errors);
        assert!(bad.errors[0].contains("off the 4th axis"));
        let vise = read("G0 X0 Y0 Z5 A90\n", Frame::Three);
        assert!(vise.errors[0].contains("no rotary axis"));
    }

    /// (review item A16) On the 4th axis an arc in G17 (X Y) or G19 (Y Z) leaves Y 0 between
    /// its ends, where only its end was looked at: refused like a line to that Y, with its
    /// line. An arc that stays on Y 0, the G18 arcs and a vise's arcs are read as before.
    #[test]
    fn the_4th_axis_refuses_an_arc_that_swings_off_y_0() {
        let off = |text: &str, want: &str| {
            let p = read(text, Frame::Rotary);
            assert_eq!(p.errors, vec![want.to_string()], "{text:?}");
            // (the arc is not made: the moves before and after it only)
            assert!(p.steps.iter().all(|s| s.line != 2), "{text:?}");
            assert!(p.steps.iter().all(|s| s.y.unwrap_or(0.0) == 0.0));
            assert_eq!(p.unread_from, None);
            // on a vise the same program is an arc as it was
            let v = read(text, Frame::Three);
            assert!(v.errors.is_empty(), "{text:?}: {:?}", v.errors);
            assert!(v.steps.iter().any(|s| s.line == 2), "{text:?}");
            p
        };
        let only = "a custom toolpath on it moves in X, Z (the radius) and A only";
        // G17: a half circle from X0 to X10 about X5, over Y 5 (clockwise) or Y -5
        let p = off(
            "G0 X0 Y0 Z15\nG17 G2 X10 Y0 I5 J0 F100\nG1 X12\n",
            &format!("line 2: the arc goes to Y5, off the 4th axis: {only}"),
        );
        // (the line after it starts where the arc did)
        assert_eq!(p.steps.len(), 2);
        assert_eq!((p.steps[1].line, p.steps[1].x), (3, Some(12.0)));
        off(
            "G0 X0 Y0 Z15\nG3 X10 Y0 I5 J0 F100\n",
            &format!("line 2: the arc goes to Y-5, off the 4th axis: {only}"),
        );
        // (by R, and a full circle)
        off(
            "G0 X0 Y0 Z15\nG17 G2 X10 Y0 R5 F100\n",
            &format!("line 2: the arc goes to Y5, off the 4th axis: {only}"),
        );
        off(
            "G0 X0 Y0 Z15\nG2 X0 Y0 I5 F100\n",
            &format!("line 2: the arc goes to Y5, off the 4th axis: {only}"),
        );
        // G19: a half circle from Z15 to Z5 about Z10, by Y -5 (clockwise from +X) or Y 5,
        // a helix along X too
        off(
            "G0 X0 Y0 Z15\nG19 G2 Y0 Z5 K-5 F100\n",
            &format!("line 2: the arc goes to Y5, off the 4th axis: {only}"),
        );
        off(
            "G0 X0 Y0 Z15\nG19 G3 X-4 Y0 Z5 K-5 F100\n",
            &format!("line 2: the arc goes to Y-5, off the 4th axis: {only}"),
        );
        // (an arc so small it is one step, its end on Y 0: off it between its ends all the same)
        off(
            "G0 X0 Y0 Z15\nG17 G2 X0.002 Y0 I0.001 F100\n",
            &format!("line 2: the arc goes to Y0.001, off the 4th axis: {only}"),
        );
        // an arc that stays on Y 0 (as near as a line's Y may be: 0.000001) is read as it was,
        // step for step what a vise reads
        for flat in [
            "G0 X0 Y0 Z15\nG17 G2 X0.001 Y0 R1000 F100\nG1 X2\n",
            "G0 X0 Y0 Z15\nG19 G3 Y0 Z15.001 R1000 F100\nG1 X2\n",
        ] {
            let (r, v) = (read(flat, Frame::Rotary), read(flat, Frame::Three));
            assert!(r.errors.is_empty(), "{flat:?}: {:?}", r.errors);
            assert_eq!(r.steps.len(), 3, "{flat:?}");
            assert_eq!(r.steps, v.steps, "{flat:?}");
        }
        // G18 (Z X, the plane the tool is in): every arc as before, Y not given or 0, helical
        // in neither
        for xz in [
            "G0 X0 Z15 A0\nG1 Z9 F100\nG18 G2 X-24 Z5 R20\nG3 X-24 Z5 K4\n",
            "G0 X0 Y0 Z15 A90\nG1 Z9 F100\nG18 G3 X8 Y0 Z9 I4\n",
        ] {
            let p = read(xz, Frame::Rotary);
            assert!(p.errors.is_empty(), "{xz:?}: {:?}", p.errors);
            assert!(p.steps.len() > 40, "{xz:?}: {}", p.steps.len());
            assert!(p.steps.iter().all(|s| s.y.unwrap_or(0.0) == 0.0));
        }
        // (step for step a vise's, where a vise reads the program: A 0)
        let xz = "G0 X0 Y0 Z15 A0\nG1 Z9 F100\nG18 G2 X-24 Z5 R20\nG3 X-24 Z5 K4\n";
        assert_eq!(read(xz, Frame::Rotary).steps, read(xz, Frame::Three).steps);
        // (and what was refused before still is, in the same words: Y never given)
        let p = read("G0 X0 Z15\nG17 G2 X10 I5 F100\n", Frame::Rotary);
        assert_eq!(p.errors, vec!["line 2: an arc before Y is known"]);
    }

    #[test]
    fn what_it_cannot_read_is_said_with_its_line() {
        let p = read(
            "G0 X0 Y0 Z5\nM98 P100\nQ5\nG1 X2 F100\n/G1 X3\nM30\nG1 X9\n",
            Frame::Three,
        );
        let w = p.warnings.join(" | ");
        for want in [
            "line 2: M98",
            "line 3: word Q5",
            "line 5: block delete",
            "line 7: after the program's end",
        ] {
            assert!(w.contains(want), "{want}: {w}");
        }
        // (the lines it could read: read)
        assert_eq!(p.steps.len(), 2);
        assert_eq!(p.unread_from, None);
    }

    #[test]
    fn json_moves_read_as_g_code() {
        let mv = vec![
            JsonMove {
                rapid: true,
                x: Some(0.0),
                y: Some(0.0),
                z: Some(5.0),
                a: None,
                f: None,
            },
            JsonMove {
                rapid: false,
                x: None,
                y: None,
                z: Some(-1.0),
                a: None,
                f: Some(200.0),
            },
        ];
        let p = from_json(&mv, Frame::Three);
        assert_eq!(p.steps.len(), 2);
        assert_eq!(p.steps[1].feed, Some(200.0));
    }

    #[test]
    fn tool_changes_where_m6_takes_the_last_t_word() {
        let p = read(
            "T1 M6\nG0 X0 Y0 Z5\nG1 Z-1 F100\nT3\nG1 X5\nM6\nG1 X9\nT3 M6\nG1 X12\nM6 T2\nG1 X15\n",
            Frame::Three,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        // (T1 before the first move; T3 (a word alone), then M6 after the move at X5; T3 again is no
        // change; M6 T2: the T on the line)
        assert_eq!(
            p.tool_changes,
            vec![(0, 1), (3, 3), (5, 2)],
            "{:?}",
            p.steps
        );
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    }

    #[test]
    fn with_no_m6_each_t_word_is_a_change_and_an_m6_alone_is_said() {
        let p = read("T2\nG0 X0 Y0 Z5\nG1 X5 F100\nT5\nG1 X9\n", Frame::Three);
        assert_eq!(p.tool_changes, vec![(0, 2), (2, 5)]);
        let q = read("G0 X0 Y0 Z5\nM6\nG1 X5 F100\n", Frame::Three);
        assert!(q.tool_changes.is_empty());
        assert!(
            q.warnings
                .iter()
                .any(|w| w.contains("line 2: M6 with no T")),
            "{:?}",
            q.warnings
        );
    }

    /// A program's arcs become so many steps at most ([`ARC_STEPS`] for those of a radius no
    /// machine turns, [`ARC_STEPS_ORDINARY`] for the others, counted apart): the arc that
    /// would pass it ends the reading, whole (none of its steps), with one warning.
    #[test]
    fn the_steps_of_a_programs_arcs_are_bounded() {
        // a full circle of 100 m: 6,284 steps from 14 bytes
        let line = "G2X0I100000F9\n";
        let one = read(&format!("G0X0Y0Z0\n{line}"), Frame::Three);
        assert_eq!((one.steps.len(), one.unread_from), (6285, None));
        assert!(one.warnings.is_empty(), "{:?}", one.warnings);
        let text = format!("G0X0Y0Z0\n{}", line.repeat(400));
        let most = ARC_STEPS + ARC_STEPS_PER_BYTE * text.len();
        let full = most / 6284;
        assert!(full < 400);
        let p = read(&text, Frame::Three);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.unread_from, Some(full + 2));
        assert_eq!(p.steps.len(), 1 + full * 6284);
        assert!(p.steps.iter().all(|s| s.line < full + 2));
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        let w = &p.warnings[0];
        assert!(
            w.starts_with(&format!(
                "line {}: the program's arcs of more than 1000 mm radius are more than {most} steps",
                full + 2
            )) && w.contains("not read from this line on"),
            "{w}"
        );
        // (the circles a real program is made of are not counted with those: 2,000 of 10 mm,
        // each 158 steps from a line of 23 bytes)
        let real = format!("G0 X10 Y0 Z0\n{}", "G2 X10 Y0 I-10 J0 F300\n".repeat(2000));
        let p = read(&real, Frame::Three);
        assert_eq!((p.steps.len(), p.unread_from), (1 + 2000 * 158, None));
        // helical boring written short, 13 bytes a turn of 30 mm radius (273 steps): 5,000
        // turns are 21 steps a byte, 1,365,000 in all, and are read whole
        let turns: String = (1..=5000)
            .map(|k| format!("G3 I-30 Z-{}\n", k as f64 / 2.0))
            .collect();
        let p = read(&format!("G0 X30 Y0 Z0\n{turns}"), Frame::Three);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        assert_eq!((p.steps.len(), p.unread_from), (1 + 5000 * 273, None));
        // the ordinary arcs' own bound: a full circle of 1 m (the largest of them) is 1,571
        // steps from 14 bytes, and the large arcs before it take nothing from it
        let line = "G2X1000I-1000\n";
        let text = format!("G0X0Y0Z0\nG2X0I100000F9\nG0X1000\n{}", line.repeat(1500));
        let most = ARC_STEPS_ORDINARY + ARC_STEPS_ORDINARY_PER_BYTE * text.len();
        let full = most / 1571;
        assert!(full < 1500);
        let p = read(&text, Frame::Three);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.unread_from, Some(full + 4));
        assert_eq!(p.steps.len(), 2 + 6284 + full * 1571);
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        let w = &p.warnings[0];
        assert!(
            w.starts_with(&format!(
                "line {}: the program's arcs are more than {most} steps of lines (2000000, and 8 for each byte of the program)",
                full + 4
            )) && w.contains("not read from this line on"),
            "{w}"
        );
    }

    /// (review item A15) An arc written with its centre only, no X Y Z word, is a full circle
    /// back to where it starts (RS274/NGC, LinuxCNC, Fanuc): read as the same steps as the
    /// circle written with its end, in each plane, on the 4th axis, modal, in G91 and in inches.
    #[test]
    fn an_arc_with_only_its_centre_is_a_full_circle() {
        let p = read("G0 X0 Y0 Z1\nG1 Z-1 F100\nG2 I10\n", Frame::Three);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        // 158 steps: a circle of 10 mm radius, as every other arc of it
        assert_eq!(p.steps.len(), 2 + 158);
        let circle = &p.steps[2..];
        assert!(circle.iter().all(|s| s.line == 3 && !s.rapid));
        assert!(circle
            .iter()
            .all(|s| ((s.x.unwrap() - 10.0).hypot(s.y.unwrap()) - 10.0).abs() < 1e-9));
        assert!(circle
            .iter()
            .all(|s| s.z == Some(-1.0) && s.feed == Some(100.0)));
        // it ends where it started, exactly
        let last = circle.last().unwrap();
        assert_eq!((last.x, last.y, last.z), (Some(0.0), Some(0.0), Some(-1.0)));
        // clockwise from (0, 0) about (10, 0): over the top first
        assert!(circle[..40].iter().all(|s| s.y.unwrap() > 0.0));
        // the chords within the tolerance
        for w in p.steps[1..].windows(2) {
            let (mx, my) = (
                (w[0].x.unwrap() + w[1].x.unwrap()) / 2.0,
                (w[0].y.unwrap() + w[1].y.unwrap()) / 2.0,
            );
            assert!(10.0 - (mx - 10.0).hypot(my) <= ARC_TOL + 1e-9);
        }
        // step for step the circle written with its end
        let same = |short: &str, long: &str, frame: Frame| {
            let (a, b) = (read(short, frame), read(long, frame));
            assert!(a.errors.is_empty(), "{short:?}: {:?}", a.errors);
            assert!(a.warnings.is_empty(), "{short:?}: {:?}", a.warnings);
            assert!(a.steps.len() > 20, "{short:?}: {} steps", a.steps.len());
            assert_eq!(a.steps, b.steps, "{short:?}");
        };
        let three = Frame::Three;
        same(
            "G0 X0 Y0 Z1\nG1 Z-1 F100\nG2 I10\n",
            "G0 X0 Y0 Z1\nG1 Z-1 F100\nG2 X0 Y0 I10\n",
            three,
        );
        // (G3 by J, with its F; and by both)
        same(
            "G0 X3 Y4 Z0\nG3 J5 F300\n",
            "G0 X3 Y4 Z0\nG3 X3 Y4 J5 F300\n",
            three,
        );
        same(
            "G0 X3 Y4 Z0\nG2 I-3 J-4 F300\n",
            "G0 X3 Y4 Z0\nG2 X3 Y4 I-3 J-4 F300\n",
            three,
        );
        // (G18 by I K, G19 by J K)
        same(
            "G0 X1 Y2 Z3\nG18 G2 K-6 F200\nG3 I4 K3\n",
            "G0 X1 Y2 Z3\nG18 G2 X1 Z3 K-6 F200\nG3 X1 Z3 I4 K3\n",
            three,
        );
        same(
            "G0 X1 Y2 Z3\nG19 G3 J7 F200\nG2 J-3 K4\n",
            "G0 X1 Y2 Z3\nG19 G3 Y2 Z3 J7 F200\nG2 Y2 Z3 J-3 K4\n",
            three,
        );
        // (modal: after a G2 the lines with a centre only are circles too, each its own line)
        let short = "G0 X20 Y0 Z0\nG2 X0 Y0 I-10 F300\nI-5\nJ2.5\nG1 X1\n";
        same(
            short,
            "G0 X20 Y0 Z0\nG2 X0 Y0 I-10 F300\nX0 Y0 I-5\nX0 Y0 J2.5\nG1 X1\n",
            three,
        );
        let p = read(short, three);
        assert_eq!(p.steps.iter().filter(|s| s.line == 3).count(), 112);
        assert_eq!(p.steps.iter().filter(|s| s.line == 4).count(), 79);
        // (G91: no move is the same place; G20: the centre in inches)
        same(
            "G0 X5 Y5 Z0\nG91\nG3 I-5 F100\nG1 X1\n",
            "G0 X5 Y5 Z0\nG91\nG3 X0 Y0 I-5 F100\nG1 X1\n",
            three,
        );
        same(
            "G20\nG0 X1 Y0 Z0\nG2 I-1 F10\n",
            "G20\nG0 X1 Y0 Z0\nG2 X1 Y0 I-1 F10\n",
            three,
        );
        // (the 4th axis: a circle in X and Z, the radius; Y and A as they were)
        let short = "G0 X0 Z15 A90\nG1 Z9 F100\nG18 G2 K4\n";
        same(
            short,
            "G0 X0 Z15 A90\nG1 Z9 F100\nG18 G2 X0 Z9 K4\n",
            Frame::Rotary,
        );
        let p = read(short, Frame::Rotary);
        assert!(p.steps[2..]
            .iter()
            .all(|s| s.y.is_none() && s.a == Some(90.0)));
        assert!(p.steps[2..]
            .iter()
            .all(|s| (s.x.unwrap().hypot(s.z.unwrap() - 13.0) - 4.0).abs() < 1e-9));
        // (on the 4th axis a circle in G17 or G19 leaves Y 0: refused as the one written with
        // its end is; before Y is written at all, as an arc before its place is known)
        let p = read("G0 X0 Y0 Z15 A0\nG17 G2 I5 F100\n", Frame::Rotary);
        assert_eq!(
            p.errors,
            vec!["line 2: the arc goes to Y5, off the 4th axis: a custom toolpath on it moves in X, Z (the radius) and A only"]
        );
        assert_eq!(
            p.errors,
            read("G0 X0 Y0 Z15 A0\nG17 G2 X0 Y0 I5 F100\n", Frame::Rotary).errors
        );
        assert_eq!(p.steps.len(), 1);
        let p = read("G0 X0 Y0 Z15 A0\nG19 G3 K-4 F100\n", Frame::Rotary);
        assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
        assert!(p.errors[0].starts_with("line 2: the arc goes to Y"));
        let p = read("G0 X0 Z15 A0\nG17 G2 I5 F100\n", Frame::Rotary);
        assert_eq!(
            p.errors,
            vec!["line 2: G2 with its centre and no X, Y or Z (a full circle) before Y is known"]
        );
        // the circles count against the arcs' steps as the others do: 6,284 steps each of
        // 100 m radius, from 10 bytes
        let text = format!("G0X0Y0Z0\n{}", "G2I100000\n".repeat(400));
        let most = ARC_STEPS + ARC_STEPS_PER_BYTE * text.len();
        let full = most / 6284;
        assert!(full < 400);
        let p = read(&text, three);
        assert_eq!(p.unread_from, Some(full + 2));
        assert_eq!(p.steps.len(), 1 + full * 6284);
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        assert!(p.warnings[0].starts_with(&format!(
            "line {}: the program's arcs of more than 1000 mm radius are more than {most} steps",
            full + 2
        )));
    }

    /// (review item A15, the policy of `centre_only_circle_refused`) A full circle by its
    /// centre before the position is known is an error with its line (it was left out with
    /// no word), and nothing after it is hidden: the rest is read.
    #[test]
    fn a_full_circle_before_the_position_is_known_is_an_error_with_its_line() {
        let p = read("G2 I10 F100\n", Frame::Three);
        assert_eq!(
            p.errors,
            vec!["line 1: G2 with its centre and no X, Y or Z (a full circle) before X is known"]
        );
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        assert!(p.steps.is_empty());
        // (the axis that is missing is named; the line is the program's, comments counted)
        let p = read(
            "(a part)\nG0 X5\n\nG3 J-2 F100\nG1 X1 Y1 Z1\n",
            Frame::Three,
        );
        assert_eq!(
            p.errors,
            vec!["line 4: G3 with its centre and no X, Y or Z (a full circle) before Y is known"]
        );
        assert_eq!(p.steps.len(), 2);
        // (in G18 the plane is Z X: Y is not needed, Z is)
        let p = read("G0 X5 Y5\nG18 G2 I3 F100\n", Frame::Three);
        assert_eq!(
            p.errors,
            vec!["line 2: G2 with its centre and no X, Y or Z (a full circle) before Z is known"]
        );
        // (the 4th axis, its plane X and Z)
        let p = read("G0 A90\nG18 G2 K4 F100\n", Frame::Rotary);
        assert_eq!(
            p.errors,
            vec!["line 2: G2 with its centre and no X, Y or Z (a full circle) before X is known"]
        );
    }

    /// (review item A15, the policy of `centre_only_circle_refused`) A full circle whose
    /// centre words are all out of the active plane is an error with its line (it was left
    /// out with no word); with one in the plane the circle is read.
    #[test]
    fn a_full_circle_with_no_centre_word_in_its_plane_is_an_error_with_its_line() {
        let p = read("G0 X0 Y0 Z0\nG2 K5 F100\nG1 X3\n", Frame::Three);
        assert_eq!(
            p.errors,
            vec!["line 2: G2 with K and no I or J in G17: a full circle's centre is written in the arc's plane"]
        );
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        // (no step of the circle; the move after it from where the tool was)
        assert_eq!(p.steps.len(), 2);
        assert!(p.steps.iter().all(|s| s.line != 2));
        let p = read("G0 X0 Y0 Z0\nG18 G3 J5 F100\n", Frame::Three);
        assert_eq!(
            p.errors,
            vec!["line 2: G3 with J and no I or K in G18: a full circle's centre is written in the arc's plane"]
        );
        let p = read("G0 X0 Y0 Z0\nG19\nG2 I5 F100\n", Frame::Three);
        assert_eq!(
            p.errors,
            vec!["line 3: G2 with I and no J or K in G19: a full circle's centre is written in the arc's plane"]
        );
        // (modal, on the 4th axis: the J of a line after a G18 arc)
        let p = read("G0 X0 Z15 A0\nG18 G2 K4 F100\nJ3\n", Frame::Rotary);
        assert_eq!(
            p.errors,
            vec!["line 3: G2 with J and no I or K in G18: a full circle's centre is written in the arc's plane"]
        );
        assert!(p.steps.iter().all(|s| s.line != 3));
        // (one in the plane beside one out of it: read, the other not looked at, as with the
        // end written)
        let (a, b) = (
            read("G0 X0 Y0 Z0\nG2 I5 K5 F100\n", Frame::Three),
            read("G0 X0 Y0 Z0\nG2 X0 Y0 I5 K5 F100\n", Frame::Three),
        );
        assert!(a.errors.is_empty(), "{:?}", a.errors);
        assert!(a.steps.len() > 20);
        assert_eq!(a.steps, b.steps);
    }

    /// (review item A15) No full circle can be written by its radius (which of them is not
    /// said: controllers refuse it): an arc with R and no X Y Z word is a warning with its
    /// line, and the tool stays where it is.
    #[test]
    fn an_r_arc_with_no_end_is_said() {
        let p = read(
            "G0 X0 Y0 Z1\nG1 Z-1 F100\nG2 R10\nG1 X5\nG3 X5 Y0 I-1\nR2\n",
            Frame::Three,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(
            p.warnings,
            vec![
                "line 3: G2 with R and no X, Y or Z: a full circle is written with its centre (I J K), not its radius: not read",
                "line 6: G3 with R and no X, Y or Z: a full circle is written with its centre (I J K), not its radius: not read",
            ]
        );
        assert!(p.steps.iter().all(|s| s.line != 3 && s.line != 6));
        // (the move after it starts where the tool was)
        let s = p.steps.iter().find(|s| s.line == 4).unwrap();
        assert_eq!((s.x, s.y, s.z), (Some(5.0), Some(0.0), Some(-1.0)));
        // (with a centre as well it is no clearer)
        let p = read("G0 X0 Y0 Z0\nG2 I5 R5 F100\n", Frame::Three);
        assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
        assert!(p.warnings[0].starts_with("line 2: G2 with R and no X, Y or Z"));
        assert_eq!(p.steps.len(), 1);
    }

    /// A line with no axis word and no I J K or R is no motion, as it was: a G2 alone, an F
    /// or S after one; nor is a centre or a radius on a line of G0 or G1, or with a dwell.
    #[test]
    fn a_line_with_no_axis_and_no_centre_is_no_motion() {
        let p = read(
            "G0 X0 Y0 Z1\nG1 Z-1 F100\nG2\nF200\nS9000 M3\nG3\nG2 X0 Y0 I5\nF300\nG4 P1\nG1\nI5\nR5\nG0\nJ2\nG4 P1 I3\n",
            Frame::Three,
        );
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        assert_eq!(p.steps.len(), 2 + 112);
        assert!(p.steps.iter().all(|s| matches!(s.line, 1 | 2 | 7)));
    }

    /// (review item A4) After a G code that is not read the program's modes or place are not
    /// what the reader holds: the lines after it are not read as plain moves.
    #[test]
    fn nothing_is_read_after_a_code_that_is_not_supported() {
        for (code, text) in [
            // inverse time: the F words after it are not mm/min
            (
                "G93",
                "G0 X0 Y0 Z5\nG1 Z-1 F100\nG93\nG1 X10 F2.5\nG1 X20 F2.5\n",
            ),
            // a drilling cycle: the lines after it are holes, not moves
            (
                "G81",
                "G0 X0 Y0 Z5\nG1 Z1 F100\nG81 X1 Y1 Z-3 R1 F100\nX5 Y5\nX9 Y9\nG80\n",
            ),
            (
                "G83",
                "G0 X0 Y0 Z5\nG1 Z1 F100\nG83 X1 Y1 Z-3 R1 Q1 F100\nX5 Y5\n",
            ),
            // arc centres absolute: the arcs after it are other circles
            (
                "G90.1",
                "G0 X0 Y0 Z5\nG1 Z-1 F100\nG90.1\nG2 X10 Y0 I5 J0\n",
            ),
            // machine coordinates, the reference point: where the machine is after it is not known
            (
                "G53",
                "G0 X0 Y0 Z5\nG1 Z-1 F100\nG53 G0 Z0\nG0 X10\nG1 Z-1\n",
            ),
            ("G28", "G0 X0 Y0 Z5\nG1 Z-1 F100\nG28 Z0\nG0 X10\nG1 Z-1\n"),
        ] {
            let p = read(text, Frame::Three);
            assert!(p.errors.is_empty(), "{code}: {:?}", p.errors);
            assert_eq!(p.unread_from, Some(3), "{code}");
            assert!(
                p.steps.iter().all(|s| s.line < 3),
                "{code}: moves read after it: {:?}",
                p.steps
            );
            assert_eq!(p.steps.len(), 2, "{code}");
            let w = p
                .warnings
                .iter()
                .find(|w| w.starts_with(&format!("line 3: {code} not supported")))
                .unwrap_or_else(|| panic!("{code}: {:?}", p.warnings));
            assert!(w.contains("not simulated"), "{w}");
            assert_eq!(p.warnings.len(), 1, "{code}: said once: {:?}", p.warnings);
        }
        // (arc centres from the start, G91.1: what is read anyway)
        let p = read(
            "G90 G91.1 G94\nG0 X0 Y0 Z5\nG1 Z-1 F100\nG2 X10 Y0 I5 J0\n",
            Frame::Three,
        );
        assert!(
            p.warnings.is_empty() && p.errors.is_empty(),
            "{:?}",
            p.warnings
        );
        assert_eq!(p.unread_from, None);
        assert!(p.steps.len() > 3);
    }
}
