//! A custom toolpath ([`crate::job::Custom`]): G-code (or JSON moves) written elsewhere,
//! read by [`crate::gcode_in`] and planned as marcam's own moves, so it is simulated,
//! checked (gouges, holder and fixture collisions, machine limits, feed caps), estimated and
//! carried on like any operation.

use crate::gcode_in::{self, Frame, Program};
use crate::job::Custom;
use crate::toolpath::Builder;

/// The program `o` gives, read for the setup's frame.
pub fn program(o: &Custom, three: bool) -> Program {
    let frame = if three { Frame::Three } else { Frame::Rotary };
    if o.gcode.trim().is_empty() && !o.moves.is_empty() {
        gcode_in::from_json(&o.moves, frame)
    } else {
        gcode_in::read(&o.gcode, frame)
    }
}

/// A verbatim post's lines: its own lines, and for each move `plan` added, the line it came
/// from (1-based, in those lines; 0 for the moves to and from the safe height).
pub type Verbatim = (Vec<String>, Vec<u32>);

/// What an imported `.nc` (`import_nc`) knows of its project: the tool numbers it has, and
/// the spindle speed its tool changes ask for, and the tool in hand where it starts.
pub struct ByTool<'a> {
    pub start: u32,
    pub known: &'a [u32],
    pub rpm: u32,
}

/// The tool an imported program starts with: the first tool change before its first move,
/// when the project has that tool.
pub fn start_tool(o: &Custom, three: bool, known: &[u32]) -> Option<u32> {
    let p = program(o, three);
    p.tool_changes
        .first()
        .filter(|(at, t)| *at == 0 && known.contains(t))
        .map(|(_, t)| *t)
}

/// Plan `o` into `b` (3-axis on a vise, else on the 4th axis), from and back to the safe
/// height/radius `safe`. Its warnings go to `b.warnings`; returns its own lines for a
/// verbatim post (`o.verbatim`) with each move's line among them, or an error (the program
/// can't be planned as it is).
pub fn plan(
    b: &mut Builder,
    o: &Custom,
    three: bool,
    safe: f64,
) -> Result<Option<Verbatim>, String> {
    plan_by_tool(b, o, three, safe, None).map(|(v, _)| v)
}

