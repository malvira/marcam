//! Job description: the JSON input format (schema version "0.1").

use crate::det::Det;
use serde::{Deserialize, Serialize};

/// The schema version this build reads and writes.
pub const SCHEMA_VERSION: &str = "0.1";

/// A complete CAM job: stock, part, tools and the programs to generate.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub schema_version: String,
    /// Machine profile id (see `profiles/`), used when no machine is given explicitly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub stock: Stock,
    /// Box stock for 3-axis (vise) setups, in work coordinates (Z up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_box: Option<StockBox>,
    /// A bar lying in the vise along X (`stock` its section): its axis at (Y, Z), the block
    /// `stock_box` round it (Z0 at its top). None: the block is the stock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_axis: Option<[f64; 2]>,
    /// That bar along "y" (its axis at (X, Z) then), or standing up "z" (at (X, Y)); None:
    /// along X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_along: Option<String>,
    /// A vise: the depth of the stock its jaws grip (mm up from the bottom of `stock_box`); the
    /// jaws stand beside its faces on the clamping axis ([`JawOrient`]: the Y faces unless the
    /// fixture says otherwise) up to there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jaws: Option<f64>,
    /// What holds the stock, as drawn and as the tool bodies are checked against (Mar's
    /// Fixture): the vise's jaws' length and opening, or the chuck and the tailstock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixture: Option<Fixture>,
    /// Radial clearance above the stock for safe rapids (mm).
    #[serde(default = "default_clearance")]
    pub clearance: f64,
    /// (Kiri:Moto set, K8) The setup's tabs: every cut-out (an outside contour down to the
    /// part's bottom, an outline's outside walls, 3D roughing's cut-out) with none of its own
    /// leaves them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<SetupTabs>,
    pub part: Part,
    pub tools: Vec<Tool>,
    pub spindle_rpm: u32,
    pub programs: Vec<Program>,
    /// The stock is what the previous setup left (simulated), turned and moved as this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<Carry>,
    /// How the G-code is written beyond the machine's post: work offset, header and footer
    /// lines, line numbers, comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<PostOptions>,
    /// A carried bar's ends along X (not saved); None: from -length to 0.
    #[serde(skip)]
    pub stock_x: Option<[f64; 2]>,
    /// That stock, once worked out ([`crate::carry::carry_stock`]; not saved): what planning
    /// and the simulation start from.
    #[serde(skip)]
    pub carried: Option<std::sync::Arc<crate::carry::Carried>>,
    /// And what cut it, moves and all (not saved): what the exact view draws it from
    /// ([`crate::exact`]).
    #[serde(skip)]
    pub before: Option<std::sync::Arc<crate::exact::Before>>,
}

/// A setup's own G-code options, on top of the machine's post.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PostOptions {
    /// The work offset the program runs in (`G54` .. `G59`, `G59.1` .. `G59.3`, `G54.1 P1`
    /// ..), written after the preamble; None: the controller's current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_offset: Option<String>,
    /// Lines written after the preamble (and the work offset), and before the postamble;
    /// `{tool}`, `{rpm}` and `{safe}` filled in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footer: Vec<String>,
    /// Number the lines (N10, N20, ...).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub line_numbers: bool,
    /// Leave out the comments (a controller that dislikes them).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_comments: bool,
    /// What the work zero (X0 Y0 Z0 of the program) is anchored to: the stock, the part, or a
    /// point picked on the model (see [`crate::work_zero`]). None: the setup's own zero (a vise's:
    /// the block's low X and Y corner and its top; the 4th axis's: the bar's front on the axis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zero: Option<crate::work_zero::WorkZero>,
    /// The work zero's offset from that, in the setup's coordinates (on the 4th axis: X only):
    /// the G-code's numbers are written from there; nothing planned changes (Mar: the WCS).
    #[serde(default, skip_serializing_if = "is_zero3")]
    pub origin: [f64; 3],
    /// A work zero on a probe feature on the 4th axis: the A angle (deg, in this setup) the
    /// operator probes and sets A0 at. The programs' A words are written from it, and the
    /// program no longer zeroes A where it starts. Filled in when the job is planned; not saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_origin: Option<f64>,
    /// (survey item 44) Fit the program's tools into a tool changer of this many slots (a
    /// Carvera's 6): each tool change to a slot, the tools loaded before it listed, and a stop
    /// (`M0`) before each tool to swap in by hand, the one wanted furthest ahead giving up its
    /// slot. None: the tools' own numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changer_slots: Option<u32>,
}

impl PostOptions {
    /// What is wrong with them, if anything.
    pub fn check(&self) -> Result<(), String> {
        if let Some(w) = &self.work_offset {
            let ok = matches!(
                w.as_str(),
                "G54" | "G55" | "G56" | "G57" | "G58" | "G59" | "G59.1" | "G59.2" | "G59.3"
            ) || w.strip_prefix("G54.1 P").is_some_and(|n| {
                !n.is_empty() && n.len() <= 3 && n.bytes().all(|c| c.is_ascii_digit())
            });
            if !ok {
                return Err(format!(
                    "work offset {w:?}: G54 to G59, G59.1 to G59.3, or G54.1 P1 and up"
                ));
            }
        }
        if self.origin.iter().any(|v| !v.is_finite()) {
            return Err("the work zero must be numbers".into());
        }
        for l in self.header.iter().chain(&self.footer) {
            if l.contains('\n') || l.contains('\r') {
                return Err("a header or footer line holds a line break: one line each".into());
            }
        }
        Ok(())
    }
}

/// Stock carried over from the previous setup: its setup, and how a point there maps to this
/// setup's work coordinates (`rotate` it, `turn` it, then add `shift`). A rotation, or a block
/// going on as a bar (or back), carries the cut result as a mesh ([`crate::carry_mesh`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Carry {
    pub from: String,
    /// Degrees about X, then Y, then Z (before the turn).
    #[serde(default, skip_serializing_if = "is_zero3")]
    pub rotate: [f64; 3],
    #[serde(default, skip_serializing_if = "Turn::is_none")]
    pub turn: Turn,
    #[serde(default)]
    pub shift: [f64; 3],
}

impl Carry {
    /// A point of the previous setup in this one.
    pub fn map(&self, p: [f64; 3]) -> [f64; 3] {
        let p = if self.rotate == [0.0; 3] {
            p
        } else {
            crate::carry_mesh::apply(crate::carry_mesh::rotation(self.rotate), p)
        };
        let q = self.turn.apply(p);
        [
            q[0] + self.shift[0],
            q[1] + self.shift[1],
            q[2] + self.shift[2],
        ]
    }
}

fn default_clearance() -> f64 {
    3.0
}

/// Which way a vise's jaws clamp, and which of them is the fixed one. Seen from the front of
/// the machine (X to the right, Y to the back). `YFront` is the default and what a setup saved
/// before orientations had: jaws at the block's Y faces. A project written by the app says its own.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JawOrient {
    /// Jaws at the block's Y faces (clamping front to back), the fixed one at the front (low Y).
    #[default]
    YFront,
    /// Jaws at the Y faces, the fixed one at the back.
    YBack,
    /// Jaws at the block's X faces (clamping left to right), the fixed one on the left (low X):
    /// the Makera Z1's vise.
    XLeft,
    /// Jaws at the X faces, the fixed one on the right.
    XRight,
}

impl JawOrient {
    /// The axis the jaws clamp along (0 X, 1 Y): their inner faces stand at the block's faces
    /// on it.
    pub fn clamp_axis(self) -> usize {
        match self {
            JawOrient::XLeft | JawOrient::XRight => 0,
            JawOrient::YFront | JawOrient::YBack => 1,
        }
    }
    /// The other horizontal axis: the way the jaws are long.
    pub fn along_axis(self) -> usize {
        1 - self.clamp_axis()
    }
    /// Whether the fixed jaw is at the high end of the clamping axis.
    pub fn fixed_high(self) -> bool {
        matches!(self, JawOrient::XRight | JawOrient::YBack)
    }
    pub fn is_default(&self) -> bool {
        *self == JawOrient::YFront
    }
    /// The clamping axis' letter, for messages.
    pub fn clamp_letter(self) -> char {
        ['X', 'Y'][self.clamp_axis()]
    }
}

/// What holds the stock (see [`Job::fixture`]); every size optional (None: the usual).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Fixture {
    /// A vise: which way its jaws clamp (default: at the Y faces, as before orientations).
    #[serde(default, skip_serializing_if = "JawOrient::is_default")]
    pub jaw_orient: JawOrient,
    /// A vise: its jaws' length along their faces (X for jaws at the Y faces, Y for jaws at the
    /// X faces; mm; None: the block's and 10 mm past each end).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jaw_width: Option<f64>,
    /// A vise: the jaws' own height (mm, drawn).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jaw_height: Option<f64>,
    /// A vise: between the jaws (mm; None: the block's size across them, gripped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<f64>,
    /// The 4th axis: the chuck's diameter (mm; present: checked against the tool) and its
    /// body's length behind the bar's back end (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chuck_diameter: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chuck_length: Option<f64>,
    /// The bar's length held in the chuck's jaws (mm, from its back end).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grip: Option<f64>,
    /// A tailstock: its centre's rim at X `tailstock_x` (mm; None: the bar's front, X0), its
    /// point `centre_depth` into the bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailstock_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centre_depth: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tailstock: bool,
}

impl Fixture {
    /// The chuck: (x from, x to, radius) for a bar `length` long (its back at -length).
    pub fn chuck(&self, length: f64) -> Option<(f64, f64, f64)> {
        let d = self.chuck_diameter?;
        let grip = self.grip.unwrap_or(0.0).max(0.0);
        Some((
            -length - self.chuck_length.unwrap_or(30.0),
            -length + grip,
            d / 2.0,
        ))
    }

    /// The tailstock: its point's X, the centre's depth (its cone 60° across), the quill's
    /// radius.
    pub fn tailstock(&self) -> Option<(f64, f64, f64)> {
        self.tailstock.then(|| {
            let depth = self.centre_depth.unwrap_or(3.0).max(0.0);
            (self.tailstock_x.unwrap_or(0.0) - depth, depth, 12.0)
        })
    }
}

impl Job {
    /// Parse a job from JSON text.
    /// A 0.1 job from its file's text: JSON, or the same as TOML.
    pub fn from_json(text: &str) -> Result<Job, serde_json::Error> {
        match crate::project_file::to_json_text(text) {
            Ok(t) => serde_json::from_str(&t),
            Err(e) => Err(serde::de::Error::custom(e)),
        }
    }

    /// Radius (Z) at which X and A rapids are safe.
    pub fn safe_r(&self) -> f64 {
        // rounded up to the G-code's micron: a bar's corner radius (a hex's, 12.1243...) would
        // otherwise be written a hair below the safe radius itself
        ((self.stock.radius + self.clearance) * 1000.0 - 1e-6).ceil() / 1000.0
    }

    /// How the vise's jaws stand (the Y faces unless the fixture says otherwise).
    pub fn jaw_orient(&self) -> JawOrient {
        self.fixture
            .as_ref()
            .map_or(JawOrient::YFront, |f| f.jaw_orient)
    }

    /// Look up a tool by number.
    pub fn tool(&self, number: u32) -> Option<&Tool> {
        self.tools.iter().find(|t| t.number == number)
    }
}

/// Rectangular block, held in a vise: corners in work coordinates (Z up).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct StockBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Bar stock, held on the rotary axis: round, or (with `section`) square, rectangular or
/// hexagonal, its corners at `radius` (what clearances and roughing start from).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stock {
    pub radius: f64,
    pub length: f64,
    /// Not round: the bar's cross-section about the axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
}

/// A bar's cross-section about the rotary axis. Angles are in degrees about +X from +Y
/// towards +Z (the simulation's angle), the axis at the section's centre.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Section {
    /// A regular polygon (4: square, 6: hexagon) `across_flats` wide, one flat facing
    /// `angle` (0: a flat on top, facing +Z).
    Polygon {
        sides: u32,
        across_flats: f64,
        #[serde(default)]
        angle: f64,
    },
    /// A rectangle `width` along Y by `height` along Z, turned by `angle`.
    Rect {
        width: f64,
        height: f64,
        #[serde(default)]
        angle: f64,
    },
}

impl Section {
    /// Distance from the axis to the section's edge at angle `phi` (radians, from +Y towards
    /// +Z).
    pub fn radius_at(&self, phi: f64) -> f64 {
        use std::f64::consts::{FRAC_PI_2, TAU};
        match *self {
            Section::Polygon {
                sides,
                across_flats,
                angle,
            } => {
                let n = sides.max(3) as f64;
                let step = TAU / n;
                // from the first flat's normal (up, turned by `angle`)
                let d = (phi - FRAC_PI_2 - angle.to_radians()).rem_euclid(step);
                let d = if d > step / 2.0 { d - step } else { d };
                across_flats / 2.0 / d.dcos()
            }
            Section::Rect {
                width,
                height,
                angle,
            } => {
                let p = phi - angle.to_radians();
                let (c, s) = (p.dcos().abs(), p.dsin().abs());
                let a = if c > 1e-12 {
                    width / 2.0 / c
                } else {
                    f64::INFINITY
                };
                let b = if s > 1e-12 {
                    height / 2.0 / s
                } else {
                    f64::INFINITY
                };
                a.min(b)
            }
        }
    }

    /// The radius that encloses the section (its corners).
    pub fn corner_radius(&self) -> f64 {
        match *self {
            Section::Polygon {
                sides,
                across_flats,
                ..
            } => across_flats / 2.0 / (std::f64::consts::PI / sides.max(3) as f64).dcos(),
            Section::Rect { width, height, .. } => (width / 2.0).dhypot(height / 2.0),
        }
    }
}

impl Stock {
    /// The bar's outline about its axis, counter-clockwise from +Y: `n` points (y, z).
    pub fn outline(&self, n: usize) -> Vec<[f64; 2]> {
        (0..n)
            .map(|k| {
                let phi = k as f64 * std::f64::consts::TAU / n as f64;
                let r = self.radius_at(phi);
                [r * phi.dcos(), r * phi.dsin()]
            })
            .collect()
    }

    /// The bar lying in a vise along X from 0 to its length: the block round it (its low Y side
    /// at 0, its top at Z0) and where its axis is (Y, Z).
    /// The bar in a vise along `along` ("x" or None, "y", "z": standing up): the block round
    /// it (X and Y from 0, Z0 at its top) and where its axis is across it (along X: (Y, Z);
    /// along Y: (X, Z); standing: (X, Y)). Its section's Y runs along the vise's X when not
    /// along X, its Z up (along Y) or along Y (standing).
    pub fn lying_along(&self, along: Option<&str>) -> Result<(StockBox, [f64; 2]), String> {
        let (sb, axis) = self.lying();
        let (w, h) = (sb.max[1], -sb.min[2]);
        Ok(match along.unwrap_or("x") {
            "x" => (sb, axis),
            "y" => (
                StockBox {
                    min: [0.0, 0.0, -h],
                    max: [w, self.length, 0.0],
                },
                axis,
            ),
            "z" => (
                StockBox {
                    min: [0.0, 0.0, -self.length],
                    max: [w, h, 0.0],
                },
                // (the section's Y along X, its Z along Y: its lowest at Y0)
                [axis[0], h + axis[1]],
            ),
            a => return Err(format!("a bar along {a:?}: use \"x\", \"y\" or \"z\"")),
        })
    }

