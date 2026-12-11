//! Wizards: generators that read a model and a setup and add ordinary, editable operations.
//! The first is the 4th-axis knurl wizard, which rebuilds the knurled-knob program (turn the
//! profile, cut a diamond knurl on a conical body face, chamfer the front edge with the
//! V-bit flank) from the part's faces instead of hand-typed coordinates.

use crate::geometry::FaceRegion;
use crate::job::{FlankChamfer, HelicalKnurl, Operation, RotaryTurning};
use crate::project::{Output, Project, ProjectOp};
use serde::{Deserialize, Serialize};

/// Parameters of the knurl wizard (defaults are the knob that was cut on the Z1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KnurlWizard {
    /// Setup to add to.
    pub setup: String,
    /// Profile or mesh model to read faces from.
    pub model: String,
    /// The conical (or cylindrical) body face to knurl, by face id; None = the largest cone
    /// or cylinder.
    pub body_face: Option<String>,
    pub flat_tool: u32,
    pub vbit_tool: u32,
    pub count: u32,
    pub helix_angle: f64,
    /// "diamond" or "straight" (see [`HelicalKnurl::pattern`]).
    pub pattern: String,
    pub fill: f64,
    pub passes: Vec<f64>,
    pub knurl_feed: f64,
    pub plunge_feed: f64,
    /// Turning (rough + finish the profile) before knurling.
    pub turn: bool,
    pub rough_depth: f64,
    pub rough_step: f64,
    pub rough_feed: f64,
    pub finish_allowance: f64,
    pub finish_step: f64,
    pub finish_feed: f64,
    /// Chamfer the front edge with the V-bit flank.
    pub chamfer: bool,
    pub chamfer_tip_offset: f64,
    pub chamfer_passes: Vec<f64>,
    /// Output (G-code file) names.
    pub turn_output: String,
    pub knurl_output: String,
}

impl Default for KnurlWizard {
    fn default() -> Self {
        KnurlWizard {
            setup: "setup1".into(),
            model: "profile".into(),
            body_face: None,
            flat_tool: 1,
            vbit_tool: 2,
            count: 30,
            helix_angle: 30.0,
            pattern: "diamond".into(),
            fill: 0.95,
            passes: vec![0.6, 1.0],
            knurl_feed: 200.0,
            plunge_feed: 60.0,
            turn: true,
            rough_depth: 0.4,
            rough_step: 1.0,
            rough_feed: 300.0,
            finish_allowance: 0.15,
            finish_step: 0.4,
            finish_feed: 250.0,
            chamfer: true,
            chamfer_tip_offset: 0.5,
            chamfer_passes: vec![0.2, 0.0],
            turn_output: "knob_1_profile".into(),
            knurl_output: "knob_2_knurl".into(),
        }
    }
}

/// Snap to 1e-6 mm so derived coordinates come out as the round numbers they are.
fn snap(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// What the wizard added, for the host to show.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WizardResult {
    pub operations: Vec<String>,
    pub outputs: Vec<String>,
    pub notes: Vec<String>,
}

