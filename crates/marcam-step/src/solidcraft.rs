//! SolidCraft designs (`.sc`, a legacy `.solidcraft` container, or the plain JSON design) as
//! marcam parts with live parameters, through SolidCraft's exchange crate
//! (`solidcraft-exchange`, MIT OR Apache-2.0; see docs/THIRD-PARTY.md).
//!
//! - [`open`]: the design, kept, so later builds reuse its evaluation (a changed value
//!   recomputes only the features it reaches);
//! - [`Design::params`]: its parameters (name, expression, value, unit, source, comment,
//!   favourite) and [`Design::configurations`]: its configuration rows;
//! - [`Design::build`]: the part at given values (and configuration row) as a [`marcam::Mesh`]
//!   whose triangles carry face numbers exactly as a STEP import's do (so the engine's face
//!   regions are the design's faces, "s1", "s2", ...), with each face's SolidCraft name
//!   (persistent through the design's history) and the build's failures.
//!
//! A value the design cannot take, or one that makes a feature fail, is a typed [`Error`]:
//! the design itself is never changed, so the part as it was stays.

use marcam::Mesh;
use serde::Serialize;
use serde_json::{json, Value};
use solidcraft_exchange as sx;
use std::collections::BTreeMap;

/// Whether `bytes` (or a file named `name`) is a SolidCraft design: a `.sc` / `.solidcraft`
/// file, or JSON that says `"format": "solidcraft/N"`.
pub fn is_design(bytes: &[u8], name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".sc") || lower.ends_with(".solidcraft") || lower.ends_with(".solvecraft") {
        return true;
    }
    if bytes.starts_with(b"PK\x03\x04") {
        // a design container is a zip; so is a 3MF: only the name tells them apart
        return false;
    }
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    t.starts_with('{') && t.contains("\"format\"") && t.contains("\"solidcraft/")
}

/// What went wrong, typed: the part as it was stays.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Error {
    /// Not a design this build reads.
    Read { message: String },
    /// No parameter by that name.
    UnknownParameter { parameter: String, message: String },
    /// A value the parameter cannot take (empty, of another kind, ...).
    ParameterValue { parameter: String, message: String },
    /// The values refused together (an expression that does not parse, a cycle).
    Overrides { message: String },
    /// Timeline features failed with these values.
    Evaluation {
        message: String,
        failures: Vec<Failure>,
    },
    /// No configuration row by that name.
    UnknownConfiguration {
        configuration: String,
        message: String,
    },
    /// Too large, or out of range.
    Limit { message: String },
    /// The design has nothing to machine (no bodies), or something else.
    Other { message: String },
}

impl Error {
    pub fn message(&self) -> &str {
        match self {
            Error::Read { message }
            | Error::UnknownParameter { message, .. }
            | Error::ParameterValue { message, .. }
            | Error::Overrides { message }
            | Error::Evaluation { message, .. }
            | Error::UnknownConfiguration { message, .. }
            | Error::Limit { message }
            | Error::Other { message } => message,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for Error {}

impl From<sx::Error> for Error {
    fn from(e: sx::Error) -> Self {
        let message = format!("SolidCraft: {e}");
        match e {
            sx::Error::Read(_) => Error::Read { message },
            sx::Error::UnknownParameter(n) => Error::UnknownParameter {
                parameter: n.0,
                message,
            },
            sx::Error::ParameterValue { name, .. } => Error::ParameterValue {
                parameter: name.0,
                message,
            },
            sx::Error::Overrides(_) => Error::Overrides { message },
            sx::Error::Evaluation(fs) => Error::Evaluation {
                message,
                failures: fs
                    .into_iter()
                    .map(|f| Failure {
                        feature: f.id.0,
                        name: f.name,
                        message: f.message,
                    })
                    .collect(),
            },
            sx::Error::Limit(_) => Error::Limit { message },
            _ => Error::Other { message },
        }
    }
}

/// A timeline feature that failed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Failure {
    pub feature: u64,
    pub name: String,
    pub message: String,
}

/// One parameter of the design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    pub name: String,
    /// The expression as the design stores it.
    pub expression: String,
    /// "length", "angle", "number", "text", or "invalid" (does not evaluate).
    pub kind: &'static str,
    /// The value in `display_unit` (a length in mm when the design shows mm, an angle in degrees
    /// when it shows deg, ...); None for a text or an invalid value.
    pub value: Option<f64>,
    /// A text parameter's text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The unit the design shows it in (`mm`, `in`, `deg`; empty when unit-less).
    pub display_unit: String,
    /// "user", "sketch", "feature" (or "other").
    pub source: &'static str,
    pub comment: String,
    /// Marked a favourite in the design.
    pub favourite: bool,
}

/// One configuration row: its name, the parameter values it sets and the features it
/// suppresses (or brings back).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Configuration {
    pub name: String,
    /// Parameter name → expression.
    pub values: BTreeMap<String, String>,
    /// Feature id → suppressed.
    pub suppress: BTreeMap<u64, bool>,
}