    pub fn lying(&self) -> (StockBox, [f64; 2]) {
        let pts = self.outline(1440);
        let (mut y0, mut y1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for [y, z] in &pts {
            y0 = y0.min(*y);
            y1 = y1.max(*y);
            z0 = z0.min(*z);
            z1 = z1.max(*z);
        }
        (
            StockBox {
                min: [0.0, 0.0, z0 - z1],
                max: [self.length, y1 - y0, 0.0],
            },
            [-y0, -z1],
        )
    }

    /// The top of the bar's section at `dy` from its axis (across, along Y); None beside it.
    pub fn top_at(&self, dy: f64, outline: &[[f64; 2]]) -> Option<f64> {
        let mut top: Option<f64> = None;
        for k in 0..outline.len() {
            let [ya, za] = outline[k];
            let [yb, zb] = outline[(k + 1) % outline.len()];
            let (lo, hi) = (ya.min(yb), ya.max(yb));
            if dy < lo || dy > hi {
                continue;
            }
            let z = if (yb - ya).abs() < 1e-12 {
                za.max(zb)
            } else {
                za + (zb - za) * (dy - ya) / (yb - ya)
            };
            top = Some(top.map_or(z, |t: f64| t.max(z)));
        }
        top
    }

    /// Distance from the axis to the bar's surface at angle `phi` (radians).
    pub fn radius_at(&self, phi: f64) -> f64 {
        self.section
            .map_or(self.radius, |s| s.radius_at(phi).min(self.radius))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Part {
    /// Revolved profile (used by `rotary_turning`, and as the finishing surface when no mesh
    /// is given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// Triangle mesh of the finished part (STL or 3MF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshSource>,
}

/// A half turn of the part (or stock) between setups: a flip about X or Y (the other side up),
/// or a turn about Z (end for end in the vise). Turns compose: two flips about X and Y are a
/// turn about Z.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    #[default]
    None,
    /// 180 degrees about X: Y and Z change sign.
    X180,
    /// 180 degrees about Y: X and Z change sign.
    Y180,
    /// 180 degrees about Z: X and Y change sign.
    Z180,
}

impl Turn {
    pub fn is_none(&self) -> bool {
        *self == Turn::None
    }

    /// The signs it gives X, Y and Z.
    pub fn signs(self) -> [f64; 3] {
        match self {
            Turn::None => [1.0, 1.0, 1.0],
            Turn::X180 => [1.0, -1.0, -1.0],
            Turn::Y180 => [-1.0, 1.0, -1.0],
            Turn::Z180 => [-1.0, -1.0, 1.0],
        }
    }

    /// The point turned.
    pub fn apply(self, p: [f64; 3]) -> [f64; 3] {
        let s = self.signs();
        [s[0] * p[0], s[1] * p[1], s[2] * p[2]]
    }

    /// `self` after `first`.
    pub fn after(self, first: Turn) -> Turn {
        let (a, b) = (self.signs(), first.signs());
        match [a[0] * b[0], a[1] * b[1], a[2] * b[2]] {
            [x, y, _] if x > 0.0 && y > 0.0 => Turn::None,
            [x, _, _] if x > 0.0 => Turn::X180,
            [_, y, _] if y > 0.0 => Turn::Y180,
            _ => Turn::Z180,
        }
    }

    /// Whether it turns the part over (its top to the bottom).
    pub fn flips(self) -> bool {
        matches!(self, Turn::X180 | Turn::Y180)
    }
}

fn is_zero3(v: &[f64; 3]) -> bool {
    v.iter().all(|x| *x == 0.0)
}

fn ones3() -> [f64; 3] {
    [1.0; 3]
}

fn is_ones3(v: &[f64; 3]) -> bool {
    v.iter().all(|x| *x == 1.0)
}

/// Where the part mesh comes from and how it sits on the rotary axis.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeshSource {
    /// Path, relative to the job file.
    pub file: String,
    /// Mesh axis that becomes the rotary X axis.
    #[serde(default)]
    pub axis: crate::mesh::Axis,
    /// Turned after the axis mapping: degrees about X, then Y, then Z (the part's
    /// orientation in its setup: a quarter turn, laid on a face, any angle).
    #[serde(default, skip_serializing_if = "is_zero3")]
    pub rotate: [f64; 3],
    /// (Mar #30) Scaled along X, Y and Z (1: as in the file), right after the axis mapping and
    /// before the turn, about the file's origin: the page keeps the part's middle where it was by
    /// moving it (`translate`) as it scales. Always above 0.
    #[serde(default = "ones3", skip_serializing_if = "is_ones3")]
    pub scale: [f64; 3],
    /// Turned after that (a setup that turns the part over or end for end).
    #[serde(default, skip_serializing_if = "Turn::is_none")]
    pub turn: Turn,
    /// Translation applied after the axis mapping and the turn (mm).
    #[serde(default)]
    pub translate: [f64; 3],
    /// The file is a grayscale image (PNG or PGM) to build a relief from, not a mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::relief::ImageRelief>,
    /// The file is a SolidCraft design's part, built at these values: the design and the values
    /// asked of it (the mesh itself is `file`, read as any part is). Kept for the hosts that build
    /// designs (the web app, `marcam-step`); the engine reads only `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solidcraft: Option<SolidCraftSource>,
}

/// A part built from a SolidCraft design (see [`MeshSource::solidcraft`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SolidCraftSource {
    /// The design file (`.sc`), relative to the project as `file` is.
    pub file: String,
    /// The values changed from the design's own: parameter name → expression (`30 mm`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub values: std::collections::BTreeMap<String, String>,
    /// The configuration row applied before `values`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<String>,
}

impl MeshSource {
    /// The part from the file's bytes, placed as this source says: an STL/3MF mesh, or the
    /// relief built from an image; then the axis mapping and translation.
    pub fn mesh(&self, bytes: &[u8]) -> Result<crate::Mesh, crate::mesh::MeshError> {
        // (several part files given: this one's)
        let bytes = crate::mesh::bundle_file(bytes, &self.file)?;
        let m = match &self.image {
            Some(r) => crate::relief::relief_mesh(&crate::relief::decode_gray(bytes)?, r),
            None => crate::Mesh::from_bytes(bytes)?,
        };
        self.placed(m)
    }

    /// A part as read, placed as this source says (scale, axis mapping, turn, translation).
    pub fn placed(&self, m: crate::Mesh) -> Result<crate::Mesh, crate::mesh::MeshError> {
        if self.scale.iter().any(|k| !(k.is_finite() && *k > 0.0)) {
            return Err(crate::mesh::MeshError::Format(format!(
                "{}: its scale must be above 0",
                self.file
            )));
        }
        Ok(m.oriented_scaled(
            self.axis,
            self.scale,
            self.rotate,
            self.turn,
            self.translate,
        ))
    }

    /// [`MeshSource::mesh`] from the file, relative to `dir`.
    pub fn load(&self, dir: &std::path::Path) -> Result<crate::Mesh, crate::mesh::MeshError> {
        let path = dir.join(&self.file);
        let data = std::fs::read(&path)
            .map_err(|e| crate::mesh::MeshError::Io(format!("{}: {e}", path.display())))?;
        // (the file a design the program reads: built, at the values this source names)
        let read = if crate::mesh::is_design_name(&self.file) && self.image.is_none() {
            let (values, row) = match &self.solidcraft {
                Some(sc) => (
                    sc.values
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    sc.configuration.as_deref(),
                ),
                None => (Vec::new(), None),
            };
            crate::mesh::read_design(&data, &values, row).and_then(|d| self.placed(d.mesh))
        } else {
            self.mesh(&data)
        };
        read.map_err(|e| match e {
            crate::mesh::MeshError::Format(s) => {
                crate::mesh::MeshError::Format(format!("{}: {s}", path.display()))
            }
            other => other,
        })
    }
}

/// Revolved profile: `[x, r]` points in ascending x. Two consecutive points with the same x
/// form a step; at the step itself the +x side wins. Read from points written front to back
/// (descending x) too: they are turned round. Points must be finite, with radii not below 0,
/// and x must not go back and forth.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(try_from = "ProfileText")]
pub struct Profile {
    pub points: Vec<[f64; 2]>,
    /// Radius left past the last point (toward +x). Defaults to the last point's radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beyond_front: Option<f64>,
}

/// A profile as written, before [`Profile::normalized`].
#[derive(Deserialize)]
struct ProfileText {
    points: Vec<[f64; 2]>,
    #[serde(default)]
    beyond_front: Option<f64>,
}

impl TryFrom<ProfileText> for Profile {
    type Error = String;
    fn try_from(t: ProfileText) -> Result<Profile, String> {
        Profile {
            points: t.points,
            beyond_front: t.beyond_front,
        }
        .normalized()
    }
}

impl Profile {
    /// The profile in ascending x (points written front to back turned round), or why it
    /// cannot be one: a point not finite or with a negative radius, or x going back and
    /// forth.
    pub fn normalized(mut self) -> Result<Profile, String> {
        if let Some((i, p)) = self
            .points
            .iter()
            .enumerate()
            .find(|(_, p)| !(p[0].is_finite() && p[1].is_finite() && p[1] >= 0.0))
        {
            return Err(format!(
                "profile point {} [{}, {}]: x and the radius must be numbers, the radius 0 or more",
                i + 1,
                p[0],
                p[1]
            ));
        }
        if self
            .beyond_front
            .is_some_and(|r| !(r.is_finite() && r >= 0.0))
        {
            return Err("profile beyond_front: a radius of 0 or more".into());
        }
        if let (Some(a), Some(b)) = (self.points.first(), self.points.last()) {
            if a[0] > b[0] {
                self.points.reverse();
            }
        }
        if let Some(i) = self.points.windows(2).position(|w| w[1][0] < w[0][0]) {
            return Err(format!(
                "profile points {} and {}: x goes back (from {} to {}); a revolved profile's points run one way along the axis",
                i + 1,
                i + 2,
                self.points[i][0],
                self.points[i + 1][0]
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tool {
    pub number: u32,
    pub description: String,
    #[serde(flatten)]
    pub shape: ToolShape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute_length: Option<f64>,
    /// Shank diameter above the flutes (default: the cutting diameter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank_diameter: Option<f64>,
    /// Length of the cone above the flutes, from the cutting diameter to the shank's (mm;
    /// default: none, the shank straight from the flutes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank_taper: Option<f64>,
    /// Diameter of the neck between the flutes and the shank (or its cone), when it is ground
    /// narrower than the cut (mm; default: the cutting diameter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck_diameter: Option<f64>,
    /// How far above the tip the neck reaches, where the cone or the shank starts (mm;
    /// default: the flute length, no neck).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck_length: Option<f64>,
    /// The only operation type it is for (`"drill"`, `"thread_mill"`; default: any its shape
    /// suits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    /// A thread mill's pitches, mm (smallest, largest), from its library: a thread mill
    /// planned for another pitch is refused (default: any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<[f64; 2]>,
    /// Length from the tip to the holder (default: flute length + 5 mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stickout: Option<f64>,
    /// Holder (collet nut) diameter (default 20 mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_diameter: Option<f64>,
    /// Holder length above the stickout (default 30 mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_length: Option<f64>,
    /// Its finish in the setup's material, from a finish test (filled in from the tool
    /// library: see [`crate::finish_profile`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<Box<crate::finish_profile::FinishProfile>>,
    /// (survey item 39) Its cutting edges' radius (mm, a few microns: 0.002 to 0.005 for
    /// carbide): with it set, cuts are fed fast enough for a clean chip (see
    /// [`crate::feed_guard`]). None: no guard (as before).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_radius: Option<f64>,
    /// (survey item 39) Its runout in the spindle (mm, measured): over half the guard's chip,
    /// one flute is counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runout: Option<f64>,
    /// Its number of flutes (from the tool library when the edge radius is set; 2 if not known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flutes: Option<u32>,
    /// (survey item 41) A flat tool's corner radius (mm): a bull nose. The 3D finishes and
    /// roughing then drop it as one (the flat across its middle, the torus round it) and a
    /// scallop sets its stepover as the flat's width plus its corner's cusp. None: a square
    /// corner (as before). The simulation and checks cut with it too ([`crate::tool_cutter`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
}

impl Tool {
    /// A tool with only its number, description and shape given (everything else default).
    pub fn new(number: u32, description: &str, shape: ToolShape) -> Tool {
        Tool {
            number,
            description: description.into(),
            shape,
            flute_length: None,
            shank_diameter: None,
            shank_taper: None,
            neck_diameter: None,
            neck_length: None,
            only: None,
            pitch: None,
            stickout: None,
            holder_diameter: None,
            holder_length: None,
            finish: None,
            edge_radius: None,
            runout: None,
            flutes: None,
            corner_radius: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolShape {
    /// Flat endmill.
    Flat { diameter: f64 },
    /// Ball endmill.
    Ball { diameter: f64 },
    /// V-bit with the given included angle (degrees). `diameter` (largest cutting diameter)
    /// is needed for mesh finishing.
    Vbit {
        angle: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<f64>,
    },
    /// Tapered ball end mill: a ball of `tip_diameter` blending into a cone whose sides are
    /// `taper_angle` (deg) from the axis, up to `diameter`. A taper of 0 is a ball end mill
    /// of the tip's size.
    TaperedBall {
        tip_diameter: f64,
        taper_angle: f64,
        diameter: f64,
    },
}

/// One output file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Program {
    pub name: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Re-zero A at the start of the program.
    #[serde(default)]
    pub reset_a: bool,
    pub operations: Vec<Operation>,
}

impl Serialize for Operation {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Operation::serialize(self, s)
    }
}

/// Every host reads operations here (project files, jobs, the CLI, MCP, the web app), so a
/// retired operation is migrated in one place: see [`migrate_operation`] (Rotary finish is read
/// as Rotary parallel, the same toolpath, identical G-code).
impl<'de> Deserialize<'de> for Operation {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut v = serde_json::Value::deserialize(d)?;
        migrate_operation(&mut v);
        Operation::deserialize(v).map_err(D::Error::custom)
    }
}

/// The type name of the retired Rotary finish (kept readable for good: old projects, jobs and
/// scripts, and `ops defaults rotary_finish`, which answers with Rotary parallel's).
pub const RETIRED_ROTARY_FINISH: &str = "rotary_finish";

/// An operation's JSON with a retired form as the operation that replaced it: a `rotary_finish`
/// is a `rotary_parallel` (they were one struct and one toolpath, identical G-code), its pattern
/// "along" (and "line") its "line", "around" (and "spiral") its "spiral", "circular" as it was;
/// every other field kept. Whether it changed. The same rule is `migrateOperations` in
/// `web/project.js`.
pub fn migrate_operation(op: &mut serde_json::Value) -> bool {
    if op.get("type").and_then(|t| t.as_str()) != Some(RETIRED_ROTARY_FINISH) {
        return false;
    }
    op["type"] = serde_json::Value::from("rotary_parallel");
    let now = match op.get("pattern").and_then(|p| p.as_str()) {
        Some("along") => Some("line"),
        Some("around") => Some("spiral"),
        _ => None,
    };
    if let Some(now) = now {
        op["pattern"] = serde_json::Value::from(now);
    }
    true
}

/// A waterline's fields: a [`Raster3d`]'s without the pass direction, pattern and spacing
/// (it cuts levels, `step_down` apart; its `scallop`, survey item 30, sets them when > 0).
fn waterline_fields<S: serde::Serializer>(r: &Raster3d, s: S) -> Result<S::Ok, S::Error> {
    let mut v = serde_json::to_value(r).map_err(serde::ser::Error::custom)?;
    if let Some(m) = v.as_object_mut() {
        for k in ["angle", "pattern", "stepover"] {
            m.remove(k);
        }
    }
    v.serialize(s)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", remote = "Self")]
pub enum Operation {
    RotaryTurning(RotaryTurning),
    HelicalKnurl(HelicalKnurl),
    FlankChamfer(FlankChamfer),
    /// Rotary thread milling: an outside screw thread round the bar, a V-bit standing over
    /// the axis while A turns and X advances a lead a turn (single-point threading).
    RotaryThread(RotaryThread),
    /// Rotary parallel (simultaneous 4-axis finishing): lines along X, rings round the axis,
    /// or a spiral, the A axis moving with X and the radius.
    RotaryParallel(RotaryFinish),
    /// Rotary flowline (morph): passes following the channels between the part's walls,
    /// A and X together.
    RotaryFlowline(RotaryFlowline),
    /// Rotary wall finishing: waterlines on the walls radiating from the axis, A and X
    /// together along their twist.
    RotaryWall(RotaryWall),
    /// Rotary pocket roughing: a pocket round the bar cleared level by level in radius,
    /// adaptively (a steady load), A and X together.
    RotaryPocket(RotaryPocket),
    /// Rotary deburring: the part's sharp edges chamfered with a V-bit along them, A and X
    /// together.
    RotaryDeburr(RotaryDeburr),
    RotaryRough(RotaryRough),
    Face(Face),
    Pocket(Pocket),
    Drill(Drill),
    Bore(Bore),
    /// A bore, pocket or boss machined into the stock for the operator to probe in a later
    /// setup (the work zero can sit on its centre): cut as the Bore or Pocket it stands for.
    ProbeFeature(ProbeFeature),
    Contour(Contour),
    /// Outline (Kiri:Moto's): the part's walls profiled at every step-down with nothing picked,
    /// outside, inside or both, following walls that change with depth.
    Outline(Outline),
    Trace(Trace),
    Raster3d(Raster3d),
    /// 3D roughing: the parallel raster with a flat (or ball) tool in step-down levels,
    /// leaving stock for the finish.
    Rough3d(Raster3d),
    /// 3D waterline finishing: the part's steep walls cut round at constant Z levels, where
    /// a parallel finish's passes run down them too far apart.
    #[serde(serialize_with = "waterline_fields")]
    Waterline(Raster3d),
    /// Adaptive finishing (surface finish): rows, levels and corner passes by the surface's
    /// slope and curvature, one scallop height all over.
    AdaptiveFinish(AdaptiveFinish),
    /// The part's surface round the bar finished to one scallop height, region by region.
    RotaryAdaptiveFinish(RotaryAdaptiveFinish),
    Engrave(Engrave),
    Vcarve(Vcarve),
    Parting(Parting),
    /// 3-axis: chamfer or deburr the top edges of outlines and holes with a V-bit.
    Chamfer(Chamfer),
    /// 3-axis: mill threads in holes or on bosses, on a helix.
    ThreadMill(ThreadMill),
    /// A toolpath written elsewhere (G-code or JSON moves: an AI through MCP, a person's
    /// script), planned, simulated, checked and posted like marcam's own.
    Custom(Custom),
    /// A program from a `.nc` file imported whole (Mar: "import nc"): like a custom toolpath,
    /// but its tool changes (`T` with `M6`) are the project's tools by number, changed in the
    /// middle of the operation, and its coordinates are the setup's, so it cuts the project's
    /// stock. Not posted verbatim.
    ImportNc(Custom),
}

/// A custom toolpath (Mar: "full custom toolpaths, 3 axis and 4 axis ... via MCP where AI
/// would upload a custom generated gcode"): `gcode` (or `moves`, JSON) in the setup's frame,
/// read by [`crate::gcode_in`]: on a vise X Y Z (the tool tip, the setup's WCS); on the 4th
/// axis X along the bar, Z the radius, A degrees. Posted through the machine's post, or with
/// `verbatim` its own lines as given (still simulated and checked).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Custom {
    pub tool: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gcode: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<crate::gcode_in::JsonMove>,
    /// Post its own lines as given, not re-posted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verbatim: bool,
    /// The feed of feed moves before the program's first F (mm/min).
    pub feed: f64,
    /// The fastest descent (mm/min) on the 4th axis (where the posts slow plunges).
    pub plunge_feed: f64,
}

/// 3-axis: chamfer (or deburr) the top edges of closed outlines (`side`: "outside" for the
/// part's outline or a boss, "inside" for a pocket's edge) and of round holes, `width` wide,
/// with a V-bit (see [`crate::strategy::edges`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chamfer {
    pub tool: u32,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Rotary setups: the A angle (deg) the part is indexed to (indexed 3+1).
    #[serde(default)]
    pub index_a: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<[f64; 2]>>,
    #[serde(default = "default_outside")]
    pub side: String,
    /// Round holes: [x, y, diameter].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<[f64; 3]>,
    /// (survey item 42) "outline" (the paths and holes at one height, as before) or "part": the
    /// part's own sharp edges with a face looking up, at any height (a vise; see
    /// [`crate::strategy::edges::part_chamfer`]).
    #[serde(
        default = "default_chamfer_edges",
        skip_serializing_if = "is_default_chamfer_edges"
    )]
    pub edges: String,
    /// (edges "part") An edge: where the faces turn by this much or more (degrees).
    #[serde(
        default = "default_edge_angle",
        skip_serializing_if = "is_default_edge_angle"
    )]
    pub min_angle: f64,
    /// (edges "part") Only edges within these X and Y (None: all).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_range: Option<[f64; 2]>,
    /// The chamfer's width on the top face (mm).
    pub width: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// How much deeper the tip goes than the chamfer needs, so the cone cuts, not the point.
    #[serde(default = "default_tip_clearance")]
    pub tip_clearance: f64,
    #[serde(default = "default_direction")]
    pub direction: String,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

fn default_outside() -> String {
    "outside".into()
}

fn default_chamfer_edges() -> String {
    "outline".into()
}

fn is_default_chamfer_edges(v: &String) -> bool {
    v == "outline"
}

fn default_edge_angle() -> f64 {
    45.0
}

fn is_default_edge_angle(v: &f64) -> bool {
    *v == 45.0
}

fn default_tip_clearance() -> f64 {
    0.2
}

/// 3-axis: mill a thread (`diameter` its nominal, `pitch`, `depth` long from the top) in a
/// hole (`internal`) or on a boss at each of `points`, with a thread mill (a V-bit or flat
/// tool; its radius at the tip cuts the profile) on a helix, in radial `passes` (see
/// [`crate::strategy::edges`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThreadMill {
    pub tool: u32,
    /// Stock to leave on the walls (mm, across): for a finish after it (Mar). Negative: cut
    /// past them.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    #[serde(default)]
    pub index_a: f64,
    pub points: Vec<[f64; 2]>,
    pub diameter: f64,
    pub pitch: f64,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    #[serde(default = "default_true")]
    pub internal: bool,
    /// "right" or "left".
    #[serde(default = "default_right")]
    pub hand: String,
    #[serde(default = "default_direction")]
    pub direction: String,
    /// The thread's radial depth; None: ISO metric's for the pitch (0.541 P inside, 0.613 P
    /// outside).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_depth: Option<f64>,
    #[serde(default = "default_one")]
    pub passes: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub spring_passes: u32,
    pub feed: f64,
    pub plunge_feed: f64,
}