impl KnurlWizard {
    /// Add the operations and outputs to the project.
    pub fn run(
        &self,
        p: &mut Project,
        meshes: &dyn Fn(&str) -> Option<crate::Mesh>,
    ) -> Result<WizardResult, String> {
        let regions = p.model_regions(&self.model, meshes).ok_or(format!(
            "knurl wizard: no model {:?} (or its mesh is not loaded)",
            self.model
        ))?;
        let body = match &self.body_face {
            Some(id) => regions.iter().find(|r| &r.id == id).ok_or(format!(
                "knurl wizard: model {:?} has no face {id:?}",
                self.model
            ))?,
            None => regions
                .iter()
                .filter(|r| r.shape == "cone" || r.shape == "cylinder")
                .max_by(|a, b| a.area.total_cmp(&b.area))
                .ok_or("knurl wizard: the model has no conical or cylindrical face")?,
        };
        if body.shape != "cone" && body.shape != "cylinder" {
            return Err(format!(
                "knurl wizard: face {} is a {}, not a cone or cylinder",
                body.id, body.shape
            ));
        }
        if body.a.is_some() {
            return Err(format!(
                "knurl wizard: face {} does not go all the way round",
                body.id
            ));
        }
        let mut notes = Vec::new();
        // body cone as a line r(x) through its back (larger radius at lower X here) and front
        let (x0, x1) = (body.x[0], body.x[1]);
        let (r0, r1) = radius_at_ends(body, &regions);
        let front = regions
            .iter()
            .map(|r| r.x[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let r_at = |x: f64| r0 + (r1 - r0) * (x - x0) / (x1 - x0);
        // the knurl runs over the body cone extended to the front face (a chamfer there is
        // cut afterwards)
        let body_back = [snap(x0), snap(r0)];
        let body_front = [snap(front), snap(r_at(front))];
        if (front - x1).abs() > 1e-9 {
            notes.push(format!(
                "knurl body extended from X{:.3} to the front face at X{:.3} (r {:.3})",
                x1, front, body_front[1]
            ));
        }
        let setup = p
            .setups
            .iter_mut()
            .find(|s| s.id == self.setup)
            .ok_or(format!("knurl wizard: no setup {:?}", self.setup))?;
        let mut next = setup.operations.len() + 1;
        let mut new_id = || loop {
            let id = format!("op{next}");
            next += 1;
            if !setup_has(&setup.operations, &id) {
                return id;
            }
        };
        let mut ops = Vec::new();
        let mut turn_ids = Vec::new();
        if self.turn {
            let id = new_id();
            turn_ids.push(id.clone());
            ops.push(ProjectOp {
                id,
                name: "Turn the profile".into(),
                color: None,
                enabled: true,
                geometry: vec![],
                picks: None,
                error: None,
                op: Operation::RotaryTurning(RotaryTurning {
                    a_range: [0.0, 360.0],
                    leave_radial: 0.0,
                    leave_axial: 0.0,
                    tool: self.flat_tool,
                    rough_depth: self.rough_depth,
                    rough_step: self.rough_step,
                    rough_feed: self.rough_feed,
                    finish_allowance: self.finish_allowance,
                    finish_step: self.finish_step,
                    finish_feed: self.finish_feed,
                    plunge_feed: self.plunge_feed,
                    ramp_angle: crate::job::default_ramp_angle(),
                    smoothing: Some(0.0),
                    x_range: None,
                    segment_deg: 6.0,
                    grid: 0.02,
                    footprint_step: 0.01,
                }),
            });
        }
        let mut knurl_ids = Vec::new();
        let id = new_id();
        knurl_ids.push(id.clone());
        ops.push(ProjectOp {
            id,
            name: "Diamond knurl".into(),
            color: None,
            enabled: true,
            geometry: vec![],
            picks: None,
            error: None,
            op: Operation::HelicalKnurl(HelicalKnurl {
                a_range: [0.0, 360.0],
                leave_radial: 0.0,
                tool: self.vbit_tool,
                body_back,
                body_front,
                count: self.count,
                helix_angle: self.helix_angle,
                pattern: self.pattern.clone(),
                fill: self.fill,
                passes: self.passes.clone(),
                families: vec![1, -1],
                runout: 0.6,
                samples: 120,
                approach_clearance: 0.5,
                feed: self.knurl_feed,
                plunge_feed: self.plunge_feed,
                ramp_angle: crate::job::default_ramp_angle(),
                smoothing: Some(0.0),
            }),
        });
        if self.chamfer {
            // the front edge: outer corner of the front face
            let face = regions
                .iter()
                .filter(|r| r.shape == "plane" && (r.x[0] - front).abs() < 1e-9)
                .max_by(|a, b| a.area.total_cmp(&b.area))
                .ok_or("knurl wizard: no front face to chamfer")?;
            let id = new_id();
            knurl_ids.push(id.clone());
            ops.push(ProjectOp {
                id,
                name: "Front chamfer (V-bit flank)".into(),
                color: None,
                enabled: true,
                geometry: vec![],
                picks: None,
                error: None,
                op: Operation::FlankChamfer(FlankChamfer {
                    a_range: [0.0, 360.0],
                    leave_radial: 0.0,
                    tool: self.vbit_tool,
                    edge: [snap(front), snap(face.r[1])],
                    tip_offset: self.chamfer_tip_offset,
                    passes: self.chamfer_passes.clone(),
                    revolutions: 2.0,
                    segment_deg: 6.0,
                    feed: self.knurl_feed,
                    plunge_feed: self.plunge_feed,
                    ramp_angle: crate::job::default_ramp_angle(),
                    smoothing: Some(0.0),
                }),
            });
        }
        let mut outputs = Vec::new();
        if !turn_ids.is_empty() {
            outputs.push(Output {
                name: self.turn_output.clone(),
                title: "Knob radial profile - rough + finish".into(),
                notes: vec![],
                reset_a: false,
                operations: turn_ids,
            });
        }
        outputs.push(Output {
            name: self.knurl_output.clone(),
            title: "Knob diamond knurl".into(),
            notes: vec![
                "Pattern is rotationally symmetric: A start position does not matter".into(),
            ],
            reset_a: true,
            operations: knurl_ids,
        });
        let res = WizardResult {
            operations: ops.iter().map(|o| o.id.clone()).collect(),
            outputs: outputs.iter().map(|o| o.name.clone()).collect(),
            notes,
        };
        setup.operations.extend(ops);
        setup.outputs.extend(outputs);
        p.validate()?;
        Ok(res)
    }
}

fn setup_has(ops: &[ProjectOp], id: &str) -> bool {
    ops.iter().any(|o| o.id == id)
}

/// Radii at the body face's two ends. A cone's radius changes monotonically along X; which end
/// is larger comes from the neighbouring faces (the face that meets it at that X).
pub(crate) fn radius_at_ends(body: &FaceRegion, regions: &[FaceRegion]) -> (f64, f64) {
    if body.shape == "cylinder" {
        return (body.r[0], body.r[1]);
    }
    // the shoulder plane at the back edge reaches the body's larger radius if the body
    // shrinks toward +X (as on the knob)
    let back_shoulder = regions.iter().find(|r| {
        r.shape == "plane" && (r.x[0] - body.x[0]).abs() < 1e-6 && (r.r[1] - body.r[1]).abs() < 1e-6
    });
    if back_shoulder.is_some() {
        (body.r[1], body.r[0])
    } else {
        (body.r[0], body.r[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOB: &str = include_str!("../../../examples/knob/knob.job.json");

    #[test]
    fn knurl_wizard_rebuilds_the_knob_program_byte_for_byte() {
        // the knob project without its operations: models, tools, one setup
        let (mut p, _) = Project::from_json_any(KNOB).unwrap();
        let reference = p.clone();
        p.setups[0].operations.clear();
        p.setups[0].outputs.clear();
        let res = KnurlWizard::default().run(&mut p, &|_| None).unwrap();
        assert_eq!(res.operations, vec!["op1", "op2", "op3"]);
        assert!(res.notes[0].contains("extended"), "{:?}", res.notes);
        // same operations as the hand-written job (names aside)
        let strip = |p: &Project| {
            p.setups[0]
                .operations
                .iter()
                .map(|o| o.op.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(strip(&p), strip(&reference));
        assert_eq!(p.setups[0].outputs, reference.setups[0].outputs);
        // and the posted G-code is the cut G-code
        let job = p.setup_job(&p.setups[0], &[]).unwrap();
        let m = crate::Machine::makera_z1();
        for tp in crate::plan(&job).unwrap() {
            let golden = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("../../tests/golden/{}.nc", tp.name)),
            )
            .unwrap()
            .replace("\r\n", "\n");
            assert!(crate::post(&tp, &m) == golden, "{} differs", tp.name);
        }
    }

    #[test]
    fn knurl_wizard_options_and_errors() {
        let (mut p, _) = Project::from_json_any(KNOB).unwrap();
        p.setups[0].operations.clear();
        p.setups[0].outputs.clear();
        let w = KnurlWizard {
            turn: false,
            chamfer: false,
            count: 24,
            ..KnurlWizard::default()
        };
        let res = w.run(&mut p, &|_| None).unwrap();
        assert_eq!(res.operations.len(), 1);
        let Operation::HelicalKnurl(k) = &p.setups[0].operations[0].op else {
            panic!()
        };
        assert_eq!(k.count, 24);
        // running again adds more ops with fresh ids and needs fresh output names
        let again = KnurlWizard {
            turn: false,
            chamfer: false,
            ..KnurlWizard::default()
        }
        .run(&mut p, &|_| None);
        assert!(again.unwrap_err().contains("used twice"));
        let mut q = Project::from_json_any(KNOB).unwrap().0;
        let bad = KnurlWizard {
            body_face: Some("nope".into()),
            ..KnurlWizard::default()
        };
        assert!(bad.run(&mut q, &|_| None).unwrap_err().contains("no face"));
        let plane = q
            .model_regions("profile", &|_| None)
            .unwrap()
            .into_iter()
            .find(|r| r.shape == "plane")
            .unwrap();
        let bad = KnurlWizard {
            body_face: Some(plane.id),
            ..KnurlWizard::default()
        };
        assert!(bad
            .run(&mut q, &|_| None)
            .unwrap_err()
            .contains("not a cone"));
    }
}

/// (survey item 26) The tool-sequence wizard: which of `tools` to rough a setup's 3D roughing
/// (`op`, a `rough3d`) with, biggest first and each after it as rest roughing, so that the
/// whole takes least time and leaves no more than the smallest of them alone does. Every
/// sequence ending with the smallest tool is planned, timed and simulated (D'Souza 2006 chooses
/// over a graph of tool pairs; with a handful of tools every path can be tried whole, which
/// also counts what each rest pass inherits). The operation's stepover scales with each tool's
/// diameter; the rest of it is kept.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolSequence {
    pub setup: String,
    pub op: String,
    /// The tools to choose from (flat end mills).
    pub tools: Vec<u32>,
}

/// One sequence tried: its tools in order, the time (s) and the cells left more than 0.5 mm
/// over the part (the block simulated at 0.1 mm).
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceTried {
    pub tools: Vec<u32>,
    pub seconds: f64,
    pub over: usize,
}

/// The tool-sequence wizard (see [`ToolSequence`]): the project with the operation replaced by
/// the chosen sequence's operations (ids `<op>`, `<op>_2`, ...), and every sequence tried, the
/// chosen one first.
pub fn tool_sequence(
    project: &Project,
    libraries: &[crate::profiles::ToolLibrary],
    mesh: &crate::Mesh,
    w: &ToolSequence,
) -> Result<(Project, Vec<SequenceTried>), String> {
    let si = project
        .setups
        .iter()
        .position(|s| s.id == w.setup)
        .ok_or(format!("no setup {:?}", w.setup))?;
    let setup = &project.setups[si];
    let oi = setup
        .operations
        .iter()
        .position(|o| o.id == w.op)
        .ok_or(format!("no operation {:?}", w.op))?;
    let crate::job::Operation::Rough3d(base) = &setup.operations[oi].op else {
        return Err(format!("operation {:?} is not a 3D roughing", w.op));
    };
    let job = project.setup_job_with(setup, libraries, &|_| Some(mesh.clone()))?;
    let dia = |t: u32| -> Result<f64, String> {
        match job.tool(t).map(|x| x.shape) {
            Some(crate::job::ToolShape::Flat { diameter }) => Ok(diameter),
            Some(_) => Err(format!("T{t} is not a flat end mill")),
            None => Err(format!("no tool T{t}")),
        }
    };
    let mut tools = w.tools.clone();
    tools.dedup();
    if tools.is_empty() {
        return Err("no tools to choose from".into());
    }
    let mut sized = Vec::new();
    for &t in &tools {
        sized.push((dia(t)?, t));
    }
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    let base_d = dia(base.tool)?;
    let (smallest, bigger) = sized.split_last().expect("one at least");
    let machine = job
        .machine
        .as_deref()
        .and_then(crate::profiles::builtin_machine)
        .ok_or("the setup's machine is not a built-in one")?;
    // (with `seq`: the setup's operations, the one replaced)
    let with = |seq: &[(f64, u32)]| -> Project {
        let mut p = project.clone();
        let s = &mut p.setups[si];
        let old = s.operations[oi].clone();
        let ops: Vec<crate::project::ProjectOp> = seq
            .iter()
            .enumerate()
            .map(|(k, &(d, t))| {
                let mut o = old.clone();
                if k > 0 {
                    o.id = format!("{}_{}", old.id, k + 1);
                    o.name = format!("{} (rest, T{t})", old.name);
                }
                if let crate::job::Operation::Rough3d(r) = &mut o.op {
                    r.tool = t;
                    r.stepover = base.stepover * d / base_d;
                    r.rest = k > 0 || base.rest;
                }
                o
            })
            .collect();
        let ids: Vec<String> = ops.iter().map(|o| o.id.clone()).collect();
        s.operations.splice(oi..=oi, ops);
        for out in &mut s.outputs {
            if let Some(at) = out.operations.iter().position(|x| *x == old.id) {
                out.operations.splice(at..=at, ids.clone());
            }
        }
        p
    };
    let mut tried = Vec::new();
    for mask in 0..(1u32 << bigger.len()) {
        let mut seq: Vec<(f64, u32)> = bigger
            .iter()
            .enumerate()
            .filter(|(k, _)| mask & (1 << k) != 0)
            .map(|(_, &x)| x)
            .collect();
        seq.push(*smallest);
        let p = with(&seq);
        let job = p.setup_job_with(&p.setups[si], libraries, &|_| Some(mesh.clone()))?;
        let tps = crate::plan_with_mesh(&job, Some(mesh)).map_err(|e| e.to_string())?;
        let seconds: f64 = tps
            .iter()
            .map(|tp| {
                crate::estimate::estimate_toolpath(tp, &machine)
                    .estimate
                    .total_s
            })
            .sum();
        let res = crate::simulate_block_job(&job, &tps, Some(mesh), 0.1, 0.02)
            .map_err(|e| e.to_string())?;
        let over = res
            .part
            .iter()
            .enumerate()
            .filter(|(k, z)| z.is_some_and(|z| res.stock.z[*k] - z > 0.5))
            .count();
        tried.push((
            seq.clone(),
            SequenceTried {
                tools: seq.iter().map(|x| x.1).collect(),
                seconds,
                over,
            },
        ));
    }
    // (no more left than the smallest alone, give or take 2 % and a few cells)
    let alone = tried[0].1.over;
    let ok = |t: &SequenceTried| t.over as f64 <= alone as f64 * 1.02 + 50.0;
    let best = (0..tried.len())
        .filter(|&k| ok(&tried[k].1))
        .min_by(|&a, &b| tried[a].1.seconds.total_cmp(&tried[b].1.seconds))
        .unwrap_or(0);
    let chosen = with(&tried[best].0);
    let mut list: Vec<SequenceTried> = vec![tried[best].1.clone()];
    list.extend(
        tried
            .into_iter()
            .enumerate()
            .filter(|(k, _)| *k != best)
            .map(|(_, t)| t.1),
    );
    Ok((chosen, list))
}