/// A design opened: kept, so its builds share one evaluation.
pub struct Design {
    design: sx::Design,
    favourites: std::collections::BTreeSet<String>,
    configurations: Vec<Configuration>,
    active: Option<String>,
}

/// A design's bytes opened.
pub fn open(bytes: &[u8]) -> Result<Design, Error> {
    let design = sx::open(bytes)?;
    // favourites and configurations: the design's document (the exchange keeps its own copy)
    let (favourites, configurations, active) = match solidcraft_io::read_design(bytes) {
        Ok(doc) => {
            let table = &doc.configs;
            let mut rows = Vec::new();
            for r in &table.rows {
                let mut values = BTreeMap::new();
                let mut suppress = BTreeMap::new();
                for (col, cell) in table.columns.iter().zip(&r.cells) {
                    match col {
                        solidcraft_doc::config::Column::Param(name) if !cell.trim().is_empty() => {
                            values.insert(name.clone(), cell.clone());
                        }
                        solidcraft_doc::config::Column::Suppress(id) => {
                            if let Ok(s) = solidcraft_doc::config::suppression_cell(cell) {
                                suppress.insert(*id, s);
                            }
                        }
                        _ => {}
                    }
                }
                rows.push(Configuration {
                    name: r.name.clone(),
                    values,
                    suppress,
                });
            }
            (doc.favorites.clone(), rows, table.active.clone())
        }
        Err(_) => Default::default(),
    };
    Ok(Design {
        design,
        favourites,
        configurations,
        active,
    })
}

/// A length in mm as a number in `unit`.
fn length_in(mm: f64, unit: &str) -> f64 {
    match unit {
        "cm" => mm / 10.0,
        "m" => mm / 1000.0,
        "um" | "µm" => mm * 1000.0,
        "in" | "\"" => mm / 25.4,
        "ft" | "'" => mm / 304.8,
        _ => mm,
    }
}

/// The parameters of a snapshot or design, as [`Param`]s.
fn params_of(
    list: &[sx::Parameter],
    favourites: &std::collections::BTreeSet<String>,
) -> Vec<Param> {
    list.iter()
        .map(|p| {
            let unit = p.display_unit.clone();
            let (kind, value, text) = match &p.value {
                sx::ParameterValue::Quantity(sx::Quantity::Length(l)) => {
                    ("length", Some(length_in(l.0, &unit)), None)
                }
                sx::ParameterValue::Quantity(sx::Quantity::Angle(a)) => (
                    "angle",
                    Some(if unit == "rad" { a.0 } else { a.0.to_degrees() }),
                    None,
                ),
                sx::ParameterValue::Quantity(sx::Quantity::Number(n)) => ("number", Some(*n), None),
                sx::ParameterValue::Quantity(_) => ("number", None, None),
                sx::ParameterValue::Text(t) => ("text", None, Some(t.clone())),
                _ => ("invalid", None, None),
            };
            Param {
                name: p.name.0.clone(),
                expression: p.expression.clone(),
                kind,
                value: value.map(|v| (v * 1e9).round() / 1e9),
                text,
                display_unit: unit,
                source: match p.source {
                    sx::ParameterSource::User => "user",
                    sx::ParameterSource::Sketch => "sketch",
                    sx::ParameterSource::Feature => "feature",
                    _ => "other",
                },
                comment: p.comment.clone(),
                favourite: favourites.contains(&p.name.0),
            }
        })
        .collect()
}

