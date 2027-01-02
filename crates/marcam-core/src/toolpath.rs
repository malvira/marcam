//! Machine-neutral toolpath IR. Coordinates: `x` along the rotary axis, `r` = radius of the tool
//! tip from the rotation axis (Z on the machine), `a` = rotary angle in degrees.

use serde::{Deserialize, Serialize};

/// One step of a toolpath.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "move", rename_all = "snake_case")]
pub enum Move {
    /// Operator-visible comment.
    Comment { text: String },
    /// (survey item 44) A program stop for the operator (`M0`), `text` said in a comment
    /// before it: a tool to swap into the changer by hand.
    Stop { text: String },
    /// (Kiri:Moto set, K7) The tool held where it is for `s` seconds (`G4`): a drill at the
    /// bottom of a hole.
    Dwell { s: f64 },
    /// Rapid in work XYZ (3-axis and later 5-axis); only the given axes move.
    Rapid3 {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z: Option<f64>,
    },
    /// Straight cut to the tool tip at (x, y, z) with the tool along `axis` (unit vector;
    /// [0, 0, 1] for 3-axis) at `feed` mm/min.
    Line3 {
        x: f64,
        y: f64,
        z: f64,
        axis: [f64; 3],
        feed: f64,
    },
    /// General move: the tool tip and the tool direction (unit, tip towards spindle) in the
    /// part frame; a rapid without `feed`. The post solves the axes for the machine
    /// (`crate::kinematics`).
    Pose {
        tip: [f64; 3],
        axis: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feed: Option<f64>,
    },
    /// (Rotary parallel's tool offset in Y) from here the rotary moves (X, the tip's radius,
    /// A) are a ball's as if it stood over the axis, its centre where it is; the machine has
    /// it `y` mm off the axis in Y (0: back over it), A turned to match. Only the post reads
    /// it: what the ball takes, and where, is the same, so simulation and checks use the
    /// moves as they are. `ball_r` is the ball's radius.
    YOffset { y: f64, ball_r: f64 },
    /// Start of an operation: the moves until the next marker belong to it. `id` numbers the
    /// job's operations in order (0, 1, ...); `kind` is the operation type. Posts ignore it.
    Operation {
        id: u32,
        kind: String,
        /// Its circles may be written as G2/G3 arcs, within this many mm (boring).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arcs: Option<f64>,
        /// Its moves may be written as one drilling cycle (a machine with canned cycles).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cycle: Option<Box<DrillCycle>>,
        /// A custom toolpath posted verbatim: these lines are written for its moves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verbatim: Option<Box<Vec<String>>>,
        /// With `verbatim`: for each move after this one, the line of `verbatim` (1-based) it
        /// was planned from, 0 for none (the moves to and from the safe height), so each move
        /// is found on its own line of the file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verbatim_at: Option<Box<Vec<u32>>>,
        /// Planned on the stock the operations before it left (a 3-axis facing or pocket that
        /// skips what they cleared, a rest roughing): the first of them (by number). Posted without any of the
        /// operations from that one up to it, it would cut stock it took for air.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_stock_from: Option<u32>,
    },
    /// Load a tool and start the spindle.
    ToolChange { tool: u32, rpm: u32 },
    /// Rapid; only the given axes move (machine posts r first, then x, then a).
    Rapid {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        r: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        a: Option<f64>,
    },
    /// Straight radial feed move at `feed` (mm/min).
    Plunge { r: f64, feed: f64 },
    /// Coordinated cut. `feed` is the surface feed (mm/min) along the true path; the tip never
    /// descends faster than `plunge_cap` (mm/min). A descent gentler than the operation's ramp
    /// angle carries its own feed as the cap (it runs at the cutting feed).
    Cut {
        x: f64,
        r: f64,
        a: f64,
        feed: f64,
        plunge_cap: f64,
    },
}

/// What a stretch of an operation's moves is, where it is not its regular passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassKind {
    /// Rotary flowline's pass along a wall's foot (`fillet_pencil`).
    FilletPencil,
    /// Rotary flowline's levels round a blade's end (`edge_wrap`).
    EdgeWrap,
}

/// A stretch of one operation's moves that is of a kind of its own: the operation's number
/// ([`Move::Operation`]'s `id`) and the moves `from` up to (not with) `to`, counted from 0 after
/// its marker, comments and stops not counted (those are put in after it is planned: feed
/// notes, tool swaps). The moves are the same with or without it, and so is the G-code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassSpan {
    pub op: u32,
    pub kind: PassKind,
    pub from: u32,
    pub to: u32,
}