fn default_right() -> String {
    "right".into()
}

fn default_one() -> u32 {
    1
}

/// One of several features a facing, pocket or contour works on, each in turn (the ones
/// picked: the ovals of a part): its outline(s) and depth (and top, side for a contour).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Region {
    /// Closed outlines, even-odd (facing, pocket).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<[f64; 2]>>,
    /// A closed outline (contour).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f64; 2]>,
    /// "outside", "inside" or "on" (contour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    pub depth: f64,
    /// (pocket) Its floor is the part's, of any shape: see [`Pocket::follow_floor`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_floor: bool,
}

impl Region {
    /// The middle of its outline(s): where the tool goes to it.
    pub fn centre(&self) -> [f64; 2] {
        let pts: Vec<[f64; 2]> = self
            .paths
            .first()
            .cloned()
            .unwrap_or_else(|| self.path.clone());
        if pts.is_empty() {
            return [0.0, 0.0];
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    }
}

/// The order to work `regions` in from `start`: nearest next (short travels between them).
pub fn region_order(regions: &[Region], start: [f64; 2]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..regions.len()).collect();
    let mut at = start;
    let mut out = Vec::new();
    while !left.is_empty() {
        let (k, _) = left
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let c = regions[i].centre();
                (k, (c[0] - at[0]).dhypot(c[1] - at[1]))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let i = left.remove(k);
        at = regions[i].centre();
        out.push(i);
    }
    out
}

/// 3-axis: face the top of the stock down by `depth`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Face {
    pub tool: u32,
    /// Stock to leave on the walls (mm, across): for a finish after it (Mar). Negative: cut
    /// past them.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Start from the stock as the operations before it in the setup (and a stock carried
    /// in) left it: no pass wholly above the material in the tool's way (Mar). Off: from the
    /// stock's top, as planned before.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Rotary setups: the A angle (deg) the part is indexed to before this 3-axis
    /// operation (indexed 3+1). Vise setups: must be 0.
    #[serde(default)]
    pub index_a: f64,
    pub depth: f64,
    pub step_down: f64,
    /// Stepover as a fraction of the tool diameter.
    pub stepover: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Where to face (even-odd outlines: a picked face's outline and its openings); the tool
    /// stays inside, a radius in from the outline. Empty: the whole stock top.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<[f64; 2]>>,
    /// Several faces, each faced in turn to its own depth (then `paths`/`depth` are unused).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
    /// (Mar: "a way to clear all the remaining stock") face everything of the stock at its
    /// depth, out to the stock's edges (its corners too), around what of the part stands above
    /// that level (checked against the part, never into it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_to_stock: bool,
    /// (Mar: "a boundary offset in only one direction") the boundary offset grows the picked
    /// outline outward only, not into its openings (what of the part stands inside them).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outward_only: bool,
    /// Grow the faced area this far past its boundary (mm; the picked faces' outlines, or the
    /// stock's), or shrink it (negative).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub boundary_offset: f64,
    /// How it gets from one cut to the next ([`Link`], survey item 27).
    #[serde(default, skip_serializing_if = "is_default_link")]
    pub link: Link,
    /// (Mar: "3axis facing should have handles to set full boundary as well as depth") the
    /// faced area's X extent (mm, either order), in place of the stock's: the passes overhang
    /// and stop short of it as they do the stock's edges. None: the stock's. Not used with
    /// `paths` or `regions` (a picked face's outline bounds those).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_range: Option<[f64; 2]>,
    /// The faced area's Y extent (mm, either order), as `x_range`. None: the stock's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_range: Option<[f64; 2]>,
}

/// 3-axis: rectangular pocket `[x0, y0, x1, y1]`, `depth` below `top` (default: stock top).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pocket {
    pub tool: u32,
    /// Stock to leave on the walls (mm, across): for a finish after it (Mar). Negative: cut
    /// past them.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Start from the stock as the operations before it in the setup (and a stock carried
    /// in) left it: no pass wholly above the material in the tool's way (Mar). Off: from the
    /// stock's top, as planned before.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Rotary setups: the A angle (deg) the part is indexed to before this 3-axis
    /// operation (indexed 3+1). Vise setups: must be 0.
    #[serde(default)]
    pub index_a: f64,
    /// Rectangle `[x0, y0, x1, y1]`, used when `paths` is empty.
    #[serde(default)]
    pub rect: [f64; 4],
    /// Closed outlines (even-odd: an outline and the islands inside it, any shape), cleared
    /// by offsets instead of the rectangle when given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Vec<[f64; 2]>>,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// A probe feature's ([`ProbeFeature::lower`]): the stock above a `top` set down in it is
    /// cleared over all of the outline, its islands too (a boss's post cut to its top). Any
    /// pocket has the stock above its rim cleared outside its islands.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_above: bool,
    pub step_down: f64,
    /// Fraction of the tool diameter.
    pub stepover: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// How it gets from one cut to the next ([`Link`], survey item 27).
    #[serde(default, skip_serializing_if = "is_default_link")]
    pub link: Link,
    /// Ramp in (a rectangle): down to each level along the first pass, back and forth, at
    /// this angle (degrees below the horizontal) instead of plunging; 0: plunge.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub ramp: f64,
    /// (survey item 48, Kiri:Moto) The feed's share on a pass cut full width (a shaped
    /// pocket's first loop at each level, nothing beside it cut yet): 1 (the default, as
    /// before) is the feed.
    #[serde(default = "one_f64", skip_serializing_if = "is_one_f64")]
    pub slot_feed: f64,
    /// (survey item 49, Kiri:Moto) Sharp inside corners the tool's radius leaves round: "none"
    /// (the default, as before), "dogbone" (into each, along its bisector, until the tool reaches
    /// the corner) or "tbone" (along one of its walls, as far): a part with square corners fits.
    #[serde(default = "default_relief", skip_serializing_if = "is_no_relief")]
    pub corner_relief: String,
    /// Adaptive clearing: the tool cuts at a steady load (the stepover's width) from a helix
    /// out to the walls, instead of the offset loops or the zigzag.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adaptive: bool,
    /// (survey item 43) 2D rest machining: the number of the (larger, flat) tool an earlier
    /// pocket cleared this one with; only what it could not reach (the corners narrower than
    /// it) is cut, on the offset loops that reach that. 0: the whole pocket (as before).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rest_tool: u32,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// The floor is the part's own, of any shape (filleted, domed, sloped, stepped): each level
    /// is cleared inside the outline only where the part is below it, `leave_z` kept on it, down
    /// to `depth`. Set by picking such a pocket by its rim; needs the part's model.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_floor: bool,
    /// Several pockets, each cleared in turn (then `paths`/`rect`/`top`/`depth` are unused).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
    /// (survey item 18) Adaptive clearing, where it must slot (a narrow place with no way
    /// round): "straight" (the default, as before: a full-width slot at a reduced feed) or
    /// "trochoidal" (loops a stepover apart where there is room for them).
    #[serde(default = "default_slots", skip_serializing_if = "is_straight_slots")]
    pub slots: String,
    /// (Kiri:Moto set, K4) The area (its outlines) grown this far (mm; negative: shrunk) before
    /// it is cleared.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub area_offset: f64,
    /// (K4) The area's corners rounded to this radius (mm; 0: as they are).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub area_smooth: f64,
    /// (K4) Only the lap round the walls at each level, not the inside (the offset loops).
    #[serde(default, skip_serializing_if = "is_false")]
    pub walls_only: bool,
    /// (K4) A finish cut: the lap before the walls' this far in from it (mm), so the last lap
    /// takes exactly this much off the walls (0: the stepover's).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub finish_cut: f64,
}

impl Pocket {
    /// The pocket with its area as it is cleared: its outlines (and each region's) grown by
    /// `area_offset` and their inside corners rounded by `area_smooth`.
    pub fn shaped(&self) -> Pocket {
        let mut p = self.clone();
        if self.area_offset == 0.0 && self.area_smooth <= 0.0 {
            return p;
        }
        let h = crate::strategy::three_axis::POCKET_FIELD_CELL;
        if !p.paths.is_empty() {
            p.paths = crate::offset::area(
                std::slice::from_ref(&p.paths),
                self.area_offset,
                self.area_smooth,
                h,
            );
        }
        for r in &mut p.regions {
            if !r.paths.is_empty() {
                r.paths = crate::offset::area(
                    std::slice::from_ref(&r.paths),
                    self.area_offset,
                    self.area_smooth,
                    h,
                );
            }
        }
        p
    }
}

/// 3-axis: holes at `points`, pecking `peck` at a time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Drill {
    pub tool: u32,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Start from the stock as the operations before it in the setup (and a stock carried
    /// in) left it: no pass wholly above the material in the tool's way (Mar). Off: from the
    /// stock's top, as planned before.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Written as a canned cycle (G81, or G83 with pecks) on a machine whose post has them
    /// (a vise setup); else the moves as planned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub canned: bool,
    /// Rotary setups: the A angle (deg) the part is indexed to before this 3-axis
    /// operation (indexed 3+1). Vise setups: must be 0.
    #[serde(default)]
    pub index_a: f64,
    pub points: Vec<[f64; 2]>,
    /// (survey item 34) The order the holes are drilled in: "as_given" (as before) or
    /// "shortest": nearest first from where the tool is, then shortened by 2-opt.
    #[serde(
        default = "default_hole_order",
        skip_serializing_if = "is_default_hole_order"
    )]
    pub order: String,
    /// (survey item 34) Chip breaking (as G73): after each peck back up only this much (mm), out
    /// of the hole only at its bottom; 0: out of the hole after every peck (as before).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub chip_break: f64,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// Depth per peck (mm); 0: no pecking, one pass to the depth. Negative is refused.
    pub peck: f64,
    /// Clearance above the top for retracts between pecks.
    pub retract: f64,
    pub feed: f64,
    /// (Kiri:Moto set, K7) Mark only: a spot this deep (mm) at each hole instead of `depth`, no
    /// pecks (a spot drill or a centre drill before the drill, or the holes marked to drill by
    /// hand); 0: the holes to their depth.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub mark: f64,
    /// (K7) Seconds the drill stays at the bottom of each hole (a clean floor, a spot's cone
    /// finished); written as G82 in a canned cycle without pecks, else as a G4 dwell. 0: none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub dwell: f64,
}