/// A design built at some values: the part and what it is made of.
#[derive(Debug, Clone)]
pub struct Part {
    /// The bodies' triangles, each with its face (numbered from 1 across the bodies, in the
    /// design's order), as a STEP import's mesh.
    pub mesh: Mesh,
    pub bodies: usize,
    pub faces: usize,
    pub body_names: Vec<String>,
    /// Face `n`'s SolidCraft name (its body's and its own, `body/face`) at `face_names[n - 1]`.
    pub face_names: Vec<String>,
    /// Whether face `n`'s name was worked out from the geometry rather than followed through
    /// the design's history (weaker: a pick follows it only where the geometry agrees).
    pub inferred: Vec<bool>,
    /// Features that failed (only when failures were allowed).
    pub failures: Vec<Failure>,
    /// The parameters at these values.
    pub params: Vec<Param>,
}

impl Part {
    /// What came in, as JSON (no mesh).
    pub fn info(&self) -> Value {
        json!({
            "bodies": self.bodies, "faces": self.faces, "triangles": self.mesh.triangles.len(),
            "names": self.body_names, "face_names": self.face_names, "inferred": self.inferred,
            "failures": self.failures, "params": self.params,
        })
    }
}

/// How a build goes.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// Chord tolerance (mm); 0 or less: [`crate::DEFAULT_CHORD`].
    pub chord: f64,
    /// A configuration row to apply first (its values, then `overrides` over them).
    pub configuration: Option<String>,
    /// Keep what the rest of the timeline builds when features fail (listed in `failures`).
    pub failures_allowed: bool,
}

impl Design {
    /// The design's name.
    pub fn name(&self) -> &str {
        self.design.name()
    }

    /// Every parameter at the design's own values, in the design's order.
    pub fn params(&self) -> Vec<Param> {
        params_of(&self.design.parameters(), &self.favourites)
    }

    /// The design's configuration rows (none for most designs).
    pub fn configurations(&self) -> &[Configuration] {
        &self.configurations
    }