/// Each move's kind by [`Toolpath::passes`] (None: a regular move), one for each of `tp.moves`.
pub fn pass_kinds(tp: &Toolpath) -> Vec<Option<PassKind>> {
    let mut out = vec![None; tp.moves.len()];
    if tp.passes.is_empty() {
        return out;
    }
    let (mut op, mut n) = (None, 0u32);
    for (i, m) in tp.moves.iter().enumerate() {
        match m {
            Move::Operation { id, .. } => (op, n) = (Some(*id), 0),
            Move::Comment { .. } | Move::Stop { .. } => {}
            _ => {
                out[i] = tp
                    .passes
                    .iter()
                    .find(|s| Some(s.op) == op && (s.from..s.to).contains(&n))
                    .map(|s| s.kind);
                n += 1;
            }
        }
    }
    out
}

/// Toolpath of one program (one output file).
impl Move {
    /// Whether every number in it is finite (a NaN or an infinity is a strategy's error).
    pub fn is_finite(&self) -> bool {
        let f = |v: f64| v.is_finite();
        let o = |v: Option<f64>| v.is_none_or(f64::is_finite);
        match self {
            Move::Comment { .. } | Move::Stop { .. } | Move::ToolChange { .. } => true,
            Move::Dwell { s } => f(*s),
            Move::Operation { arcs, .. } => o(*arcs),
            Move::Rapid3 { x, y, z } => o(*x) && o(*y) && o(*z),
            Move::Line3 {
                x,
                y,
                z,
                axis,
                feed,
            } => [*x, *y, *z, *feed].into_iter().chain(*axis).all(f),
            Move::Pose { tip, axis, feed } => {
                tip.iter().chain(axis).all(|v| v.is_finite()) && o(*feed)
            }
            Move::Rapid { x, r, a } => o(*x) && o(*r) && o(*a),
            Move::YOffset { y, ball_r } => f(*y) && f(*ball_r),
            Move::Plunge { r, feed } => f(*r) && f(*feed),
            Move::Cut {
                x,
                r,
                a,
                feed,
                plunge_cap,
            } => [*x, *r, *a, *feed].into_iter().all(f) && !plunge_cap.is_nan(),
        }
    }
}

/// Holes drilled as a canned cycle: G81 (no `peck`), G82 (a `dwell`) or G83, from the R plane `r` to `bottom`
/// at `feed`, returning to the safe height between holes (G98).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrillCycle {
    pub points: Vec<[f64; 2]>,
    pub bottom: f64,
    pub r: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peck: Option<f64>,
    pub feed: f64,
    pub safe: f64,
    /// (K7) Seconds at the bottom: G82 (never with `peck`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dwell: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Toolpath {
    pub name: String,
    pub title: String,
    /// Tool loaded first: (number, description).
    pub tool: Option<(u32, String)>,
    pub notes: Vec<String>,
    /// The operation each of `notes` came from (its number), where one did: an NC export of some
    /// of the operations writes only their warnings. Shorter than `notes`: the rest are the
    /// program's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub note_ops: Vec<Option<u32>>,
    pub reset_a: bool,
    /// Safe radius (rotary) or safe Z (3-axis) for rapids.
    pub safe_r: f64,
    pub moves: Vec<Move>,
    /// (survey item 49) Its corner reliefs (see [`Builder::reliefs`]): the block simulation
    /// reports what they cut below the part apart from gouges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reliefs: Vec<[f64; 5]>,
    /// Its passes of a kind of their own (see [`PassSpan`]): a report tells them from an
    /// operation's regular passes ([`crate::coverage`]). Posts and simulations do not read it.
    /// Not written out: a toolpath's JSON (`marcam toolpath`, the app's engine) is what it was
    /// without it. Read where it is given.
    #[serde(default, skip_serializing)]
    pub passes: Vec<PassSpan>,
    /// Replaces the machine's origin comment (3-axis programs state their own zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_comment: Option<String>,
    /// Fastest allowed Z descent (mm/min) for programs whose moves don't carry it
    /// (3-axis): the slowest plunge feed of its operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plunge_limit: Option<f64>,
    /// Descents gentler than this (degrees) may run at the cutting feed: the largest ramp
    /// angle of the program's operations (None: every descent keeps to the plunge feed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_angle: Option<f64>,
    /// The setup's G-code options (work offset, header and footer, line numbers, comments).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<crate::job::PostOptions>,
}