/// A probe feature (docs/probe-features.md): a bore, pocket or boss cut into the stock where
/// the user puts it, for the operator to probe at the machine. marcam writes no probing code.
/// It is planned as the [`Bore`] or [`Pocket`] it stands for ([`ProbeFeature::lower`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProbeFeature {
    pub tool: u32,
    /// "bore" (a round hole), "pocket" (a rectangle) or "boss" (a round post, a ring cleared
    /// round it).
    #[serde(default = "default_probe_shape")]
    pub shape: String,
    /// Its centre, in the setup's work coordinates.
    pub x: f64,
    pub y: f64,
    /// A bore's or a boss's diameter; a pocket's width (along X).
    pub width: f64,
    /// A pocket's height (along Y).
    #[serde(default = "default_probe_height")]
    pub height: f64,
    /// A boss: how wide the ring cleared round it is.
    #[serde(default = "default_probe_ring")]
    pub ring: f64,
    pub depth: f64,
    /// Where it starts (Z; on a bar, out from the axis at its angle): `depth` is below it. None:
    /// the stock's top. Set lower, the stock above it is cleared first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    pub step_down: f64,
    /// Fraction of the tool diameter (optional in the registry, 0.4: the form leaves a default
    /// out of the project).
    #[serde(default = "default_bore_stepover")]
    pub stepover: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Rotary setups: the A angle (deg) the bar is indexed to for it (3+1: a flat or a radial
    /// hole on the bar, `x` along it, `y` across). A work zero on it puts X0 on its `x` and A0
    /// on this angle.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub index_a: f64,
}

fn default_probe_shape() -> String {
    "bore".into()
}
fn default_probe_height() -> f64 {
    10.0
}
fn default_probe_ring() -> f64 {
    6.0
}

impl ProbeFeature {
    /// Why it cannot be cut, if so.
    pub fn check(&self) -> Result<(), String> {
        let pos = |v: f64| v.is_finite() && v > 0.0;
        if !(self.x.is_finite() && self.y.is_finite()) {
            return Err("a probe feature's centre must be numbers".into());
        }
        if self.top.is_some_and(|t| !t.is_finite()) {
            return Err("a probe feature's top must be a number".into());
        }
        match self.shape.as_str() {
            "bore" | "boss" if !pos(self.width) => {
                Err("a probe bore or boss needs a diameter above 0".into())
            }
            "pocket" if !(pos(self.width) && pos(self.height)) => {
                Err("a probe pocket needs a width and a height above 0".into())
            }
            "boss" if !pos(self.ring) => Err("a probe boss needs a ring above 0 wide".into()),
            "bore" | "pocket" | "boss" => Ok(()),
            k => Err(format!(
                "a probe feature is a bore, a pocket or a boss, not {k:?}"
            )),
        }
    }

    /// A polygon of a circle about its centre (the paths are even-odd).
    fn circle(&self, r: f64) -> Vec<[f64; 2]> {
        let n = 96;
        (0..n)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / n as f64;
                [
                    ((self.x + r * a.cos()) * 1e5).round() / 1e5,
                    ((self.y + r * a.sin()) * 1e5).round() / 1e5,
                ]
            })
            .collect()
    }

    /// The operation that cuts it: a Bore, or a Pocket (a rectangle; for a boss the ring
    /// round it as an outline with the post as an island).
    pub fn lower(&self) -> Result<Operation, String> {
        self.check()?;
        let mut v = serde_json::json!({
            "tool": self.tool, "depth": self.depth, "feed": self.feed,
            "plunge_feed": self.plunge_feed, "in_process": self.in_process,
            "stepover": self.stepover,
        });
        if let Some(t) = self.top {
            v["top"] = serde_json::json!(t);
            v["clear_above"] = true.into();
        }
        if self.index_a != 0.0 {
            v["index_a"] = serde_json::json!(self.index_a);
        }
        if self.shape == "bore" {
            v["type"] = "bore".into();
            v["points"] = serde_json::json!([[self.x, self.y]]);
            v["diameter"] = serde_json::json!(self.width);
        } else {
            v["type"] = "pocket".into();
            v["step_down"] = serde_json::json!(self.step_down);
            if self.shape == "boss" {
                let r = 0.5 * self.width;
                v["paths"] = serde_json::json!([self.circle(r + self.ring), self.circle(r)]);
            } else {
                let (hw, hh) = (0.5 * self.width, 0.5 * self.height);
                v["rect"] = serde_json::json!([self.x - hw, self.y - hh, self.x + hw, self.y + hh]);
            }
        }
        serde_json::from_value(v).map_err(|e| format!("a probe feature: {e}"))
    }
}

/// 3-axis: bore round holes at `points` to `diameter` with an end mill smaller than them:
/// helical entry, roughing rings out to the finishing allowance, the finish at the size and
/// the spring passes; G2/G3 arcs (`arcs`) or straight segments within `tolerance`. See
/// [`crate::strategy::bore`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bore {
    pub tool: u32,
    /// Stock to leave on the walls (mm, across): for a finish after it (Mar). Negative: cut
    /// past them.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Start from the stock as the operations before it in the setup (and a stock carried
    /// in) left it: no pass wholly above the material in the tool's way (Mar). Off: from the
    /// stock's top, as planned before.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Rotary setups: the A angle (deg) the part is indexed to (indexed 3+1, a radial hole).
    #[serde(default)]
    pub index_a: f64,
    pub points: Vec<[f64; 2]>,
    pub diameter: f64,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// A probe feature's ([`ProbeFeature::lower`]): the stock above a `top` set down in it is
    /// cleared, as any bore's is; and a `top` at the stock's bottom is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_above: bool,
    /// Descent per turn of the helix (mm).
    #[serde(default = "default_helix_pitch")]
    pub helix_pitch: f64,
    /// Roughing rings at most this far apart, as a fraction of the tool diameter.
    #[serde(default = "default_bore_stepover")]
    pub stepover: f64,
    /// Radial stock the roughing leaves for the finish (mm).
    #[serde(default = "default_bore_allowance")]
    pub finish_allowance: f64,
    /// Finishing passes repeated at the size (for the tool's deflection).
    #[serde(default = "default_spring_passes")]
    pub spring_passes: u32,
    /// "climb" (counter-clockwise inside the hole, G3) or "conventional" (G2).
    #[serde(default = "default_direction")]
    pub direction: String,
    /// Write the circles as G2/G3 arcs (else straight segments).
    #[serde(default = "default_true")]
    pub arcs: bool,
    /// Largest distance between the segments and the circle (mm).
    #[serde(default = "default_bore_tolerance")]
    pub tolerance: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
}

fn default_helix_pitch() -> f64 {
    0.5
}
fn default_bore_stepover() -> f64 {
    crate::ops::BORE_STEPOVER
}
fn default_bore_allowance() -> f64 {
    0.1
}
fn default_spring_passes() -> u32 {
    1
}
fn default_bore_tolerance() -> f64 {
    0.002
}

/// 3-axis: follow a closed 2D path, outside / inside / on it, in step-down passes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Contour {
    pub tool: u32,
    /// Stock to leave on the walls (mm, across): for a finish after it (Mar). Negative: cut
    /// past them.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Stock to leave on the floor (mm, up): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Start from the stock as the operations before it in the setup (and a stock carried
    /// in) left it: no pass wholly above the material in the tool's way (Mar). Off: from the
    /// stock's top, as planned before.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
    /// Rotary setups: the A angle (deg) the part is indexed to before this 3-axis
    /// operation (indexed 3+1). Vise setups: must be 0.
    #[serde(default)]
    pub index_a: f64,
    pub path: Vec<[f64; 2]>,
    /// "outside", "inside" or "on".
    pub side: String,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    pub step_down: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// How it gets from one cut to the next ([`Link`], survey item 27).
    #[serde(default, skip_serializing_if = "is_default_link")]
    pub link: Link,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// Several outlines, each followed in turn (then `path`/`side`/`top`/`depth` are unused).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
    /// "climb" or "conventional" (spindle clockwise); None: climb. New operations take the
    /// machine profile's `cut_direction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    /// Tabs left holding the part (0: none): this many, evenly round the outline.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub tabs: u32,
    /// Tabs placed by hand: where each one is, as a fraction (0 to 1) of the way round the
    /// outline as written (`path`, from its first point), so it stays put when the operation
    /// is planned again, its direction changes or the model is replaced. With `tabs` both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tab_at: Vec<f64>,
    /// (survey item 31) Where `tabs` go: "even" (evenly round the outline from its start, as
    /// before) or "auto" (as near those places as can be, but a tab's length and the tool clear
    /// of every corner and of the start, where the cut comes down and the leads are).
    #[serde(
        default = "default_tab_place",
        skip_serializing_if = "is_default_tab_place"
    )]
    pub tab_place: String,
    /// Each tab's length along the outline (mm, the material left).
    #[serde(default = "default_tab_width")]
    pub tab_width: f64,
    /// Each tab's height above the bottom of the cut (mm).
    #[serde(default = "default_tab_height")]
    pub tab_height: f64,
    /// (Kiri:Moto set, K8; not saved) The setup's tabs, as planning hands them to a cut-out with
    /// none of its own: each where the path passes nearest this point.
    #[serde(skip)]
    pub tab_points: Vec<[f64; 2]>,
    /// Lead-in: a quarter arc of this radius (mm) from the waste side onto the contour,
    /// tangent to it, instead of plunging on it; 0: none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub lead_in: f64,
    /// Lead-out: a quarter arc of this radius (mm) off the contour to the waste side; 0: none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub lead_out: f64,
    /// Move the contour this far out from the outline (mm; in, when negative), beyond the
    /// tool's radius: a hole cut bigger, an outline left bigger. The tabs move with it.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub boundary_offset: f64,
    /// Spiral (Mar's Gridfinity bin: "circle around the wall in a spiral"): one continuous ramp
    /// down round the outline, at most `step_down` a lap, then one lap at the bottom; with tabs
    /// down to their top so, then a level at a time over them. Off: a lap at each level.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spiral: bool,
    /// (Mar, 2026-12-30: "cut out a box in stock but to clear the rest on the perimeter") the stock
    /// beside the contour cleared too, this wide from the outline on the side the tool runs (mm;
    /// 0: only the contour, as before): passes `xy_stepover` apart, from the outside in, the
    /// contour the last at each level. Outside or inside only.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub clear_width: f64,
    /// (as `clear_width`) all of it: out to the stock's edges, or the whole inside of a hole
    /// (`clear_width` then not used).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_rest: bool,
    /// (Survey item 28) down to each level along the contour itself at this angle below the
    /// horizontal (degrees; 0: plunged as before). Not with a lead-in (that comes in at depth).
    /// With `spiral` too, the ramp wins: each level down at this angle, then a lap at depth.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub ramp: f64,
    /// (Survey item 28) passes side by side at each level, from the waste side in, `xy_stepover`
    /// apart (1: one, as before). Outside or inside only.
    #[serde(default = "default_one_u32", skip_serializing_if = "is_one_u32")]
    pub xy_passes: u32,
    /// Distance between those passes, and the clearing's (`clear_width`, `clear_rest`: at most 0.7
    /// of the tool's diameter there) (mm); None: 0.4 of the tool's diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xy_stepover: Option<f64>,
    /// (Survey item 28) stock the levels leave on the wall (mm), taken off afterwards by one
    /// pass at the full depth (0: none, as before). Outside or inside only.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub finish_pass: f64,
    /// (Survey item 28) the last pass round again at the full depth, cutting what the tool's
    /// spring left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spring_pass: bool,
    /// (Survey item 28) on past the start by this much (mm) before leaving, so the start leaves
    /// no mark (0: none).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub lead_overlap: f64,
    /// (Survey item 28) the tool up onto each tab and down from it at this angle (degrees; 0:
    /// straight up and down, as before): tabs wider at their foot.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub tab_ramp: f64,
    /// (Survey item 28) the path is open: traced on it (side "on"), each level back the way the
    /// last came.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// (survey item 48) The feed's share round the contour (cut full width, a slot): 1 (the
    /// default, as before) is the feed.
    #[serde(default = "one_f64", skip_serializing_if = "is_one_f64")]
    pub slot_feed: f64,
    /// (survey item 26) The corners the tool goes round (an outline's corners, a hole's inside
    /// ones): "sharp", the offsets' meeting point (as before: the tool runs out past the corner
    /// and turns there); "round", an arc about the corner at the tool's radius (the same cut,
    /// a shorter path with no sharp turn, written as G2/G3).
    #[serde(default = "default_corners", skip_serializing_if = "is_sharp_corners")]
    pub corners: String,
    /// (survey item 44) Several regions: "region", each to its full depth in turn (as before);
    /// "level", every region's level before any goes deeper, so a thin wall between two of them
    /// (a tube's outside and its bore) is cut on both sides a level at a time and never stands
    /// cut on one side only more than a step down. With tabs, by region.
    #[serde(
        default = "default_contour_order",
        skip_serializing_if = "is_region_order"
    )]
    pub order: String,
    /// (survey item 49, Kiri:Moto) Sharp inside corners the tool's radius leaves round: "none"
    /// (the default, as before), "dogbone" (into each, along its bisector, until the tool reaches
    /// the corner) or "tbone" (along one of its walls, as far): a part with square corners fits.
    #[serde(default = "default_relief", skip_serializing_if = "is_no_relief")]
    pub corner_relief: String,
}

impl Contour {
    /// Whether the stock beside the contour is cleared too.
    pub fn clears(&self) -> bool {
        self.clear_rest || self.clear_width > 0.0
    }
}

fn default_corners() -> String {
    "sharp".into()
}

fn is_sharp_corners(s: &String) -> bool {
    s == "sharp"
}

fn default_contour_order() -> String {
    "region".into()
}

fn is_region_order(s: &String) -> bool {
    s == "region"
}

/// (Kiri:Moto set, K2) 3-axis: follow picked edges of the part, open or closed, at any heights:
/// on them, beside them (inside or outside a closed one, left or right of an open one) or
/// clearing inside a closed one; level by level down from the edge's highest point, or along
/// the edge's own heights. See [`crate::strategy::trace`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trace {
    pub tool: u32,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub index_a: f64,
    /// The edges, each its points (X, Y, Z: the part's, in the setup's frame); one that goes
    /// round ends where it starts.
    #[serde(default)]
    pub paths: Vec<Vec<[f64; 3]>>,
    /// "on", "inside" / "outside" (a closed edge), "left" / "right" (of an open edge, along
    /// it), or "clear": the area inside a closed edge cleared.
    #[serde(default = "default_trace_side")]
    pub side: String,
    /// Along the edge's own heights (each pass the edge's shape, lower by the depth so far);
    /// off: level passes from the edge's highest point.
    #[serde(default, skip_serializing_if = "is_false")]
    pub follow: bool,
    /// How deep below the edge (mm).
    pub depth: f64,
    pub step_down: f64,
    /// Beside the edge: this far from it instead of the tool's radius (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
    /// Up (+) or down (-) from the edge's heights (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub offset_z: f64,
    /// Past the depth, to cut right through (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub through: f64,
    /// Clearing: the passes this far apart (mm; 0: 40% of the tool).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub stepover: f64,
    /// "climb" or "conventional" (None: climb).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

fn default_trace_side() -> String {
    "on".into()
}