    /// The row active when the design was saved.
    pub fn active_configuration(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// The parameters and configurations as JSON.
    pub fn info(&self) -> Value {
        json!({
            "name": self.name(), "params": self.params(),
            "configurations": self.configurations, "active": self.active,
        })
    }

    /// The part with `overrides` (parameter name → expression, as typed in SolidCraft: `30 mm`,
    /// `width / 2`; a plain number is in the unit the design shows the parameter in).
    pub fn build(
        &self,
        overrides: &[(String, String)],
        opts: &BuildOptions,
    ) -> Result<Part, Error> {
        let chord = if opts.chord.is_finite() && opts.chord > 0.0 {
            opts.chord.max(sx::MIN_TOLERANCE_MM)
        } else {
            crate::DEFAULT_CHORD
        };
        let params = self.design.parameters();
        let mut all: Vec<(String, String)> = Vec::new();
        let mut edits = Vec::new();
        if let Some(name) = &opts.configuration {
            let row = self
                .configurations
                .iter()
                .find(|r| &r.name == name)
                .ok_or_else(|| Error::UnknownConfiguration {
                    configuration: name.clone(),
                    message: format!("SolidCraft: the design has no configuration \"{name}\""),
                })?;
            all.extend(row.values.iter().map(|(k, v)| (k.clone(), v.clone())));
            edits.extend(
                row.suppress
                    .iter()
                    .filter(|(_, s)| **s)
                    .map(|(id, _)| sx::Edit::Suppress(sx::FeatureId(*id))),
            );
        }
        for (k, v) in overrides {
            all.retain(|(n, _)| n != k);
            all.push((k.clone(), with_unit(&params, k, v)));
        }
        let options = sx::Options::default()
            .with_overrides(all.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .with_tolerance(sx::Tolerance::Absolute(chord))
            .with_edits(edits)
            .with_failures_allowed(opts.failures_allowed);
        let snap = self.design.snapshot(&options)?;
        if snap.bodies.is_empty() {
            return Err(Error::Other {
                message: "SolidCraft: the design has no bodies with these values".into(),
            });
        }
        let mut mesh = Mesh::default();
        let mut face_names = Vec::new();
        let mut inferred = Vec::new();
        let mut body_names = Vec::new();
        for b in &snap.bodies {
            let base = face_names.len() as u32;
            for f in &b.faces {
                let n = base + f.index.0 + 1;
                for t in &f.triangles {
                    let tri = t.map(|v| b.positions[v.0 as usize].0);
                    mesh.triangles.push(tri);
                    mesh.faces.push(n);
                }
            }
            let count = b
                .faces
                .iter()
                .map(|f| f.index.0 as usize + 1)
                .max()
                .unwrap_or(0);
            let mut names = vec![String::new(); count];
            let mut inf = vec![false; count];
            for f in &b.faces {
                names[f.index.0 as usize] = format!("{}/{}", b.name.0, f.name.0);
                inf[f.index.0 as usize] = f.inferred;
            }
            face_names.extend(names);
            inferred.extend(inf);
            body_names.push(b.name.0.clone());
        }
        if face_names.len() > u16::MAX as usize {
            return Err(Error::Limit {
                message: format!("SolidCraft: {} faces, more than 65535", face_names.len()),
            });
        }
        Ok(Part {
            bodies: snap.bodies.len(),
            faces: face_names.len(),
            body_names,
            face_names,
            inferred,
            failures: snap
                .failures
                .iter()
                .map(|f| Failure {
                    feature: f.feature.0,
                    name: f.name.clone(),
                    message: f.message.clone(),
                })
                .collect(),
            params: params_of(&snap.parameters, &self.favourites),
            mesh,
        })
    }
}

/// A plain number typed for a parameter, in the unit the design shows it in (`30` for a length
/// shown in inches is 30 in); anything else as typed.
fn with_unit(params: &[sx::Parameter], name: &str, v: &str) -> String {
    let t = v.trim();
    if t.parse::<f64>().is_ok() {
        if let Some(p) = params.iter().find(|p| p.name.0 == name) {
            if matches!(
                p.value,
                sx::ParameterValue::Quantity(sx::Quantity::Length(_))
                    | sx::ParameterValue::Quantity(sx::Quantity::Angle(_))
            ) && !p.display_unit.is_empty()
            {
                return format!("{t} {}", p.display_unit);
            }
        }
    }
    v.to_string()
}

/// The file name endings of designs ([`marcam::mesh::set_design_reader`]).
pub const ENDS: &[&str] = &[".sc", ".solidcraft"];

/// A design's bytes built at `values` and `configuration`, for the engine
/// ([`marcam::mesh::DesignReader`]: `Mesh::load` and every project's part that is a design).
pub fn read_for_engine(
    bytes: &[u8],
    values: &[(String, String)],
    configuration: Option<&str>,
) -> Result<marcam::mesh::DesignPart, String> {
    let d = open(bytes).map_err(|e| e.to_string())?;
    let opts = BuildOptions {
        configuration: configuration.map(str::to_string),
        ..Default::default()
    };
    let p = d.build(values, &opts).map_err(|e| e.to_string())?;
    Ok(marcam::mesh::DesignPart {
        mesh: p.mesh,
        face_names: p.face_names,
        inferred: p.inferred,
    })
}

/// `NAME=EXPR` pairs (the command line's `--param`) as overrides.
pub fn parse_params(list: &[String]) -> Result<Vec<(String, String)>, String> {
    list.iter()
        .map(|s| {
            let (k, v) = s
                .split_once('=')
                .ok_or_else(|| format!("--param {s}: write it as NAME=VALUE"))?;
            let (k, v) = (k.trim(), v.trim());
            if k.is_empty() || v.is_empty() {
                return Err(format!("--param {s}: write it as NAME=VALUE"));
            }
            Ok((k.to_string(), v.to_string()))
        })
        .collect()
}