/// (Mar's rotary finishing: 42 turns of A there and back before its first cut, 17 minutes of it on
/// the machine) The turns a rapid would wind A, left out: a rapid of more than a turn and a half goes the
/// short way to the same angle, and the moves after it count from there. A program starts with A
/// from 0 to a turn. The part stands the same at every move.
pub fn short_turns(moves: &mut [Move]) {
    let turns = |from: f64, to: f64| ((from - to) / 360.0).round() * 360.0;
    let (mut at, mut off, mut begun) = (0.0f64, 0.0f64, false);
    for m in moves {
        match m {
            Move::Rapid { a: Some(a), .. } => {
                let to = *a + off;
                // (less as it is: an index the angle asked for)
                if !begun {
                    off = a.rem_euclid(360.0) - *a;
                } else if (to - at).abs() > 540.0 {
                    off += turns(at, to);
                }
                *a += off;
                at = *a;
                begun = true;
            }
            Move::Cut { a, .. } => {
                if !begun {
                    off = a.rem_euclid(360.0) - *a;
                }
                *a += off;
                at = *a;
                begun = true;
            }
            // (a pose: the turn nearest where A is, as it is posted)
            Move::Pose { axis, .. } => {
                if let Ok(a) = crate::kinematics::solve_a(*axis, at) {
                    at = a;
                    begun = true;
                }
            }
            _ => {}
        }
    }
}

/// Whether a descent of `drop` mm over `across` mm of travel (along the surface, not down) is
/// no steeper than the ramp, `ramp_tan` = tan(ramp angle); never for a pure plunge.
pub fn gentle_descent(drop: f64, across: f64, ramp_tan: f64) -> bool {
    ramp_tan > 0.0 && across > 1e-9 && drop <= ramp_tan * across
}

/// True length of a move at the mean radius (minimum 0.5 mm so moves near the axis still count).
pub fn true_length(dx: f64, dr: f64, da: f64, r_from: f64, r_to: f64) -> f64 {
    let r = crate::numeric::py_max(0.5 * (r_to + r_from), 0.5);
    let arc = r * crate::numeric::rad(da);
    (dx * dx + dr * dr + arc * arc).sqrt()
}

/// Builds a toolpath while tracking the machine state.
#[derive(Debug, Clone)]
pub struct Builder {
    pub moves: Vec<Move>,
    pub x: Option<f64>,
    pub r: Option<f64>,
    pub a: f64,
    /// 3-axis position (tool tip, work XYZ).
    pub p3: Option<[f64; 3]>,
    /// tan(ramp angle) of the operation being planned: gentler descents run at the cutting
    /// feed (0: every descent keeps to the plunge feed).
    pub ramp_tan: f64,
    /// What the operation being planned warns about (the program's notes get them).
    pub warnings: Vec<String>,
    /// (Mar: "draw the toolpaths as they are being generated") a program's own moves, told to
    /// the moves hook as they come: its name and whether it is 3-axis ([`crate::MovesSoFar`]).
    /// None (the default, and every builder an operation plans into on the side): not told.
    pub stream: Option<(String, bool)>,
    /// Moves kept since the hook was last told.
    ticks: u32,
    /// Moves being planned in another frame, to be rewritten (an indexed angle's, in the
    /// machine frame at A = index, turned into general moves once done): not told until then.
    pub hold: bool,
    /// A link (survey item 27, [`crate::job::Link::StayDown`]) has left the tool over the next
    /// entry, below the safe height: the entry goes straight down from there, not by the safe
    /// height (taken by the entry).
    pub linked: bool,
    /// (survey item 49) The corner reliefs planned so far: [x, y] where each leaves the walls'
    /// lap, [x, y] where it reaches, the tool's radius. They cut past the part's walls into its
    /// sharp corners as asked: the gouge checks report them apart.
    pub reliefs: Vec<[f64; 5]>,
    /// The passes of a kind of their own planned so far ([`Toolpath::passes`]).
    pub passes: Vec<PassSpan>,
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Builder {
        Builder {
            moves: Vec::new(),
            x: None,
            r: None,
            a: 0.0,
            p3: None,
            ramp_tan: 0.0,
            warnings: Vec::new(),
            stream: None,
            ticks: 0,
            hold: false,
            linked: false,
            reliefs: Vec::new(),
            passes: Vec::new(),
        }
    }

    /// A move kept: every [`crate::MOVES_TOLD_EVERY`] of them, the moves hook told the
    /// program's moves so far (it decides whether to pass them on).
    fn tick(&mut self) {
        if self.stream.is_none() || self.hold {
            return;
        }
        self.ticks += 1;
        if self.ticks >= crate::MOVES_TOLD_EVERY {
            self.ticks = 0;
            self.tell(None, true);
        }
    }