/// Outline: the part's walls cut with the side of the mill at every step-down, nothing picked
/// (Kiri:Moto's Outline, plan item K1). Each level's outline is where the tool may stand at it,
/// clear of everything of the part above (seen from above, with the tool's shape), so a wall
/// that leans out going down is followed and never undercut. See
/// [`crate::strategy::outline`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Outline {
    pub tool: u32,
    /// Rotary setups: the A angle (deg) the part is indexed to first (indexed 3+1). Vise
    /// setups: 0.
    #[serde(default)]
    pub index_a: f64,
    /// "outside" (round the part), "inside" (its holes and pockets, and islands in them) or
    /// "both".
    #[serde(default = "default_outline_side")]
    pub side: String,
    /// Leave out holes that go right through the part.
    #[serde(default, skip_serializing_if = "is_false")]
    pub omit_through: bool,
    /// Leave out pockets (holes with a floor).
    #[serde(default, skip_serializing_if = "is_false")]
    pub omit_pockets: bool,
    /// A wide cut-out: this many passes more, each `wide_stepover` further out into the waste
    /// (the farthest first), for a slot wider than the tool in deep cuts.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub wide: u32,
    /// The wide cut-out's passes' spacing (mm); 0: half the tool.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub wide_stepover: f64,
    /// "climb" or "conventional" (spindle clockwise); None: climb.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    pub step_down: f64,
    /// The highest level (mm); None: the stock's top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// The lowest level (mm); None: the part's bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<f64>,
    /// Stock to leave on the walls (mm, across).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Stock to leave on the floors (mm, up).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Into each level down a ramp along the loop at this angle (deg from the horizontal);
    /// 0: plunge.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub ramp: f64,
    /// Tabs left round each outside loop at the bottom (0: none), evenly spaced.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub tabs: u32,
    /// Each tab's length along the outline (mm).
    #[serde(default = "default_tab_width")]
    pub tab_width: f64,
    /// Each tab's height above the bottom of the cut (mm).
    #[serde(default = "default_tab_height")]
    pub tab_height: f64,
    /// The grid the levels' outlines are found on (mm); 0: a twentieth of the tool.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub sample: f64,
    /// (Kiri:Moto set, K8; not saved) The setup's tabs, as planning hands them to an outline
    /// with none of its own: on each outside wall where it passes nearest these points.
    #[serde(skip)]
    pub tab_points: Vec<[f64; 2]>,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Smoothing tolerance (mm); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// Start from the stock as the operations before it left it: no level wholly above the
    /// material.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub in_process: bool,
}

fn default_outline_side() -> String {
    "both".into()
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_true(v: &bool) -> bool {
    *v
}

pub(crate) fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn default_one_u32() -> u32 {
    1
}

fn is_one_u32(v: &u32) -> bool {
    *v == 1
}

fn one_f64() -> f64 {
    1.0
}

fn is_one_f64(v: &f64) -> bool {
    *v == 1.0
}

fn default_relief() -> String {
    "none".into()
}

fn is_no_relief(s: &String) -> bool {
    s == "none"
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn default_tab_place() -> String {
    "even".into()
}

fn is_default_tab_place(v: &String) -> bool {
    v == "even"
}

/// (Kiri:Moto set, K8) Tabs for the whole setup, left by every cut-out: `count` evenly round
/// the part's outline at its bottom, and one at each of `at` (points beside the part, as clicked
/// on it), each `width` long and `height` high.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetupTabs {
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<[f64; 2]>,
    #[serde(default = "default_tab_width")]
    pub width: f64,
    #[serde(default = "default_tab_height")]
    pub height: f64,
}

impl Default for SetupTabs {
    fn default() -> Self {
        SetupTabs {
            count: 0,
            at: Vec::new(),
            width: default_tab_width(),
            height: default_tab_height(),
        }
    }
}

impl SetupTabs {
    /// Whether it asks for any tab.
    pub fn any(&self) -> bool {
        self.count > 0 || !self.at.is_empty()
    }
}

fn default_tab_width() -> f64 {
    4.0
}
fn default_tab_height() -> f64 {
    1.0
}

/// 3-axis: drop-cutter raster over the part mesh (passes along X, stepping in Y), cut in
/// step-down levels; `floor` is where there is no part.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Raster3d {
    pub tool: u32,
    /// Rotary setups: the A angle (deg) the part is indexed to before this 3-axis
    /// operation (indexed 3+1). Vise setups: must be 0.
    #[serde(default)]
    pub index_a: f64,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
    /// (A waterline has none: its levels are `step_down` apart.)
    #[serde(default)]
    pub stepover: f64,
    pub sample: f64,
    pub step_down: f64,
    pub floor: f64,
    /// Stock to leave on the surface, up (mm; read from `leave` as before).
    #[serde(default, alias = "leave", skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Stock to leave across (mm): the tool kept this much further from the walls (flat and
    /// ball tools).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// Pass direction, degrees from +X (0: passes along X, stepping in Y).
    #[serde(default)]
    pub angle: f64,
    /// "zigzag" (back and forth, linked at depth) or "one_way" (every pass the same way,
    /// re-entering from above the stock); finishing also "rings" (Kiri:Moto set K5: offsets in
    /// from the area's edge, see [`crate::strategy::three_axis::area_rings`]).
    #[serde(default = "default_pattern")]
    pub pattern: String,
    /// One-way passes: "climb" or "conventional" (M3 / clockwise spindle).
    #[serde(default = "default_direction")]
    pub direction: String,
    /// Target scallop height (mm). When > 0 it sets the stepover from the tool shape
    /// (ball or V-bit); `stepover` is used otherwise.
    /// (A waterline, survey item 30: its levels from it, each as far below the last as the
    /// shallowest wall between them allows, `step_down` apart at most.)
    #[serde(default)]
    pub scallop: f64,
    /// (survey item 40) A finish's target roughness Ra (microns): sets the scallop (and so the
    /// stepover) from it, less the feed marks at the feed and spindle speed (see
    /// [`crate::roughness`]); the program says the estimate. 0: the scallop or stepover as set.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub ra: f64,
    /// The finish slider (0: the best finish, 1: the fastest): the spacing, and with the tool's
    /// finish profile the feed, for a ball (see [`crate::finish_profile::driven`]). None: the
    /// spacing as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<f64>,
    /// Face regions of the part mesh the tool may touch (ids from
    /// [`crate::geometry::face_regions`] at 30°, filled from a face selection): passes run
    /// only where the tool rests on them, following the whole part. Empty: the whole part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// (survey item 47, Kiri:Moto's coastline) On picked faces, from where a pass leaves them
    /// to where the next comes back: "lift" (the default, as before: up to the safe height and
    /// down again, unless the straight line stays on them) or "coast" (at depth along the
    /// faces' edge, the shortest way that stays on them, where that is quicker than lifting).
    #[serde(default = "default_links", skip_serializing_if = "is_lift_links")]
    pub links: String,
    /// (survey item 29, Kiri:Moto) A parallel finish's passes leave out the flats (where the tool
    /// rests on a level face: the same height a third of its radius round): a flat finish
    /// (waterline Flat finish, a face) does them. Off (as before): everywhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_flats: bool,
    /// Rest roughing (3D roughing on a vise): cut only where the operations before it in
    /// the setup left material, simulated (a smaller tool after a larger one).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    /// Rest finishing (a parallel finish): only where the earlier finish's tool, this number
    /// (larger), could not reach: where this tool goes deeper than it would (corners,
    /// fillets); 0: everywhere.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rest_tool: u32,
    /// (survey item 33) Rest finishing's passes: "parallel" (rows at `angle` over where the
    /// earlier tool could not reach, as before) or "corner": along the corners, loops round that
    /// region `stepover` apart from its edge in, the last its middle (a pencil pass), each
    /// dropped onto the part.
    #[serde(
        default = "default_rest_mode",
        skip_serializing_if = "is_default_rest_mode"
    )]
    pub rest_mode: String,
    /// Waterline: only where the surface is at least this steep (degrees from the
    /// horizontal); 0: everywhere.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub min_slope: f64,
    /// (survey item 21) 3D finish: only where the surface is at most this steep (degrees from
    /// the horizontal), the shallow side of a steep/shallow split (a waterline's `min_slope` a
    /// few degrees under it: the overlap band); 0: everywhere.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub max_slope: f64,
    /// (survey item 29) Waterline: a level at the height of each flat area of the part in the
    /// range besides the step-down's, so a flat is cut to its height, not left in a step. Off: the
    /// levels as before. (3D roughing ignores it: adaptive has a level at each flat always.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flat_levels: bool,
    /// (survey item 29) Waterline: the flat areas finished too, at their height, in passes
    /// across them a stepover apart (`step_over`, or 0.4 of the tool), with the level round
    /// their walls' foot. Off: as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flat_finish: bool,
    /// The flat finish's stepover (mm); 0: 0.4 of the tool.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub flat_stepover: f64,
    /// Lead-in (finishing): each pass comes onto the surface from this high above it (mm),
    /// down along the pass at the ramp angle, instead of plunging onto it; 0: plunge.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub lead_in: f64,
    /// (Mar's impeller) On the 4th axis: rough at each of these A angles in turn (indexed
    /// 3+1, the tool upright, Y used), adaptive, from the stock the angles before it left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<f64>,
    /// On the 4th axis: that many angles, equally apart, the first where the part is lowest
    /// (between blades); used when `indexes` is empty.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub index_count: u32,
    /// (Kiri:Moto set, K3) 3D roughing on a vise: end with a pass round the outside of the
    /// part at every level (an [`Outline`]'s, its stock to leave the roughing's), so the side
    /// walls are left clean by the roughing itself.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cut_out: bool,
    /// (K3) 3D roughing: clear only inside the part's outline seen from above (its pockets
    /// and what stands inside its outside edge), not the stock round it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inside_only: bool,
    /// (K3) 3D roughing: leave the part's through-holes (nothing of the part under them)
    /// uncut, for a drill or a later operation.
    #[serde(default, skip_serializing_if = "is_false")]
    pub omit_through: bool,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 15, roughing on a vise) Feed from engagement: each cut's feed set for this
    /// removal rate (mm3/s) from the stock it really takes (simulated), between a third of the
    /// feed and twice it, faster in air, eased between moves. 0: the feed as given (as before).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub mrr_cap: f64,
    /// (survey item 45) How its descents along the surface are fed. "plunge" (the default,
    /// as before): every descent steeper than the ramp at the plunge feed. "stock": at the
    /// cutting feed, unless the tool's tip goes down into more than [`soft_stock`] of the stock
    /// as cut so far (the block's first levels, a corner the tools before did not reach): those
    /// keep the plunge feed. The program marks the descents fed so, for the NC check.
    #[serde(
        default = "default_descents",
        skip_serializing_if = "is_plunge_descents"
    )]
    pub descents: String,
    /// (survey item 16, roughing on a vise) Short links: a link between cuts less than three
    /// tool diameters apart rises only a millimetre over the stock left between them (as the
    /// program has cut it), not to the safe height. false: to the safe height (as before).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub short_links: bool,
    /// (survey item 26, adaptive roughing) Rest levels: after the step-down levels, more this
    /// far apart between them, cutting only the terraces the levels left on shallow slopes
    /// (each level stops where the part rises above it, up to a step-down short); 0: none.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub rest_step: f64,
}

/// 3-axis: the part's surface finished to one scallop height, region by region (see
/// [`crate::strategy::adaptive_finish`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdaptiveFinish {
    pub tool: u32,
    /// Rotary setups: the A angle (deg) the part is indexed to (indexed 3+1).
    #[serde(default)]
    pub index_a: f64,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
    /// 0: the best finish, 1: the fastest (the scallop:
    /// [`crate::strategy::adaptive_finish::target_scallop`]).
    #[serde(default = "default_finish")]
    pub finish: f64,
    /// Slopes (degrees from the horizontal): shallower than the first is cut in rows, steeper
    /// than the second in levels, between them whichever is shorter.
    #[serde(default = "default_slope_shallow")]
    pub slope_shallow: f64,
    #[serde(default = "default_slope_steep")]
    pub slope_steep: f64,
    /// How far the regions reach over each other, as a fraction of the tool's radius.
    #[serde(default = "default_overlap")]
    pub overlap: f64,
    /// Without the tool's finish profile (the finish test's own operations).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_profile: bool,
    /// Finish depth (mm): the whole surface is first brought to this much stock with passes
    /// further apart, so the finish cuts the same thin layer everywhere; 0: straight to the
    /// surface.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub finish_depth: f64,
    /// Lowest Z.
    pub floor: f64,
    /// Stock to leave, up (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_z: f64,
    /// Stock to leave across (mm): the tool kept this much further from the walls.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_xy: f64,
    /// Face regions of the part mesh the tool may touch (see [`Raster3d::faces`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm); None: a small part of the scallop; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 45) Descents along the surface: "plunge" (the default, as before) or
    /// "stock" (at the cutting feed unless the tool's bottom goes into more than
    /// [`soft_stock`] of the stock as cut so far), as [`Raster3d::descents`].
    #[serde(
        default = "default_descents",
        skip_serializing_if = "is_plunge_descents"
    )]
    pub descents: String,
    /// The order its pieces are cut in ([`ChainOrder`]).
    #[serde(default, skip_serializing_if = "is_default_order")]
    pub order: ChainOrder,
}
fn default_finish() -> f64 {
    0.5
}
fn default_slope_shallow() -> f64 {
    35.0
}
fn default_slope_steep() -> f64 {
    55.0
}
fn default_overlap() -> f64 {
    0.3
}

/// Follow paths and single-line text at `depth` below the surface, in `step_down` passes:
/// on a vise at Z `top`, or wrapped round the rotary axis at radius `top` (path Y = arc
/// length, centred on the top of the bar at A0).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Engrave {
    pub tool: u32,
    /// Polylines (closed when the last point repeats the first).
    #[serde(default)]
    pub paths: Vec<Vec<[f64; 2]>>,
    /// Text in the built-in single-stroke font (A-Z, 0-9, - . , / : ! ? + = ( ) ').
    #[serde(default)]
    pub text: String,
    /// Cap height of the text (mm).
    #[serde(default = "default_text_height")]
    pub text_height: f64,
    /// Start of the text's first baseline.
    #[serde(default)]
    pub text_at: [f64; 2],
    /// Turn the text by this many degrees about `text_at` (90: it runs along +Y, i.e.
    /// round the bar when wrapped).
    #[serde(default)]
    pub text_rotate: f64,
    pub depth: f64,
    /// Surface: Z on a vise (default: the stock top), radius on a rotary setup (default:
    /// the stock radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    pub step_down: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// How it gets from one cut to the next ([`Link`], survey item 27).
    #[serde(default, skip_serializing_if = "is_default_link")]
    pub link: Link,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 44) On a vise: onto the part, each point its depth below where the tool
    /// rests on the part there (curved and sloped faces), not below the flat `top`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project: bool,
}

/// How a 2D operation (pocket, face, contour, engrave, V-carve) gets from one cut to the next:
/// between loops, levels, spans and paths.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// Up to the safe height and down again every time (as before).
    #[default]
    Retract,
    /// Survey item 27: stay down where the link stays in what is cleared (a pocket's next loop
    /// a stepover away, a contour's or a closed engraving's next level, an open engraving back
    /// along its groove), or hop just over the cleared stock ([`crate::strategy::HOP`] above
    /// it); up to the safe height only where neither is sure.
    StayDown,
}

fn is_default_link(l: &Link) -> bool {
    *l == Link::Retract
}

fn default_text_weight() -> f64 {
    crate::engrave::OUTLINE_WEIGHT
}

fn default_text_height() -> f64 {
    5.0
}

/// V-carve closed paths (even-odd fill) with a V-bit: depth from the bit's angle and the
/// distance to the outline, up to `max_depth`; flat or wrapped as [`Engrave`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Vcarve {
    pub tool: u32,
    /// Closed outlines (even-odd).
    #[serde(default)]
    pub paths: Vec<Vec<[f64; 2]>>,
    /// Text in outline letters (marcam's own font, see [`crate::engrave::outline_text`]),
    /// carved with the paths.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Cap height of the text (mm).
    #[serde(default = "default_text_height")]
    pub text_height: f64,
    /// Start of the text's first baseline.
    #[serde(default)]
    pub text_at: [f64; 2],
    /// Turn the text by this many degrees about `text_at`.
    #[serde(default)]
    pub text_rotate: f64,
    /// Letter weight: the pen's width as a fraction of the cap height.
    #[serde(default = "default_text_weight")]
    pub text_weight: f64,
    pub max_depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// Distance between rows (mm).
    pub stepover: f64,
    /// Point spacing along a row (mm).
    pub sample: f64,
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// How it gets from one cut to the next ([`Link`], survey item 27).
    #[serde(default, skip_serializing_if = "is_default_link")]
    pub link: Link,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 44) On a vise: onto the part, each point its depth below where the tool
    /// rests on the part there (curved and sloped faces), not below the flat `top`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project: bool,
    /// (survey item 32) "raster" (rows across, as before) or "offset": loops round the outline
    /// `stepover` apart, each at its depth, the outermost first: the walls and the corners cut
    /// along, the flat floor in loops.
    #[serde(
        default = "default_vcarve_pattern",
        skip_serializing_if = "is_default_vcarve_pattern"
    )]
    pub vcarve_pattern: String,
    /// (survey item 32) Inlays: "none" (as before; a female pocket is this) or "male": the plug,
    /// cut outside the outline: `start_depth` deep at it (the part of the plug above that is
    /// left proud, sawn off after glueing), deeper by the V away from it, `max_depth` more at
    /// most, within that V's width round it; its walls `glue_gap` in from the outline.
    #[serde(default = "default_inlay", skip_serializing_if = "is_default_inlay")]
    pub inlay: String,
    /// The male plug's depth at its outline (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub start_depth: f64,
    /// The male plug's walls this far in from the outline (mm), room for the glue.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub glue_gap: f64,
}