/// [`plan`], and with `by_tool` (an imported `.nc`) the program's own tool changes: `T` with
/// `M6` change to the project's tool of that number (to the safe height first); a number the
/// project lacks is a warning and the tool stays. Returns the tool in hand at the end.
pub fn plan_by_tool(
    b: &mut Builder,
    o: &Custom,
    three: bool,
    safe: f64,
    by_tool: Option<&ByTool>,
) -> Result<(Option<Verbatim>, u32), String> {
    let mut hand = by_tool.map_or(o.tool, |bt| bt.start);
    let p = program(o, three);
    if o.gcode.trim().is_empty() && o.moves.is_empty() {
        return Err("a custom toolpath with no G-code (or moves)".into());
    }
    if !p.errors.is_empty() {
        return Err(p.errors.join("; "));
    }
    // (survey item 50, Kiri:Moto's G-code operation) posted as given, lines alone (an M0 to
    // stop and look, a coolant or vacuum switch, a probe call between operations) are kept:
    // written where it comes, between the operations before and after it
    if p.steps.iter().all(|s| s.rapid) && !o.verbatim {
        // (cut short at a G code that is not read: that is why, said with its line)
        if let Some(line) = p.unread_from {
            let at = format!("line {line}:");
            let w = p.warnings.iter().find(|w| w.starts_with(&at));
            return Err(format!(
                "{}; there are no feed moves before it",
                w.unwrap_or(&at)
            ));
        }
        return Err("the program has no feed moves (G1, G2, G3)".into());
    }
    // (they become G-code comments: no parentheses inside them)
    for w in &p.warnings {
        b.warnings.push(w.replace('(', "[").replace(')', "]"));
    }
    if by_tool.is_none() && !p.tools.is_empty() && !p.tools.contains(&o.tool) {
        b.warnings.push(format!(
            "the program names {}: planned with the operation's tool, T{}",
            p.tools
                .iter()
                .map(|t| format!("T{t}"))
                .collect::<Vec<_>>()
                .join(", "),
            o.tool
        ));
    }
    // (each move's line in the verbatim lines: a program line's number among the lines kept)
    let base = b.moves.len();
    let mut at: Vec<u32> = Vec::new();
    let kept = kept_numbers(&verbatim_text(o));
    // from the safe height (or radius), as every operation starts
    if three {
        b.rapid3(None, None, Some(safe));
    } else {
        b.rapid_r(safe);
    }
    at.resize(b.moves.len().saturating_sub(base), 0);
    let feed_of = |f: Option<f64>| f.filter(|f| *f > 0.0).unwrap_or(o.feed);
    let mut changes = p.tool_changes.iter().peekable();
    for (k, s) in p.steps.iter().enumerate() {
        // (a tool change before this move: the project's tool of that number)
        // (several with no move between: only the last is made)
        let mut due = None;
        while let Some(&(_, t)) = changes.next_if(|(at, _)| *at <= k) {
            due = Some(t);
        }
        if let (Some(t), Some(bt)) = (due, by_tool) {
            if t != hand && !bt.known.contains(&t) {
                b.warnings.push(format!(
                    "T{t} is not one of the project's tools: the program goes on with T{hand}"
                ));
            } else if t != hand {
                if three {
                    b.rapid3(None, None, Some(safe));
                } else {
                    b.rapid_r(safe);
                }
                b.tool_change(t, bt.rpm);
                hand = t;
                at.resize(b.moves.len().saturating_sub(base), 0);
            }
        }
        if three {
            if s.rapid {
                b.rapid3(s.x, s.y, s.z);
            } else {
                let (Some(x), Some(y), Some(z)) = (s.x, s.y, s.z) else {
                    return Err(format!("line {}: a feed move before X, Y and Z are all known (start with a G0 to a point)", s.line));
                };
                b.line3(x, y, z, [0.0, 0.0, 1.0], feed_of(s.feed));
            }
        } else if s.rapid {
            b.rapid(s.x, s.z, s.a);
        } else {
            let (Some(x), Some(r)) = (s.x.or(b.x), s.z.or(b.r)) else {
                return Err(format!(
                    "line {}: a feed move before X and Z are known (start with a G0 to a point)",
                    s.line
                ));
            };
            b.cut(x, r, s.a.unwrap_or(b.a), feed_of(s.feed), o.plunge_feed);
        }
        let line = kept.get(s.line.wrapping_sub(1)).copied().unwrap_or(0);
        at.resize(b.moves.len().saturating_sub(base), line);
    }
    // and back to it
    if three {
        b.rapid3(None, None, Some(safe));
    } else {
        b.rapid_r(safe);
    }
    at.resize(b.moves.len().saturating_sub(base), 0);
    Ok((
        (o.verbatim && by_tool.is_none()).then(|| (verbatim_lines(o, three), at)),
        hand,
    ))
}

/// For each line of `text`: its number (1-based) among the lines a verbatim post keeps, 0 if
/// it is dropped (see [`verbatim_lines`]).
fn kept_numbers(text: &str) -> Vec<u32> {
    let mut n = 0;
    text.lines()
        .map(|l| {
            if keeps(l) {
                n += 1;
                n
            } else {
                0
            }
        })
        .collect()
}

/// The program's text: its G-code, or its JSON moves as G-code (a line each).
fn verbatim_text(o: &Custom) -> String {
    if o.gcode.trim().is_empty() {
        let mut t = String::new();
        for m in &o.moves {
            t.push_str(if m.rapid { "G0" } else { "G1" });
            for (c, v) in [('X', m.x), ('Y', m.y), ('Z', m.z), ('A', m.a), ('F', m.f)] {
                if let Some(v) = v {
                    t.push_str(&format!(" {c}{}", (v * 1e4).round() / 1e4));
                }
            }
            t.push('\n');
        }
        t
    } else {
        o.gcode.clone()
    }
}

/// A line a verbatim post keeps: all but the tape marks (`%`) and the program's end (M2/M30).
fn keeps(l: &str) -> bool {
    let u = l.trim().to_ascii_uppercase();
    let bare: String = u
        .split(['(', ';'])
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    !(u == "%" || bare == "M30" || bare == "M2" || bare == "M02")
}

/// The program's own lines for a verbatim post: as given, less the tape marks (`%`) and the
/// program's end (M2/M30: the post's own programs go on and end it); JSON moves as G-code.
pub fn verbatim_lines(o: &Custom, three: bool) -> Vec<String> {
    let _ = three;
    verbatim_text(o)
        .lines()
        .filter(|l| keeps(l))
        .map(str::to_string)
        .collect()
}