    /// Tell the moves hook (if any) this program's moves so far: `done`, an operation just
    /// planned (its number); `send`, false for moves only followed, not passed on.
    pub fn tell(&self, done: Option<u32>, send: bool) {
        if let Some((program, three)) = &self.stream {
            crate::moves_told(&crate::MovesSoFar {
                program,
                moves: &self.moves,
                three: *three,
                done,
                send,
            });
        }
    }

    /// Re-zero the A axis (the programs start with A = 0).
    pub fn reset_a(&mut self) {
        self.a = 0.0;
    }

    /// (K7) Hold the tool where it is for `s` seconds.
    pub fn dwell(&mut self, s: f64) {
        self.moves.push(Move::Dwell { s });
    }

    pub fn comment(&mut self, text: impl Into<String>) {
        self.moves.push(Move::Comment { text: text.into() });
    }

    pub fn operation(&mut self, id: u32, kind: &str) {
        self.moves.push(Move::Operation {
            id,
            kind: kind.to_string(),
            arcs: None,
            cycle: None,
            verbatim: None,
            verbatim_at: None,
            on_stock_from: None,
        });
    }

    pub fn tool_change(&mut self, tool: u32, rpm: u32) {
        self.moves.push(Move::ToolChange { tool, rpm });
    }

    pub fn rapid(&mut self, x: Option<f64>, r: Option<f64>, a: Option<f64>) {
        if x.is_some() {
            self.x = x;
        }
        if r.is_some() {
            self.r = r;
        }
        if let Some(a) = a {
            self.a = a;
        }
        if crate::budget::keep_move() {
            self.moves.push(Move::Rapid { x, r, a });
            self.tick();
        }
    }

    pub fn rapid_r(&mut self, r: f64) {
        self.rapid(None, Some(r), None);
    }

    pub fn rapid_x(&mut self, x: f64) {
        self.rapid(Some(x), None, None);
    }

    /// 3-axis rapid; the planner orders the axes (up first, then across, then down).
    pub fn rapid3(&mut self, x: Option<f64>, y: Option<f64>, z: Option<f64>) {
        let p = self.p3.get_or_insert([0.0, 0.0, 0.0]);
        if let Some(v) = x {
            p[0] = v;
        }
        if let Some(v) = y {
            p[1] = v;
        }
        if let Some(v) = z {
            p[2] = v;
        }
        if crate::budget::keep_move() {
            self.moves.push(Move::Rapid3 { x, y, z });
            self.tick();
        }
    }

    /// 3-axis feed move; dropped when shorter than 1e-6 mm.
    pub fn line3(&mut self, x: f64, y: f64, z: f64, axis: [f64; 3], feed: f64) {
        if let Some(p) = self.p3 {
            let l = ((x - p[0]).powi(2) + (y - p[1]).powi(2) + (z - p[2]).powi(2)).sqrt();
            if l < 1e-6 {
                return;
            }
        }
        self.p3 = Some([x, y, z]);
        // (past the planning budget the moves are not kept: see crate::budget)
        if !crate::budget::keep_move() {
            return;
        }
        self.moves.push(Move::Line3 {
            x,
            y,
            z,
            axis,
            feed,
        });
        self.tick();
    }

    pub fn plunge(&mut self, r: f64, feed: f64) {
        self.r = Some(r);
        if crate::budget::keep_move() {
            self.moves.push(Move::Plunge { r, feed });
            self.tick();
        }
    }

    /// Feed move; dropped when its true length is below 1e-6 mm.
    pub fn cut(&mut self, x: f64, r: f64, a: f64, feed: f64, plunge_cap: f64) {
        let (x0, r0) = (
            self.x.expect("cut before X is known"),
            self.r.expect("cut before Z is known"),
        );
        if true_length(x - x0, r - r0, a - self.a, r0, r) < 1e-6 {
            return;
        }
        // across: the travel along the surface (X and the arc at the mean radius)
        let across = true_length(x - x0, 0.0, a - self.a, r0, r);
        let plunge_cap = if r < r0 && gentle_descent(r0 - r, across, self.ramp_tan) {
            feed
        } else {
            plunge_cap
        };
        if crate::budget::keep_move() {
            self.moves.push(Move::Cut {
                x,
                r,
                a,
                feed,
                plunge_cap,
            });
            self.tick();
        }
        self.x = Some(x);
        self.r = Some(r);
        self.a = a;
    }
}

/// Serialize toolpaths as pretty JSON (used by `marcam toolpath`).
pub fn to_json(tps: &[Toolpath]) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(tps)
}