fn default_vcarve_pattern() -> String {
    "raster".into()
}

fn is_default_vcarve_pattern(v: &String) -> bool {
    v == "raster"
}

fn default_inlay() -> String {
    "none".into()
}

fn is_default_inlay(v: &String) -> bool {
    v == "none"
}

fn default_rest_mode() -> String {
    "parallel".into()
}

fn is_default_rest_mode(v: &String) -> bool {
    v == "parallel"
}

fn default_links() -> String {
    "lift".into()
}

fn is_lift_links(s: &String) -> bool {
    s == "lift"
}

fn default_hole_order() -> String {
    "as_given".into()
}

fn is_default_hole_order(v: &String) -> bool {
    v == "as_given"
}

fn default_pattern() -> String {
    "zigzag".into()
}

fn default_descents() -> String {
    "plunge".into()
}

fn is_plunge_descents(d: &String) -> bool {
    d == "plunge"
}

/// (survey item 45) The stock (mm) a tool's tip may go down into at the cutting feed, with
/// `descents = "stock"`: a finishing allowance, `leave` mm left on the part plus 0.05, and at
/// least a tenth of the tool's diameter.
pub fn soft_stock(leave: f64, diameter: f64) -> f64 {
    (leave.max(0.0) + 0.05).max(0.1 * diameter)
}

fn default_on_faces_by() -> String {
    "height".into()
}

fn is_height_on_faces_by(s: &String) -> bool {
    s == "height"
}

fn default_seam() -> String {
    "start".into()
}

fn is_start_seam(s: &String) -> bool {
    s == "start"
}

fn default_slots() -> String {
    "straight".into()
}

fn is_straight_slots(s: &String) -> bool {
    s == "straight"
}

fn default_direction() -> String {
    "climb".into()
}

impl Operation {
    /// A angle a 3-axis operation is indexed to (None for rotary operations).
    pub fn index_a(&self) -> Option<f64> {
        match self {
            Operation::Face(o) => Some(o.index_a),
            Operation::Pocket(o) => Some(o.index_a),
            Operation::Drill(o) => Some(o.index_a),
            Operation::Bore(o) => Some(o.index_a),
            Operation::ProbeFeature(o) => Some(o.index_a),
            Operation::Contour(o) => Some(o.index_a),
            Operation::Outline(o) => Some(o.index_a),
            Operation::Trace(o) => Some(o.index_a),
            Operation::Raster3d(o) | Operation::Rough3d(o) | Operation::Waterline(o) => {
                Some(o.index_a)
            }
            Operation::AdaptiveFinish(o) => Some(o.index_a),
            Operation::Chamfer(o) => Some(o.index_a),
            Operation::ThreadMill(o) => Some(o.index_a),
            _ => None,
        }
    }

    /// The A window of a rotary operation that otherwise cuts all the way round (None: a full
    /// turn, or an operation that keeps to its own A range).
    pub fn a_window(&self) -> Option<[f64; 2]> {
        let a = match self {
            Operation::RotaryTurning(o) => o.a_range,
            Operation::HelicalKnurl(o) => o.a_range,
            Operation::FlankChamfer(o) => o.a_range,
            Operation::RotaryThread(o) => o.a_range,
            Operation::RotaryFlowline(o) => o.a_range,
            Operation::RotaryWall(o) => o.a_range,
            Operation::RotaryDeburr(o) => o.a_range,
            Operation::RotaryRough(o) => o.a_range,
            _ => return None,
        };
        (!is_full_turn(&a)).then_some(a)
    }

    /// The ramp angle of an operation that descends along its path (None: plunges only).
    pub fn ramp_angle(&self) -> Option<f64> {
        match self {
            Operation::Raster3d(o) | Operation::Rough3d(o) | Operation::Waterline(o) => {
                Some(o.ramp_angle)
            }
            Operation::AdaptiveFinish(o) => Some(o.ramp_angle),
            Operation::Engrave(o) => Some(o.ramp_angle),
            Operation::Vcarve(o) => Some(o.ramp_angle),
            Operation::RotaryTurning(o) => Some(o.ramp_angle),
            Operation::HelicalKnurl(o) => Some(o.ramp_angle),
            Operation::FlankChamfer(o) => Some(o.ramp_angle),
            Operation::RotaryThread(o) => Some(o.ramp_angle),
            Operation::RotaryParallel(o) => Some(o.ramp_angle),
            Operation::RotaryFlowline(o) => Some(o.ramp_angle),
            Operation::RotaryWall(o) => Some(o.ramp_angle),
            Operation::RotaryAdaptiveFinish(o) => Some(o.ramp_angle),
            Operation::RotaryPocket(o) => Some(o.ramp_angle),
            Operation::RotaryDeburr(o) => Some(o.ramp_angle),
            Operation::RotaryRough(o) => Some(o.ramp_angle),
            Operation::Bore(o) => Some(o.ramp_angle),
            Operation::Parting(o) => Some(o.ramp_angle),
            Operation::Outline(o) => Some(o.ramp),
            _ => None,
        }
    }

    /// The smoothing tolerance (mm) this operation is planned with: its own, else its type's
    /// default (0.005 for finishing, 0.01 for roughing; 0 for operations without it).
    pub fn smoothing(&self) -> f64 {
        let (own, finishing) = match self {
            Operation::RotaryTurning(o) => (o.smoothing, false),
            Operation::HelicalKnurl(o) => (o.smoothing, true),
            Operation::FlankChamfer(o) => (o.smoothing, true),
            Operation::RotaryThread(o) => (o.smoothing, true),
            Operation::RotaryParallel(o) => (o.smoothing, true),
            Operation::RotaryFlowline(o) => (o.smoothing, true),
            Operation::RotaryWall(o) => (o.smoothing, true),
            Operation::RotaryPocket(o) => (o.smoothing, false),
            Operation::RotaryDeburr(o) => (o.smoothing, true),
            Operation::RotaryRough(o) => (o.smoothing, false),
            Operation::Raster3d(o) => (o.smoothing, true),
            Operation::Rough3d(o) => (o.smoothing, false),
            Operation::Waterline(o) => (o.smoothing, true),
            // (a small part of the scallop: it must not show on the surface)
            Operation::AdaptiveFinish(o) => {
                let scallop = crate::strategy::adaptive_finish::target_scallop(o.finish);
                return o.smoothing.unwrap_or((0.15 * scallop).min(0.002)).max(0.0);
            }
            Operation::RotaryAdaptiveFinish(o) => {
                let scallop = crate::strategy::adaptive_finish::target_scallop(o.finish);
                return o.smoothing.unwrap_or((0.15 * scallop).min(0.002)).max(0.0);
            }
            Operation::Engrave(o) => (o.smoothing, true),
            Operation::Vcarve(o) => (o.smoothing, true),
            Operation::Contour(o) => (o.smoothing, true),
            Operation::Outline(o) => (o.smoothing, true),
            Operation::Trace(o) => (o.smoothing, true),
            Operation::Chamfer(o) => (o.smoothing, true),
            Operation::Pocket(o) => (o.smoothing, false),
            Operation::Parting(o) => (o.smoothing, false),
            _ => return 0.0,
        };
        own.unwrap_or(if finishing { 0.005 } else { 0.01 }).max(0.0)
    }

    pub fn tool(&self) -> u32 {
        match self {
            Operation::RotaryParallel(o) => o.tool,
            Operation::RotaryFlowline(o) => o.tool,
            Operation::RotaryWall(o) => o.tool,
            Operation::RotaryAdaptiveFinish(o) => o.tool,
            Operation::RotaryPocket(o) => o.tool,
            Operation::RotaryDeburr(o) => o.tool,
            Operation::RotaryRough(o) => o.tool,
            Operation::Face(o) => o.tool,
            Operation::Pocket(o) => o.tool,
            Operation::Drill(o) => o.tool,
            Operation::Bore(o) => o.tool,
            Operation::ProbeFeature(o) => o.tool,
            Operation::Contour(o) => o.tool,
            Operation::Outline(o) => o.tool,
            Operation::Trace(o) => o.tool,
            Operation::Raster3d(o) | Operation::Rough3d(o) | Operation::Waterline(o) => o.tool,
            Operation::AdaptiveFinish(o) => o.tool,
            Operation::Engrave(o) => o.tool,
            Operation::Vcarve(o) => o.tool,
            Operation::RotaryTurning(o) => o.tool,
            Operation::HelicalKnurl(o) => o.tool,
            Operation::FlankChamfer(o) => o.tool,
            Operation::RotaryThread(o) => o.tool,
            Operation::Parting(o) => o.tool,
            Operation::Chamfer(o) => o.tool,
            Operation::ThreadMill(o) => o.tool,
            Operation::Custom(o) | Operation::ImportNc(o) => o.tool,
        }
    }
}

/// Rough + finish the revolved profile with a flat endmill moving helically along X.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryTurning {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the bar, radially (mm): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Stock to leave on the faces across the bar, along X (mm): for a finish after it.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    pub rough_depth: f64,
    pub rough_step: f64,
    pub rough_feed: f64,
    pub finish_allowance: f64,
    pub finish_step: f64,
    pub finish_feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default = "default_segment_deg")]
    pub segment_deg: f64,
    #[serde(default = "default_grid")]
    pub grid: f64,
    #[serde(default = "default_footprint_step")]
    pub footprint_step: f64,
    /// Turn only this X span of the profile (picked bands); None: all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_range: Option<[f64; 2]>,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

/// Diamond knurl: families of helical V grooves over a conical body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HelicalKnurl {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the bar, radially (mm): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    pub body_back: [f64; 2],
    pub body_front: [f64; 2],
    pub count: u32,
    pub helix_angle: f64,
    /// "diamond": the grooves along helices, `families` of them crossing (two opposite:
    /// diamonds); "straight": grooves along X, parallel to the axis (the helix angle and the
    /// families unused). (Mar: "a selection box as a parameter for diamond knurl or straight
    /// knurls")
    #[serde(default = "default_knurl_pattern", skip_serializing_if = "is_diamond")]
    pub pattern: String,
    #[serde(default = "default_fill")]
    pub fill: f64,
    pub passes: Vec<f64>,
    #[serde(default = "default_families")]
    pub families: Vec<i32>,
    #[serde(default = "default_runout")]
    pub runout: f64,
    #[serde(default = "default_samples")]
    pub samples: usize,
    #[serde(default = "default_approach_clearance")]
    pub approach_clearance: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

/// Chamfer an edge with the flank of a V-bit while the part rotates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlankChamfer {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the bar, radially (mm): for a finish after it (Mar).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// `[x, r]` of the chamfer's outer corner on the finished part.
    pub edge: [f64; 2],
    /// Axial distance from the edge to the V-bit tip.
    pub tip_offset: f64,
    /// Extra radial stock per pass (last pass normally 0).
    pub passes: Vec<f64>,
    #[serde(default = "default_revolutions")]
    pub revolutions: f64,
    #[serde(default = "default_segment_deg")]
    pub segment_deg: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

/// Rotary thread milling: an outside screw thread of `diameter` (its major) and `pitch` cut round
/// the bar from `x_start` to `x_end` with a V-bit standing radially over the axis (Y 0): A turns
/// continuously while X advances one lead (`pitch` x `starts`) a turn, X and A together, the V
/// taken down to the thread's depth in radial `passes` (see [`crate::strategy::rotary_thread`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryThread {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the thread's flanks, radially (mm): a shallower thread.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Where the thread starts and ends along X (either way round).
    pub x_start: f64,
    pub x_end: f64,
    /// The thread's major (nominal) diameter: the bar turned to it before.
    pub diameter: f64,
    pub pitch: f64,
    /// Threads side by side (multi-start): the lead is `pitch` x `starts`.
    #[serde(default = "default_one")]
    pub starts: u32,
    /// "right" or "left".
    #[serde(default = "default_right")]
    pub hand: String,
    /// "climb": A turning up (the work's top running towards -Y); "conventional": down.
    #[serde(default = "default_direction")]
    pub direction: String,
    /// The V's depth below the major diameter; None: where a V of the tool's angle has its
    /// flanks on the ISO profile's (7/8 H for 60°: half a pitch wide at the pitch diameter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_depth: Option<f64>,
    /// Radial passes to the depth, each taking the same area of the V (deep first, then less).
    #[serde(default = "default_thread_passes")]
    pub passes: u32,
    /// Passes again at the full depth.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub spring_passes: u32,
    /// How far past a free end (no shoulder) the V runs out in the air, beyond where it is
    /// clear of the bar (mm); at a shoulder it stops short and lifts out.
    #[serde(default = "default_thread_runout")]
    pub runout: f64,
    /// Angular length of each move (degrees).
    #[serde(default = "default_thread_segment")]
    pub segment_deg: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// See [`FlankChamfer::ramp_angle`].
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

fn default_thread_passes() -> u32 {
    4
}

fn default_thread_runout() -> f64 {
    1.0
}

fn default_thread_segment() -> f64 {
    3.0
}

/// Parting (rotary): a groove cut radially into the turning bar at `x` with a flat end mill or
/// a V-bit, in a helical infeed (the radius falls as A turns), its depth per turn and its feed
/// tapering towards the axis, to a full cut-off (leaving a sliver to break, if asked) or down
/// to a radius. A groove wider than the tool is cut in steps along X; the part-side edge can
/// be chamfered first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Parting {
    pub tool: u32,
    /// Stock to leave on the faces across the bar, along X (mm): for a finish after it.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    /// Axial position of the parting line: the groove's edge on the part's side, or its middle
    /// (see `side`).
    pub x: f64,
    /// Which side of the line the tool is on.
    #[serde(default, skip_serializing_if = "PartingSide::is_left")]
    pub side: PartingSide,
    /// Groove width along X (mm); 0 or less than the tool: the tool's width.
    #[serde(default)]
    pub width: f64,
    /// X step between the passes of a wider groove, as a fraction of the tool width.
    #[serde(default = "default_parting_step")]
    pub step_x: f64,
    /// Radius of the material at the groove (the part's, or the stock's when absent): the
    /// infeed starts just above it, the chamfer is measured from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// Radius to stop at; 0: a full cut-off.
    #[serde(default)]
    pub stop_radius: f64,
    /// Right through (Mar, 2026-12-05: "parting operations should be allowed to go all the way
    /// through"): the tool's tip down to the axis, the part cut off the bar, no neck left;
    /// `stop_radius` and `sliver` are then not used. Off (the default): a neck to saw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub through: bool,
    /// Right through: how far the tip goes past the axis (mm), so the part comes off whatever
    /// pip a rounded corner or a tool a hair off the axis would leave there (at most 1 mm).
    #[serde(default = "default_parting_past_axis")]
    pub past_axis: f64,
    /// Full cut-off: leave a core of this radius (mm) holding the part, to break off by hand;
    /// 0: right through.
    #[serde(default)]
    pub sliver: f64,
    /// Radial depth per turn at the outside (mm).
    pub depth_per_rev: f64,
    /// Depth per turn and feed at the axis, as a fraction of their values at the outside
    /// (they fall linearly with the radius, so the shrinking core is cut gently).
    #[serde(default = "default_parting_taper")]
    pub taper: f64,
    /// Chamfer the part-side edge by this much (mm along X) before parting; 0: none. A V-bit
    /// cuts it with its flank, a flat end mill in small steps.
    #[serde(default)]
    pub chamfer: f64,
    /// Angular length of each move (degrees).
    #[serde(default = "default_segment_deg")]
    pub segment_deg: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// See [`FlankChamfer::ramp_angle`].
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

fn default_parting_step() -> f64 {
    0.8
}

/// Which side of a parting's line the tool (and the groove it cuts) is on: the waste's.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PartingSide {
    /// Towards -X (the chuck): the part on the +X side, its edge on the line.
    #[default]
    Left,
    /// Towards +X (the front): the part on the -X side, its edge on the line.
    Right,
    /// The groove's middle on the line.
    Centered,
}

impl PartingSide {
    fn is_left(&self) -> bool {
        *self == PartingSide::Left
    }
}
fn default_parting_taper() -> f64 {
    0.4
}

fn default_parting_past_axis() -> f64 {
    0.2
}

/// Raster direction for [`RotaryFinish`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FinishPattern {
    /// Passes along X at constant A, stepping over in A (zig-zag, linked along A).
    Along,
    /// One helix around the axis, advancing `stepover_mm` in X per revolution.
    Around,
    /// Rotary parallel's "line": as [`FinishPattern::Along`].
    Line,
    /// Rotary parallel's "circular": rings round the axis at fixed X, `stepover_mm` apart
    /// in X (a full turn each, or across `a_range` and back).
    Circular,
    /// Rotary parallel's "spiral": as [`FinishPattern::Around`] (a full turn at each end).
    Spiral,
}

/// How the rings of a circular rotary parallel are spaced along X.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RingSpacing {
    /// `stepover_mm` apart in X (plan view): the spacing before the choice existed.
    #[default]
    Constant,
    /// A stepover apart on the surface, by the mean over the turn of the surface's slope.
    Mean,
    /// A stepover apart on the surface at its steepest slope along the ring: the stepover along
    /// the surface never exceeds the one set.
    Steepest,
}

fn is_constant_spacing(v: &RingSpacing) -> bool {
    *v == RingSpacing::Constant
}

/// Finish the part mesh with a radial drop-cutter (flat, ball or V-bit).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryFinish {
    pub tool: u32,
    /// Stock to leave on the faces across the bar, along X (mm): for a finish after it.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    pub pattern: FinishPattern,
    /// Face regions of the part mesh the tool may touch (ids from
    /// [`crate::geometry::face_regions`] at 30°, filled from a face selection): passes run
    /// only where the tool rests on them, following the whole part. Empty: the whole part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// (survey item 2) How "rests on the picked faces" is told: "height" (the default, as
    /// before: dropped on them alone the tool sits as high as on the whole part, to 1e-6 mm) or
    /// "contact" (it rests on a picked triangle and on no other as high: not rolling off their
    /// edge down a tangent fillet; the moves between two points are tested along them too).
    #[serde(
        default = "default_on_faces_by",
        skip_serializing_if = "is_height_on_faces_by"
    )]
    pub on_faces_by: String,
    /// (survey item 26) Write runs of moves at one A that lie on a circle in X-Z (within the
    /// tolerance) as G2/G3 arcs in G18, not straight segments. Off: straight moves (as before).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arc_fit: bool,

    /// Axial extent `[start, end]` of the tool tip.
    pub x_range: [f64; 2],
    /// Angular extent (degrees) for `along`; a full turn by default.
    #[serde(default = "default_a_range")]
    pub a_range: [f64; 2],
    /// `along`: angular stepover (degrees). Alternatively give `stepover_mm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover_deg: Option<f64>,
    /// `along`: stepover measured at the part's largest radius; `around`: X advance per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover_mm: Option<f64>,
    /// The finish slider (0: the best finish, 1: the fastest): the spacing, and with the tool's
    /// finish profile the feed, for a ball (see [`crate::finish_profile::driven`]). None: the
    /// spacing as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<f64>,
    /// Sample spacing along X for `along` passes (mm).
    #[serde(default = "default_sample_mm")]
    pub sample_mm: f64,
    /// Sample spacing around the axis (degrees) for `around` and for links.
    #[serde(default = "default_sample_deg")]
    pub sample_deg: f64,
    /// Radial stock to leave (mm; read from `leave` as before).
    #[serde(default, alias = "leave", skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Largest allowed dip of a straight move below the surface (mm); moves are split until
    /// they stay within it.
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// (review item C5) The tolerance both ways: a straight move is also split where the surface
    /// falls away below it by more than `tolerance` (the move stands off the part there and leaves
    /// that much). Off (as before): split only where the surface rises above the move by more
    /// than `tolerance` (a gouge), a move over a surface that falls away under it left as it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub two_sided_tolerance: bool,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    /// `around`: add a full turn at the foot of every wall, which a helix would otherwise
    /// only touch once per turn.
    #[serde(default = "default_true")]
    pub clean_walls: bool,
    /// Lead-in: a pass comes onto the surface turning, from this high above it (mm), not a
    /// radial plunge onto it; 0: plunge.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub lead_in: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (Rotary parallel) the tool this far off the axis in Y (mm, a ball, at most its
    /// radius): the ball cuts off its tip, where it turns at speed; 0: over the axis.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub y_offset: f64,
    /// (Rotary parallel, circular) how the rings are spaced: `constant` (the default),
    /// `mean` or `steepest` (see [`RingSpacing`]).
    #[serde(default, skip_serializing_if = "is_constant_spacing")]
    pub ring_spacing: RingSpacing,
}

/// Rotary flowline (morph): finish the channels between the part's walls (an impeller's
/// blades) with passes that follow them, A and X together, a stepover apart across each
/// channel's floor, one after another without leaving it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryFlowline {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the faces across the bar, along X (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    /// Face regions of the part mesh to finish (see [`RotaryFinish::faces`]): the passes run only
    /// where the tool touches them. Empty: every channel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// Axial extent `[start, end]` of the tool tip.
    pub x_range: [f64; 2],
    /// Distance between passes across a channel's floor (mm, at its widest).
    pub stepover_mm: f64,
    /// The finish slider (0: the best finish, 1: the fastest): the spacing, and with the tool's
    /// finish profile the feed, for a ball (see [`crate::finish_profile::driven`]). None: the
    /// spacing as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<f64>,
    /// Point spacing along X (mm).
    #[serde(default = "default_flow_sample")]
    pub sample_mm: f64,
    /// A wall: where the surface stands more than this above the lowest at that X (mm); the
    /// channels are what is lower.
    #[serde(default = "default_wall_height")]
    pub wall_height: f64,
    /// What a pass spans: a channel's floor between its walls, or the whole sector from one
    /// wall's top to the next (the passes climbing the walls along their twist).
    #[serde(default)]
    pub span: FlowSpan,
    /// The channels' walls finished with the tool off the axis in Y, one or both sides of each
    /// blade (a pass then spans a wall, from its top to the middle of the channel's floor).
    #[serde(default, skip_serializing_if = "is_default_sides")]
    pub sides: FlowSides,
    /// How far off the axis (mm, for `sides`). 0: worked out for each side, the least that
    /// reaches all that can be.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub y_offset: f64,
    /// (Mar, 2026-12-17) The Y the tool may be at, `[from, to]` (mm, machine Y, either order; the
    /// tool's centre line, off the axis with `sides`): each side's Y and the turns that face the
    /// walls kept within it, a side that would need the other sign of Y left out, and any move
    /// still outside it cut out, the tool lifted to the safe radius and back down past it (see
    /// [`crate::ywindow`]). Over the axis (Y 0) it must take 0 in. None: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_range: Option<[f64; 2]>,
    /// For `sides`: Y varies along the passes, from each side's offset (`y_offset`, or worked
    /// out with it 0), the tool turned to face each point of a wall but for a lean of 15 degrees
    /// (off its tip), as far as the part lets it; false: one Y for each side.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub follow_walls: bool,
    /// With `follow_walls`: how the tool's lean is chosen along a pass ([`Lean`]).
    #[serde(default, skip_serializing_if = "is_default_lean")]
    pub lean: Lean,
    /// How the gouge check takes the tool's turned poses ([`PoseCheck`]).
    #[serde(default, skip_serializing_if = "is_default_pose_check")]
    pub pose_check: PoseCheck,
    /// For `sides` with the offset worked out (`y_offset` 0): one Y for each side, or one for each
    /// stretch of X ([`SideY`]).
    #[serde(default, skip_serializing_if = "is_default_side_y")]
    pub side_y: SideY,
    /// With picked faces: where the passes run ([`FlowPasses`]).
    #[serde(default, skip_serializing_if = "is_default_passes")]
    pub passes: FlowPasses,
    /// For `sides`: once the passes are done, a pencil pass along each wall's foot (its fillet to
    /// the floor), the tool turned to face the fillet as `follow_walls` turns it (A and Y
    /// together), for what the passes across it leave in the corner.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub fillet_pencil: bool,
    /// How the fillet pencil pass finds the wall's foot at each X ([`FilletFind`]).
    #[serde(default, skip_serializing_if = "is_default_fillet_find")]
    pub fillet_find: FilletFind,
    /// For `sides`: how the passes are spaced across a channel that changes width along X
    /// ([`PassSpacing`]).
    #[serde(default, skip_serializing_if = "is_default_pass_spacing")]
    pub pass_spacing: PassSpacing,
    /// (2026-12-19) The lead-in: how far above where a pass starts (or comes back onto the stock)
    /// the tool stops rapiding and comes in at the plunge feed (mm), and how far clear of the
    /// stock a rapid down to it must stay (the ball that much wider). 0.5: as before. Less: a
    /// shorter slow way in, a rapid closer to the stock.
    #[serde(
        default = "default_lead_in",
        skip_serializing_if = "is_default_lead_in"
    )]
    pub lead_in_mm: f64,
    /// (2026-12-19) The same for the fillet pencil pass (it overrides `lead_in_mm` there): the
    /// pencil passes' ways in, many and short, are most of what the lead-in costs.
    #[serde(
        default = "default_pencil_lead_in",
        skip_serializing_if = "is_default_pencil_lead_in"
    )]
    pub pencil_lead_in_mm: f64,
    /// On blade sides (Mar's #17): passes that roll round each blade's ends, its leading and
    /// trailing edges where it ends before the part and the X range do, from one side to the other
    /// at levels down the blade, for edges that come out round, not stepped.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub edge_wrap: bool,
    /// Which way the passes are cut ([`CutDirection`]): back and forth, or every one the same way.
    #[serde(default, skip_serializing_if = "is_default_cut_direction")]
    pub cut_direction: CutDirection,
    /// Radial stock to leave (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Largest allowed dip of a straight move below the surface (mm).
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// (review item C5) The tolerance both ways: a straight move is also split where the surface
    /// falls away below it by more than `tolerance` (the move stands off the part there and leaves
    /// that much). Off (as before): split only where the surface rises above the move by more
    /// than `tolerance` (a gouge), a move over a surface that falls away under it left as it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub two_sided_tolerance: bool,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    /// (review item C4) For `sides`: the passes go on over the blades' tips, the land on top of
    /// each wall. Off (as before): a side's passes start at the middle of the wall's top as its
    /// tool, off the axis, sees it (halfway between the two channels' edges), which on a tall or
    /// leaning blade is not the middle of the land, so a strip of it is left. On: with both
    /// sides each side's passes start at the middle of the land's highest stretch and half a
    /// stepover past it (the two sides' first passes overlap), with one side at the land's far
    /// edge; the land is the top of the wall as far as it is no steeper than 45 degrees either
    /// way.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tip_lands: bool,
    /// (review item C4) With `edge_wrap`, on blade sides: a blade's end with less than two ball
    /// radii and a sample (`sample_mm`) of the part past it (a leading edge just behind the hub's front)
    /// is wrapped too, each level only where every point of it has the tip in the X range and
    /// over the part's own length, with the part under it; the levels start at the blade's own
    /// top at its end (its highest on its middle plane round the wrap's origin: an end face that
    /// leans back is wrapped to its tip); and the tool stays upright over
    /// the axis all the way round. Off (as before): such an end is taken for the part's own end and
    /// left out, and the tool is turned to face the nearest face at each point (with
    /// `follow_walls`), which round a thin, leaning blade's end swings it from one face to the
    /// other.
    #[serde(default, skip_serializing_if = "is_false")]
    pub wrap_end_faces: bool,
    /// Rest finishing (Mar): the number of an earlier finish's bigger ball; the passes cut only
    /// where this tool reaches deeper than it could (fillets, narrow channel floors), up over the
    /// rest. 0: everywhere. Over the axis only.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub rest_tool: u32,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 45) Descents along the surface: "plunge" (the default, as before) or
    /// "stock" (at the cutting feed unless the tool's bottom goes into more than
    /// [`soft_stock`] of the stock as cut so far), as [`Raster3d::descents`].
    #[serde(
        default = "default_descents",
        skip_serializing_if = "is_plunge_descents"
    )]
    pub descents: String,
}

impl RotaryFlowline {
    /// Its `y_range` as `[lo, hi]` (in order); no limit: `[-inf, inf]`.
    pub fn y_lim(&self) -> [f64; 2] {
        match self.y_range {
            Some([a, b]) => [a.min(b), a.max(b)],
            None => [f64::NEG_INFINITY, f64::INFINITY],
        }
    }
}

/// Rotary wall finishing: finish the walls that radiate from the axis (an impeller's blade
/// faces) with waterlines on them, `step_down` apart in radius, A and X together along their
/// twist, both faces of every wall.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryWall {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the faces across the bar, along X (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    /// Face regions of the part mesh to finish (see [`RotaryFinish::faces`]): only their walls,
    /// where the tool rests on them alone. Empty: every wall in the X range.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// Axial extent `[start, end]` of the tool tip.
    pub x_range: [f64; 2],
    /// Radial distance between waterlines (mm).
    pub step_down: f64,
    /// The finish slider (0: the best finish, 1: the fastest): the spacing, and with the tool's
    /// finish profile the feed, for a ball (see [`crate::finish_profile::driven`]). None: the
    /// spacing as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<f64>,
    /// The tool upright this far off the axis in Y (mm; the faces either side of each wall
    /// with the offset to one side, then the other): its shank leans off the radius, clear of
    /// a wall leaning over the face it cuts. 0: over the axis.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub y_offset: f64,
    /// With a ball: Y varies along the passes, from `y_offset` (0: over the axis), the tool turned
    /// to face each point of a wall but for a lean of 15 degrees (off its tip), as far as the part
    /// lets it; false: Y stays at `y_offset`.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub follow_walls: bool,
    /// (Survey item 26) cut each wall with the side of a flat end mill in one pass along X,
    /// its axis along the wall's straight line from foot to top (ruled walls, see
    /// [`crate::strategy::rotary_flank`]); `leave_radial` is then the stock left on the walls.
    /// Off (the default): the waterlines.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flank: bool,
    /// With `follow_walls`: how the tool's lean is chosen along a pass ([`Lean`]).
    #[serde(default, skip_serializing_if = "is_default_lean")]
    pub lean: Lean,
    /// How the gouge check takes the tool's turned poses ([`PoseCheck`]).
    #[serde(default, skip_serializing_if = "is_default_pose_check")]
    pub pose_check: PoseCheck,
    /// Point spacing along X (mm), never finer than the tolerance (a finer one is planned at the
    /// tolerance, and said).
    #[serde(default = "default_flow_sample")]
    pub sample_mm: f64,
    /// Radial stock to leave (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Largest allowed dip of a straight move below the surface (mm).
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 45) Descents along the surface: "plunge" (the default, as before) or
    /// "stock" (at the cutting feed unless the tool's bottom goes into more than
    /// [`soft_stock`] of the stock as cut so far), as [`Raster3d::descents`].
    #[serde(
        default = "default_descents",
        skip_serializing_if = "is_plunge_descents"
    )]
    pub descents: String,
}

/// Rotary adaptive finishing (4-axis simultaneous): the part's surface round the bar finished to
/// one scallop height, region by region (see [`crate::strategy::adaptive_finish`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryAdaptiveFinish {
    pub tool: u32,
    /// Axial extent of the tool tip.
    pub x_range: [f64; 2],
    /// Angular extent (degrees); a full turn by default.
    #[serde(default = "default_a_range")]
    pub a_range: [f64; 2],
    /// 0: the best finish, 1: the fastest (see [`AdaptiveFinish::finish`]).
    #[serde(default = "default_finish")]
    pub finish: f64,
    /// Most the tool is put off the axis in Y (mm, at most the ball's radius) where the ball would
    /// cut with its tip; None: the ball's radius; 0: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_offset: Option<f64>,
    /// The levels on steep walls with Y varying along them, beyond the ball's radius: the tool
    /// turned to face each point of a wall but for a lean of 15 degrees (off its tip), as far as the
    /// part lets it; false: over the axis.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub follow_walls: bool,
    /// With `follow_walls`: how the tool's lean is chosen along a pass ([`Lean`]).
    #[serde(default, skip_serializing_if = "is_default_lean")]
    pub lean: Lean,
    /// How the gouge check takes the tool's turned poses ([`PoseCheck`]).
    #[serde(default, skip_serializing_if = "is_default_pose_check")]
    pub pose_check: PoseCheck,
    /// Slopes (degrees from square to the radius): see [`AdaptiveFinish::slope_shallow`].
    #[serde(default = "default_slope_shallow")]
    pub slope_shallow: f64,
    #[serde(default = "default_slope_steep")]
    pub slope_steep: f64,
    /// How far the regions reach over each other, as a fraction of the tool's radius.
    #[serde(default = "default_overlap")]
    pub overlap: f64,
    /// Without the tool's finish profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_profile: bool,
    /// Finish depth (mm): see [`AdaptiveFinish::finish_depth`].
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub finish_depth: f64,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    /// Radial stock to leave (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Stock to leave on the faces across the bar, along X (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    /// Face regions of the part mesh the tool may touch (see [`RotaryFinish::faces`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 45) Descents along the surface: "plunge" (the default, as before) or
    /// "stock" (at the cutting feed unless the tool's bottom goes into more than
    /// [`soft_stock`] of the stock as cut so far), as [`Raster3d::descents`].
    #[serde(
        default = "default_descents",
        skip_serializing_if = "is_plunge_descents"
    )]
    pub descents: String,
    /// The order its pieces are cut in ([`ChainOrder`]).
    #[serde(default, skip_serializing_if = "is_default_order")]
    pub order: ChainOrder,
}

/// Rotary pocket roughing (4-axis simultaneous): a pocket round the bar (between an
/// impeller's blades, a recess in a cylinder) within `x_range` and `a_range`, cleared level by
/// level `step_down` apart in radius, each level adaptively (constant engagement: the tool
/// takes the stepover's width as it goes, never a full-width slot but where it comes in, down
/// a helix where it has room). `rest`: from the stock as the operations before left it (in
/// 3D), not the whole bar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryPocket {
    pub tool: u32,
    /// Face regions of the part mesh whose pocket it clears: only where the tool over them comes
    /// down on them (a channel's floor picked: that channel). Empty: the whole range.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// Axial extent `[start, end]` of the tool tip.
    pub x_range: [f64; 2],
    /// Angular extent `[from, to]` (degrees) round the axis.
    #[serde(default = "full_turn")]
    pub a_range: [f64; 2],
    /// Radial depth per level (mm).
    pub step_down: f64,
    /// The width of material the tool takes, as a fraction of its diameter.
    #[serde(default = "default_pocket_stepover")]
    pub stepover: f64,
    /// Radial stock to leave on the part (mm).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    /// Down a helix where there is room (else a plunge).
    #[serde(default = "default_true")]
    pub helix: bool,
    /// From the stock as the operations before left it (in 3D).
    #[serde(default)]
    pub rest: bool,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// (survey item 17) Over a full turn, where its unrolled levels join round the axis (the
    /// clearing does not cross it): "start" (the default, as before) at the A range's start;
    /// "part" where the part stands highest round the axis (on a blade or a rib, not across a
    /// pocket, which would be cleared as two halves with an entry each).
    #[serde(default = "default_seam", skip_serializing_if = "is_start_seam")]
    pub seam: String,
}

/// Rotary deburring (4-axis simultaneous): the part's sharp convex edges within `x_range` that
/// a tool over the axis reaches (one face looking out from it: a blade's or a fin's top edges,
/// a groove's lips), each followed by a V-bit over the axis through it, its tip `depth` below
/// the edge: a chamfer `depth` down the wall and `depth` times the tan of the V's half angle
/// across the top (a 90° bit: 45°, `depth` each way).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryDeburr {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Face regions of the part mesh whose edges are deburred (one of an edge's two faces among
    /// them). Empty: every edge in the X range.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<String>,
    /// Axial extent `[start, end]` of the edges.
    pub x_range: [f64; 2],
    /// How far below the edge the tip goes (mm).
    #[serde(default = "default_deburr_depth")]
    pub depth: f64,
    /// An edge: where the faces turn by this much or more (degrees).
    #[serde(default = "default_deburr_angle")]
    pub min_angle: f64,
    /// Point spacing along the edges (mm).
    #[serde(default = "default_deburr_sample")]
    pub sample_mm: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// The order its pieces are cut in ([`ChainOrder`]).
    #[serde(default, skip_serializing_if = "is_default_order")]
    pub order: ChainOrder,
}

/// The order an operation's pieces (adaptive finishing's chains of levels on steep walls, the
/// edges to deburr) are cut in.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChainOrder {
    /// The nearest next, one at a time (as before; for deburring, the edges as they were found).
    #[default]
    Nearest,
    /// A tour short as a whole (`strategy/order.rs`, survey item 7): nearest next, then runs of
    /// pieces moved to where they add least (Or-opt); edges to deburr turned round where shorter.
    Tour,
}

fn is_default_order(o: &ChainOrder) -> bool {
    *o == ChainOrder::Nearest
}

/// How rotary flowline's fillet pencil pass finds the foot of a blade's wall at each X.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FilletFind {
    /// The first point of the tip's profile, after the wall, no steeper than 45 degrees (as
    /// before; over the faces as a whole only, not with picks).
    #[default]
    Foot,
    /// The rolling ball (survey item 8): where the tip's curves off the wall and off the floor
    /// meet (the ball touching both), between the profile's points; followed from one X to the
    /// next, a jump over a ball's radius lifting the tool; with picks too, where the ball
    /// touches them.
    RollingBall,
}

/// The least and most a lead-in may be (mm): under the least the rapid's ball is within the
/// check's own cells (0.3 mm) and stamps (0.4 mm) of the stock.
pub const LEAD_IN_MIN: f64 = 0.2;
/// See [`LEAD_IN_MIN`].
pub const LEAD_IN_MAX: f64 = 10.0;
/// The lead-in as it always was (mm).
pub const LEAD_IN: f64 = 0.5;
fn default_lead_in() -> f64 {
    LEAD_IN
}
fn is_default_lead_in(v: &f64) -> bool {
    *v == LEAD_IN
}
/// Which way rotary flowline cuts its passes (review item C3).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CutDirection {
    /// Back and forth (as before): each pass the other way from the one before it, linked to it
    /// on the surface at the channel's end. A blade side's wall is on the tool's right on every
    /// other pass and on its left on the rest.
    #[default]
    Zigzag,
    /// Every pass the same way: on blade sides the wall on the tool's right on every pass, so
    /// every pass climbs against the blade's wall (the spindle clockwise), while over the floor
    /// half of each side it cuts mostly conventional; one side's passes go towards +X and the
    /// other's towards -X; over the axis the side the passes step to on its right. After each
    /// pass the tool goes up to the safe radius, back over the next pass's start, down by rapid
    /// to the lead-in over the stock and in at the plunge feed. The fillet pencil pass and each
    /// level round a blade's end go the same way.
    OneWay,
}

fn is_default_cut_direction(d: &CutDirection) -> bool {
    *d == CutDirection::Zigzag
}

/// The fillet pencil pass's lead-in (mm).
pub const PENCIL_LEAD_IN: f64 = 0.5;
fn default_pencil_lead_in() -> f64 {
    PENCIL_LEAD_IN
}
fn is_default_pencil_lead_in(v: &f64) -> bool {
    *v == PENCIL_LEAD_IN
}
fn is_default_fillet_find(f: &FilletFind) -> bool {
    *f == FilletFind::Foot
}

/// How rotary flowline spaces its passes on blade sides (review item C2).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PassSpacing {
    /// Even by fraction (as before): as many passes as the longest way down a wall and over the
    /// floor needs, every one of them at every X, pass k at k/n of the way there. Where that way
    /// is shorter the passes are closer together, and across a blade that runs askew of X they
    /// are closer than along the way.
    #[default]
    ByFraction,
    /// Even on the surface: each pass the stepover from the one before it (the ball's centre,
    /// square to the pass), from the wall's top. Where the way is shorter the passes that do not
    /// fit stop, and start again where it is longer; the last one that fits is halfway between
    /// the pass before it and the last (no nearer than half a stepover). With both sides the
    /// second side's passes go up to the first side's last pass, which is not cut twice, and a
    /// stretch that only cuts what was cut already is left out.
    OnSurface,
}

fn is_default_pass_spacing(p: &PassSpacing) -> bool {
    *p == PassSpacing::ByFraction
}

fn default_deburr_depth() -> f64 {
    0.3
}

fn default_deburr_angle() -> f64 {
    45.0
}

fn default_deburr_sample() -> f64 {
    0.2
}

fn full_turn() -> [f64; 2] {
    [0.0, 360.0]
}

fn default_pocket_stepover() -> f64 {
    0.15
}

/// What a rotary flowline's pass spans.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlowSpan {
    /// A channel's floor, between the feet of its walls.
    #[default]
    Floor,
    /// From one wall's top to the next: over the walls too.
    Sector,
}

/// How a pass that faces the walls (`follow_walls`) chooses the tool's lean, its turn about the
/// ball's centre (Y and A together) off the radius.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Lean {
    /// Each point on its own: turned as far toward the wall as the part lets it, trying a whole,
    /// three quarters, half and a quarter of the turn (the lean as it was before the smooth one).
    #[default]
    PerPoint,
    /// Along the whole pass at once (`strategy/lean.rs`): the leans each point allows,
    /// then the one near the wall's that changes least from point to point, A's turn capped;
    /// split where no smooth one goes on.
    Smooth,
}

fn is_default_lean(l: &Lean) -> bool {
    *l == Lean::PerPoint
}

/// How the gouge check takes an operation's turned poses (the tool off the radius).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PoseCheck {
    /// Each pose where it ends (as before): the moves between are not checked.
    #[default]
    Ends,
    /// Also the moves between: where the tool turns over 1 degree from one pose to the next,
    /// the move is cut into 1 degree steps (the tip and A going as the machine takes them) and
    /// each step checked.
    Between,
}

fn is_default_pose_check(p: &PoseCheck) -> bool {
    *p == PoseCheck::Ends
}

/// The Y a rotary flowline's blade side is cut from (with the offset worked out): the seed the
/// turned poses start from, and where the passes' points are found.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SideY {
    /// One Y for each side, the least that reaches what can be of the whole X range (as before).
    #[default]
    One,
    /// One for each 2 mm stretch of X, its own walls', changing no faster than 0.5 mm a mm: a
    /// blade that twists or leans more at one end reached all along (survey item 4).
    PerX,
}

fn is_default_side_y(s: &SideY) -> bool {
    *s == SideY::One
}

/// The blade sides a rotary flowline finishes with the tool off the axis.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlowSides {
    /// The tool over the axis, across each channel.
    #[default]
    OverAxis,
    /// The wall at each channel's A+ end.
    Plus,
    /// The wall at its A- end.
    Minus,
    /// Both, one after the other.
    Both,
}

fn is_default_sides(s: &FlowSides) -> bool {
    *s == FlowSides::OverAxis
}

/// Where a rotary flowline's passes run on its picked faces.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlowPasses {
    /// Along the channels, stepped across them by a share of their angle (as before), kept to
    /// where the tool rests on the picks.
    #[default]
    Angle,
    /// On the picked faces themselves (`strategy/field_finish.rs`, the toolpath survey's item
    /// 5): the level curves of a harmonic field between the picks' two sides (their boundary cut
    /// at its front and back, or its two loops), as many as the widest place needs: the passes
    /// morph from one side to the other and cannot leave the picks or cross.
    Morph,
    /// On the picked faces: rings at the stepover from their edge, by geodesic distance (the heat
    /// method), inward.
    Geodesic,
}

fn is_default_passes(p: &FlowPasses) -> bool {
    *p == FlowPasses::Angle
}

fn default_flow_sample() -> f64 {
    0.25
}

fn default_wall_height() -> f64 {
    1.0
}

/// Descents at up to 30 degrees run at the cutting feed (Mar, 2026-11-17).
pub fn default_ramp_angle() -> f64 {
    30.0
}

fn default_true() -> bool {
    true
}

/// Rough the stock down to a mesh (or revolved profile) in radial levels, each a helix along X.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RotaryRough {
    pub tool: u32,
    /// The angles round the axis it cuts within (degrees, [from, to]); a full turn by default.
    /// Less than a turn: its moves outside are left out, the tool lifted between (see
    /// [`crate::awindow`]).
    #[serde(default = "default_a_range", skip_serializing_if = "is_full_turn")]
    pub a_range: [f64; 2],
    /// Stock to leave on the faces across the bar, along X (mm): for a finish after it.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub leave_axial: f64,
    /// Axial extent of the tool tip.
    pub x_range: [f64; 2],
    /// Radial depth per level (mm).
    pub step_down: f64,
    /// X advance per turn (mm).
    pub step_x: f64,
    /// Radial stock left on the part for finishing (mm).
    #[serde(default, alias = "allowance", skip_serializing_if = "is_zero_f64")]
    pub leave_radial: f64,
    /// Points per turn are spaced this far apart (degrees).
    #[serde(default = "default_rough_sample_deg")]
    pub sample_deg: f64,
    /// Largest dip of a straight move below the allowance surface (mm).
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// The tip never goes below this radius (mm, >= 0).
    #[serde(default)]
    pub min_radius: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    /// Descents gentler than this (degrees below the horizontal, along the path) run at
    /// the cutting feed; steeper ones are slowed so the tip falls no faster than
    /// `plunge_feed`. 0: every descent is slowed.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    /// Smoothing tolerance (mm): fewer, smoother moves within it (see
    /// [`crate::smoothing`]); None: the type's default; 0: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
    /// Rest roughing on the 4th axis: only where the operations before it in the setup left
    /// material (simulated), angle by angle; round the rest at the air feed (Mar's impeller:
    /// the hub under the blades, which no index of the roughing reached).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    /// Rest roughing on the 3D stock: the most a pass may take per mm of travel (mm3/mm). A
    /// level's pass that would take more goes in two, half a step down each; where the
    /// second still would, slower in proportion (to 0.6 of the feed). None: 1.5 times the
    /// tool's normal bite (buried to its centre: a ball's half disc, a flat's radius by its
    /// width).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bite: Option<f64>,
}

fn default_rough_sample_deg() -> f64 {
    6.0
}

fn default_a_range() -> [f64; 2] {
    [0.0, 360.0]
}
fn is_full_turn(a: &[f64; 2]) -> bool {
    (a[1] - a[0]).abs() >= 360.0 - 1e-9
}
fn default_tolerance() -> f64 {
    0.005
}
fn default_sample_mm() -> f64 {
    0.1
}
fn default_sample_deg() -> f64 {
    2.0
}
fn default_segment_deg() -> f64 {
    6.0
}
fn default_grid() -> f64 {
    0.02
}
fn default_footprint_step() -> f64 {
    0.01
}
fn default_fill() -> f64 {
    1.0
}
fn default_knurl_pattern() -> String {
    "diamond".into()
}
fn is_diamond(p: &str) -> bool {
    p == "diamond"
}
fn default_families() -> Vec<i32> {
    vec![1, -1]
}
fn default_runout() -> f64 {
    0.6
}
fn default_samples() -> usize {
    120
}
fn default_approach_clearance() -> f64 {
    0.5
}
fn default_revolutions() -> f64 {
    2.0
}
