//! Replacing a model: the operations' picks found again on the new part.
//!
//! An operation keeps what was picked for it as signatures: the feature's kind and the
//! numbers that say what it is (a hole's centre, diameter and depth; a flat face's height,
//! area and outline box; ...), not the mesh's triangles or face numbers. When the model is
//! replaced (a new STL or STEP for the same model entry, its placement kept), each signature
//! is looked for among the new part's features, within tolerances. Found: the operation is
//! derived again from it (its points, outline, depth, faces). Not found, or more than one
//! match: the operation is put in error, naming what is missing; it stays in the project and
//! is left out of planning until it is picked again or changed.

use crate::pickables::{self, ApplyContext, Pickable};
use serde_json::{json, Map, Value};

/// A feature's signature: its kind, its label (for messages) and its data summarised (point
/// lists become their bounding box, nested lists their count).
pub fn signature(p: &Pickable) -> Value {
    json!({"kind": p.kind, "label": p.label, "data": summarize(&p.data)})
}

fn summarize(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                // (what lights up: the mesh's triangles)
                .filter(|(k, _)| *k != "lit")
                .filter_map(|(k, v)| summary_of(v).map(|s| (k.clone(), s)))
                .collect(),
        ),
        _ => Value::Null,
    }
}

/// A value as it is compared: numbers, booleans, strings and short number lists as they are;
/// a list of points as its box; a list of point lists as its count; lists of flags dropped.
fn summary_of(v: &Value) -> Option<Value> {
    match v {
        Value::Number(_) | Value::Bool(_) | Value::String(_) => Some(v.clone()),
        Value::Array(a) if a.iter().all(Value::is_number) => Some(v.clone()),
        Value::Array(a)
            if a.iter().all(|p| {
                p.as_array()
                    .is_some_and(|q| q.iter().all(Value::is_number) && q.len() >= 2)
            }) =>
        {
            let dims = a
                .iter()
                .map(|p| p.as_array().map_or(0, Vec::len))
                .min()
                .unwrap_or(0)
                .min(3);
            let (mut lo, mut hi) = (vec![f64::INFINITY; dims], vec![f64::NEG_INFINITY; dims]);
            for p in a {
                for (k, c) in p.as_array().unwrap().iter().take(dims).enumerate() {
                    let c = c.as_f64().unwrap_or(0.0);
                    lo[k] = lo[k].min(c);
                    hi[k] = hi[k].max(c);
                }
            }
            Some(json!({"box": lo.into_iter().chain(hi).map(r4).collect::<Vec<_>>()}))
        }
        Value::Array(a) if a.iter().all(Value::is_array) => Some(json!({"count": a.len()})),
        _ => None,
    }
}

fn r4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

/// How far two numbers may differ and still be the same feature: 0.05 mm, or 1 % of the
/// size (an area, a length), whichever is larger.
fn tol(a: f64) -> f64 {
    (0.01 * a.abs()).max(0.05)
}

/// How far `got` is from `want` (0: the same; None: not the same feature).
fn distance(want: &Value, got: &Value) -> Option<f64> {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64()?, b.as_f64()?);
            let t = tol(a);
            ((a - b).abs() <= t).then(|| (a - b).abs() / t)
        }
        (Value::Bool(a), Value::Bool(b)) => (a == b).then_some(0.0),
        (Value::String(a), Value::String(b)) => (a == b).then_some(0.0),
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return None;
            }
            a.iter().zip(b).map(|(x, y)| distance(x, y)).sum()
        }
        (Value::Object(a), Value::Object(b)) => {
            let mut d = 0.0;
            for (k, x) in a {
                d += distance(x, b.get(k)?)?;
            }
            Some(d)
        }
        _ => None,
    }
}

/// The feature of `list` a signature names: the only one within the tolerances, or the
/// nearest when it is clearly nearer than any other. Err: a sentence saying why not.
pub fn find<'a>(sig: &Value, list: &'a [Pickable]) -> Result<&'a Pickable, String> {
    let kind = sig["kind"].as_str().unwrap_or("");
    let label = sig["label"].as_str().unwrap_or(kind);
    let mut hits: Vec<(f64, &Pickable)> = list
        .iter()
        .filter(|p| p.kind == kind)
        // (a pocket picked by its rim is not one from a flat floor, whatever their sizes)
        .filter(|p| kind != "pocket" || sig["data"]["floor_kind"] == p.data["floor_kind"])
        .filter_map(|p| distance(&sig["data"], &summarize(&p.data)).map(|d| (d, p)))
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    match hits.as_slice() {
        [] => Err(format!("{label}: not on the new model")),
        [(_, p)] => Ok(p),
        [(d0, p), (d1, _), ..] if *d1 > 4.0 * d0 + 0.5 => Ok(p),
        _ => Err(format!(
            "{label}: {} features on the new model match it: pick it again",
            hits.len()
        )),
    }
}

/// The operation types whose picks are faces they are bounded by (not fields filled from
/// the features).
const FACE_TYPES: [&str; 7] = [
    "raster3d",
    "adaptive_finish",
    "rough3d",
    "waterline",
    "rotary_parallel",
    "rotary_adaptive_finish",
    "rotary_flowline",
];

/// The names a model's faces have in the CAD design it was built from (a SolidCraft part):
/// face `n` (region "s`n`") is `names[n - 1]`; `inferred[n - 1]` when that name was worked out
/// from the geometry rather than followed through the design's history.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FaceNames {
    #[serde(default, alias = "face_names")]
    pub names: Vec<String>,
    #[serde(default)]
    pub inferred: Vec<bool>,
}

impl FaceNames {
    /// The face id ("s`n`") a name is on now.
    fn id_of(&self, name: &str) -> Option<String> {
        self.names
            .iter()
            .position(|n| n == name)
            .map(|i| format!("s{}", i + 1))
    }
    /// The name of face id "s`n`".
    fn name_of(&self, id: &str) -> Option<&str> {
        let n: usize = id.strip_prefix('s')?.parse().ok()?;
        self.names
            .get(n.checked_sub(1)?)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }
    fn inferred(&self, name: &str) -> bool {
        self.names
            .iter()
            .position(|n| n == name)
            .is_some_and(|i| self.inferred.get(i).copied().unwrap_or(false))
    }
    /// The names of a feature's faces, when every one has a name.
    pub fn names_of(&self, p: &Pickable) -> Option<Vec<String>> {
        let ids = p.bounds();
        if ids.is_empty() {
            return None;
        }
        ids.iter()
            .map(|id| self.name_of(id).map(str::to_string))
            .collect()
    }
}

/// The feature of `list` a signature's face names (`names`, kept beside its numbers for a part
/// built from a CAD design) are on now: the one of its kind made of exactly those faces. None
/// when a name is gone (a feature suppressed, a face split) or no one feature is made of them.
/// A name worked out from the geometry only (`inferred`) must agree with the geometric find:
/// when that finds another feature, the geometry wins.
pub fn find_by_name<'a>(
    sig: &Value,
    list: &'a [Pickable],
    names: &FaceNames,
) -> Option<&'a Pickable> {
    let want: Vec<&str> = sig["names"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if want.is_empty() {
        return None;
    }
    let mut ids: Vec<String> = want.iter().map(|n| names.id_of(n)).collect::<Option<_>>()?;
    ids.sort();
    let kind = sig["kind"].as_str().unwrap_or("");
    let hits: Vec<&Pickable> = list
        .iter()
        .filter(|p| p.kind == kind)
        .filter(|p| {
            let mut b = p.bounds();
            b.sort();
            b == ids
        })
        .collect();
    let [hit] = hits.as_slice() else {
        return None;
    };
    if want.iter().any(|n| names.inferred(n)) {
        if let Ok(g) = find(sig, list) {
            return Some(g);
        }
    }
    Some(hit)
}

/// What happened to one operation.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct OpReport {
    pub setup: String,
    pub op: String,
    /// Its picks were all found again (or it had none).
    pub ok: bool,
    /// How many picks it had.
    pub picks: usize,
    /// Why not, when not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Picks kept with their faces' names that were found again by their shape instead (a
    /// name gone), by label.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_shape: Vec<String>,
    /// The feature its picks came from (survey item 44: found once for all its operations).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<String>,
}

/// Find every operation's picks again on the project's models as they are now (after a model
/// was replaced): found, the operation is derived again from the features and any error is
/// cleared; not found, it is put in error. `mesh_of` reads a mesh model's file. Returns the
/// project (JSON, every other field as it was) and a report per operation with picks.
pub fn resolve(
    project: &Value,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
) -> Result<(Value, Vec<OpReport>), String> {
    resolve_named(project, mesh_of, tool_diameter, None)
}

/// [`resolve`], with the face names (`names`: a model file and its faces' names) of a part built
/// from a CAD design: a pick that kept its faces' names is found by them first (a pocket made
/// deeper stays picked, whatever its numbers), by its numbers when a name is gone (and the report
/// says which, `by_shape`); the picks found keep their faces' names as they are now.
pub fn resolve_named(
    project: &Value,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
    names: Option<(&str, &FaceNames)>,
) -> Result<(Value, Vec<OpReport>), String> {
    resolve_on(project, mesh_of, tool_diameter, names, None)
}

/// [`resolve_named`], on the setups whose part is read from `file` alone (None: all of them). The
/// other setups' parts are as they were, and so are their operations.
fn resolve_on(
    project: &Value,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
    names: Option<(&str, &FaceNames)>,
    file: Option<&str>,
) -> Result<(Value, Vec<OpReport>), String> {
    use crate::project::ModelKind;
    let (p, _) = crate::project::Project::from_json_any(&project.to_string())?;
    let on = |sid: &str| {
        file.is_none_or(|f| {
            setup_model(&p, sid).is_some_and(|id| {
                p.models
                    .iter()
                    .any(|m| m.id == id && matches!(&m.kind, ModelKind::Mesh(src) if src.file == f))
            })
        })
    };
    let mut out = project.clone();
    let mut report = Vec::new();
    // (survey item 44) the features, each found once: (id, its picks or why not)
    let mut feats: Vec<(String, Result<Vec<Pickable>, String>)> = Vec::new();
    for f in p.features.iter().filter(|f| on(&f.setup)) {
        let found = (|| {
            let (_, part, frame) =
                pickables::setup_part(&p, Some(&f.setup), None, f.index_a, mesh_of)?;
            let list = pickables::pickables(&part, frame);
            let hits: Vec<Result<&Pickable, String>> =
                f.signatures.iter().map(|g| find(g, &list)).collect();
            let missing: Vec<String> = hits
                .iter()
                .filter_map(|r| r.as_ref().err().cloned())
                .collect();
            if missing.is_empty() {
                Ok(hits.into_iter().map(|h| h.unwrap().clone()).collect())
            } else {
                Err(missing.join("; "))
            }
        })();
        feats.push((f.id.clone(), found));
    }
    if let Some(list) = out.get_mut("features").and_then(Value::as_array_mut) {
        for f in list.iter_mut() {
            let id = f["id"].as_str().unwrap_or("").to_string();
            let o = f.as_object_mut().ok_or("a feature is not a table")?;
            match feats.iter().find(|x| x.0 == id).map(|x| &x.1) {
                Some(Ok(found)) => {
                    o.remove("error");
                    o.insert(
                        "signatures".into(),
                        Value::Array(found.iter().map(|x| x.signature.clone()).collect()),
                    );
                }
                Some(Err(e)) => {
                    o.insert("error".into(), json!(e));
                }
                None => {}
            }
        }
    }
    let setups = out["setups"]
        .as_array_mut()
        .ok_or("the project has no setups")?;
    for s in setups.iter_mut() {
        let sid = s["id"].as_str().unwrap_or("").to_string();
        if !on(&sid) {
            continue;
        }
        let Some(ops) = s["operations"].as_array_mut() else {
            continue;
        };
        // the part's features per index angle (indexed setups turn the part)
        let mut cache: Vec<(f64, String, Vec<Pickable>)> = Vec::new();
        for op in ops.iter_mut() {
            if let Some(fid) = op["feature"].as_str().map(str::to_string) {
                // (another setup's feature, whose part is as it was)
                if p.features.iter().any(|f| f.id == fid && !on(&f.setup)) {
                    continue;
                }
                // its picks the feature's, found once above
                let id = op["id"].as_str().unwrap_or("").to_string();
                let ty = op["type"].as_str().unwrap_or("").to_string();
                let model = setup_model(&p, &sid).unwrap_or_default();
                let o = op.as_object_mut().unwrap();
                let found = feats
                    .iter()
                    .find(|x| x.0 == fid)
                    .map(|x| x.1.clone())
                    .unwrap_or_else(|| Err("not in the project".into()));
                let mut r = match found {
                    Ok(list) => {
                        let picks: Vec<&Pickable> = list.iter().collect();
                        // (the operation's own choices kept: a spot drill's depth is not the
                        // hole's)
                        let own: Vec<(&str, Value)> = OWN_FIELDS
                            .iter()
                            .filter_map(|k| o.get(*k).map(|v| (*k, v.clone())))
                            .collect();
                        let r = take(
                            o,
                            &sid,
                            &id,
                            &ty,
                            &picks,
                            &model,
                            &p,
                            None,
                            list.len(),
                            tool_diameter,
                        );
                        if r.ok {
                            for (k, v) in own {
                                o.insert(k.to_string(), v);
                            }
                        }
                        r
                    }
                    Err(e) => {
                        let e = format!("feature {fid}: {e}");
                        o.insert("error".into(), json!(e));
                        OpReport {
                            setup: sid.clone(),
                            op: id,
                            ok: false,
                            picks: 0,
                            error: Some(e),
                            by_shape: Vec::new(),
                            feature: None,
                        }
                    }
                };
                r.feature = Some(fid);
                report.push(r);
                continue;
            }
            let sigs: Vec<Value> = op["picks"].as_array().cloned().unwrap_or_default();
            if sigs.is_empty() {
                continue;
            }
            let id = op["id"].as_str().unwrap_or("").to_string();
            let ty = op["type"].as_str().unwrap_or("").to_string();
            let index_a = op["index_a"].as_f64().unwrap_or(0.0);
            if !cache.iter().any(|c| c.0 == index_a) {
                let (_, part, frame) =
                    pickables::setup_part(&p, Some(&sid), None, index_a, mesh_of)?;
                let model = setup_model(&p, &sid).unwrap_or_default();
                cache.push((index_a, model, pickables::pickables(&part, frame)));
            }
            let (_, model, list) = cache.iter().find(|c| c.0 == index_a).unwrap();
            // (the model's faces' names, when its file is the one named)
            let named = names.and_then(|(file, n)| {
                let m = p.models.iter().find(|m| &m.id == model)?;
                match &m.kind {
                    crate::project::ModelKind::Mesh(src) if src.file == file => Some(n),
                    _ => None,
                }
            });
            let mut by_shape = Vec::new();
            let found: Vec<Result<&Pickable, String>> = sigs
                .iter()
                .map(|g| {
                    if let Some(n) = named {
                        if let Some(hit) = find_by_name(g, list, n) {
                            return Ok(hit);
                        }
                        if g["names"].as_array().is_some_and(|a| !a.is_empty()) {
                            by_shape.push(g["label"].as_str().unwrap_or("").to_string());
                        }
                    }
                    find(g, list)
                })
                .collect();
            let missing: Vec<String> = found
                .iter()
                .filter_map(|r| r.as_ref().err().cloned())
                .collect();
            let o = op.as_object_mut().unwrap();
            if !missing.is_empty() {
                let e = missing.join("; ");
                o.insert("error".into(), json!(e));
                report.push(OpReport {
                    setup: sid.clone(),
                    op: id,
                    ok: false,
                    picks: sigs.len(),
                    error: Some(e),
                    by_shape,
                    feature: None,
                });
                continue;
            }
            let picks: Vec<&Pickable> = found.into_iter().map(Result::unwrap).collect();
            let mut r = take(
                o,
                &sid,
                &id,
                &ty,
                &picks,
                model,
                &p,
                None,
                sigs.len(),
                tool_diameter,
            );
            r.by_shape = by_shape;
            // (the picks found keep their faces' names as they are now)
            if let (true, Some(n)) = (r.ok, named) {
                if let Some(a) = o.get_mut("picks").and_then(Value::as_array_mut) {
                    for (sig, x) in a.iter_mut().zip(&picks) {
                        if let (Some(ns), Some(obj)) = (n.names_of(x), sig.as_object_mut()) {
                            obj.insert("names".into(), json!(ns));
                        }
                    }
                }
            }
            report.push(r);
        }
    }
    Ok((out, report))
}

/// An operation's picks found (`picks`): it derived again from them (bounded by their faces, or its
/// fields filled from them), its error cleared and its signatures the features' as they are now; or,
/// where that fails, put in error.
#[allow(clippy::too_many_arguments)]
fn take(
    o: &mut Map<String, Value>,
    sid: &str,
    id: &str,
    ty: &str,
    picks: &[&Pickable],
    model: &str,
    p: &crate::project::Project,
    before: Option<&crate::project::Project>,
    count: usize,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
) -> OpReport {
    let applied = if FACE_TYPES.contains(&ty) {
        // bounded by the features' faces (their ids on the model as it is)
        let mut ids: Vec<String> = Vec::new();
        for x in picks {
            for f in x.bounds() {
                if !ids.contains(&f) {
                    ids.push(f);
                }
            }
        }
        let mut geo: Vec<Value> = o
            .get("geometry")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|g| g["kind"] != "faces")
            .collect();
        geo.push(json!({"kind": "faces", "model": model, "ids": ids}));
        o.insert("geometry".into(), Value::Array(geo));
        if let Some(side) = picks.iter().find(|x| x.kind == "side_face") {
            o.insert("index_a".into(), side.data["index_a"].clone());
        }
        Ok(())
    } else {
        let cx = ApplyContext {
            stock_top: pickables::stock_top(p, sid),
            tool_diameter: o
                .get("tool")
                .and_then(Value::as_u64)
                .and_then(|n| tool_diameter(p, n as u32)),
            model: model.to_string(),
            op: Some(Value::Object(o.clone())),
        };
        // (what the picks gave when they were made, from their signatures: a field the person
        // has changed since is theirs, and stays)
        let was: Vec<Pickable> = o
            .get("picks")
            .and_then(Value::as_array)
            .map(|sigs| sigs.iter().map(as_picked).collect())
            .unwrap_or_default();
        // (in the setup as it was: a moved part's stock may have been resized)
        let cx_was = ApplyContext {
            stock_top: before.map_or(cx.stock_top, |b| pickables::stock_top(b, sid)),
            ..cx.clone()
        };
        let gave = (was.len() == picks.len())
            .then(|| pickables::apply(ty, &was.iter().collect::<Vec<_>>(), &cx_was).ok())
            .flatten()
            .map(|(m, _)| m);
        pickables::apply(ty, picks, &cx).map(|(params, _)| merge(o, params, gave.as_ref()))
    };
    let (ok, error) = match applied {
        Ok(()) => {
            o.remove("error");
            // the signatures of what was found: the model's numbers as they are now
            o.insert(
                "picks".into(),
                Value::Array(picks.iter().map(|x| x.signature.clone()).collect()),
            );
            (true, None)
        }
        Err(e) => {
            o.insert("error".into(), json!(e));
            (false, Some(e))
        }
    };
    OpReport {
        setup: sid.to_string(),
        op: id.to_string(),
        ok,
        picks: count,
        error,
        by_shape: Vec::new(),
        feature: None,
    }
}

/// The part moved or turned in its setups (`before` to `after`, the same file): every operation's
/// picks and picked faces found again where the part is now. A face's id says where it is (its
/// place and size), so it changes with the part; its triangles do not. Each pick is found among the
/// part's features as it was (by its signature), and then the feature made of the same faces among
/// them as it is now; the operation is derived again from those, as [`resolve`] does after a
/// replace. Faces picked without a signature go to the faces of the same triangles, and painted
/// ones (their triangles' numbers) stay as they are. Setups whose part did not move are left alone.
pub fn moved(
    before: &Value,
    after: &Value,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
) -> Result<(Value, Vec<OpReport>), String> {
    moved_given(before, after, &[], mesh_of, tool_diameter)
}

/// [`moved`], with setups given another part file (`given`, their ids; `before` has the new file
/// already): their picks are looked for on it also where it did not move, as they may not be there.
/// A setup whose part cannot be read stops nothing for the others: its operations stay as they are,
/// or, given, are put in error.
pub fn moved_given(
    before: &Value,
    after: &Value,
    given: &[&str],
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
) -> Result<(Value, Vec<OpReport>), String> {
    let (p0, _) = crate::project::Project::from_json_any(&before.to_string())?;
    let (p, _) = crate::project::Project::from_json_any(&after.to_string())?;
    let mut out = after.clone();
    let mut report = Vec::new();
    let setups = out["setups"]
        .as_array_mut()
        .ok_or("the project has no setups")?;
    for s in setups.iter_mut() {
        let sid = s["id"].as_str().unwrap_or("").to_string();
        if !p0.setups.iter().any(|x| x.id == sid) {
            continue;
        }
        let Some(ops) = s["operations"].as_array_mut() else {
            continue;
        };
        // (each index angle's part, as it was and as it is, its features and its faces' map)
        struct Part {
            index_a: f64,
            model: String,
            was: Vec<Pickable>,
            now: Vec<Pickable>,
            faces: std::collections::HashMap<String, String>,
            moved: bool,
        }
        let mut cache: Vec<Part> = Vec::new();
        for op in ops.iter_mut() {
            let sigs: Vec<Value> = op["picks"].as_array().cloned().unwrap_or_default();
            let faces_of = |g: &Value| g["kind"] == "faces";
            let picked_faces = op["geometry"]
                .as_array()
                .is_some_and(|g| g.iter().any(faces_of));
            if sigs.is_empty() && !picked_faces {
                continue;
            }
            let index_a = op["index_a"].as_f64().unwrap_or(0.0);
            if !cache.iter().any(|c| c.index_a == index_a) {
                let read = |q| pickables::setup_part(q, Some(&sid), None, index_a, mesh_of);
                let ((_, m0, f0), (_, m1, f1)) = match (read(&p0), read(&p)) {
                    (Ok(a), Ok(b)) => (a, b),
                    (Err(e), _) | (_, Err(e)) => {
                        let e = format!("its picks could not be looked for on the part: {e}");
                        if given.contains(&sid.as_str()) {
                            op["error"] = json!(e);
                        }
                        report.push(OpReport {
                            setup: sid.clone(),
                            op: op["id"].as_str().unwrap_or("").to_string(),
                            ok: false,
                            picks: sigs.len(),
                            error: Some(e),
                            by_shape: Vec::new(),
                            feature: None,
                        });
                        continue;
                    }
                };
                let turned = m0.triangles != m1.triangles;
                // (Mar: the finish test's picks to be made again after the stock was resized) the
                // stock changed, the part where it was: the same features, derived again (a depth
                // from the stock's top)
                let stock = |q: &crate::project::Project| {
                    q.setups
                        .iter()
                        .find(|x| x.id == sid)
                        .and_then(|x| serde_json::to_value(&x.stock).ok())
                };
                let moved = turned || given.contains(&sid.as_str()) || stock(&p0) != stock(&p);
                let mut faces = std::collections::HashMap::new();
                if !turned {
                    let (r0, _) = crate::geometry::face_regions(&m0, 30.0);
                    for r in r0 {
                        faces.insert(r.id.clone(), r.id);
                    }
                } else if m0.triangles.len() == m1.triangles.len() {
                    // (the same triangles, in the same order: a face is the one its triangles are in)
                    let (r0, of0) = crate::geometry::face_regions(&m0, 30.0);
                    let (r1, of1) = crate::geometry::face_regions(&m1, 30.0);
                    for (t, &k) in of0.iter().enumerate() {
                        if let (Some(a), Some(b)) = (r0.get(k), of1.get(t).and_then(|&j| r1.get(j)))
                        {
                            faces.entry(a.id.clone()).or_insert_with(|| b.id.clone());
                        }
                    }
                }
                let (was, now) = if moved && !sigs.is_empty() {
                    (pickables::pickables(&m0, f0), pickables::pickables(&m1, f1))
                } else {
                    (Vec::new(), Vec::new())
                };
                let model = setup_model(&p, &sid).unwrap_or_default();
                cache.push(Part {
                    index_a,
                    model,
                    was,
                    now,
                    faces,
                    moved,
                });
            }
            let part = cache.iter().find(|c| c.index_a == index_a).unwrap();
            if !part.moved {
                continue;
            }
            let id = op["id"].as_str().unwrap_or("").to_string();
            let ty = op["type"].as_str().unwrap_or("").to_string();
            let o = op.as_object_mut().unwrap();
            if sigs.is_empty() {
                // faces picked by their ids alone: those of the same triangles
                let mut lost = Vec::new();
                if let Some(geo) = o.get_mut("geometry").and_then(Value::as_array_mut) {
                    for g in geo.iter_mut().filter(|g| faces_of(g)) {
                        if let Some(ids) = g["ids"].as_array_mut() {
                            for v in ids.iter_mut() {
                                let Some(f) = v.as_str() else { continue };
                                if crate::surface::is_triangles(f) {
                                    continue;
                                }
                                match part.faces.get(f) {
                                    Some(n) => *v = json!(n),
                                    None => lost.push(f.to_string()),
                                }
                            }
                        }
                    }
                }
                if !lost.is_empty() {
                    report.push(OpReport {
                        setup: sid.clone(),
                        op: id,
                        ok: false,
                        picks: 0,
                        error: Some(format!("faces {lost:?}: not on the part where it is now")),
                        by_shape: Vec::new(),
                        feature: None,
                    });
                }
                continue;
            }
            // each pick: the feature it was, then the one of the same faces now
            let same = |was: &Pickable| -> Option<&Pickable> {
                let mut want: Vec<String> = was
                    .bounds()
                    .iter()
                    .map(|f| {
                        if crate::surface::is_triangles(f) {
                            Some(f.clone())
                        } else {
                            part.faces.get(f).cloned()
                        }
                    })
                    .collect::<Option<_>>()?;
                want.sort();
                part.now.iter().find(|q| {
                    let mut got = q.bounds();
                    got.sort();
                    q.kind == was.kind && got == want
                })
            };
            let found: Vec<Result<&Pickable, String>> = sigs
                .iter()
                .map(|g| {
                    let was = find(g, &part.was)?;
                    same(was).ok_or(format!(
                        "{}: not found where the part is now: pick it again",
                        was.label
                    ))
                })
                .collect();
            let missing: Vec<String> = found
                .iter()
                .filter_map(|r| r.as_ref().err().cloned())
                .collect();
            if !missing.is_empty() {
                let e = missing.join("; ");
                o.insert("error".into(), json!(e));
                report.push(OpReport {
                    setup: sid.clone(),
                    op: id,
                    ok: false,
                    picks: sigs.len(),
                    error: Some(e),
                    by_shape: Vec::new(),
                    feature: None,
                });
                continue;
            }
            let picks: Vec<&Pickable> = found.into_iter().map(Result::unwrap).collect();
            let r = take(
                o,
                &sid,
                &id,
                &ty,
                &picks,
                &part.model,
                &p,
                Some(&p0),
                sigs.len(),
                tool_diameter,
            );
            // (moved, the same faces: their names as they were)
            if r.ok {
                if let Some(a) = o.get_mut("picks").and_then(Value::as_array_mut) {
                    for (sig, was) in a.iter_mut().zip(&sigs) {
                        if let (Some(ns), Some(obj)) = (was.get("names"), sig.as_object_mut()) {
                            obj.insert("names".into(), ns.clone());
                        }
                    }
                }
            }
            report.push(r);
        }
    }
    // (survey item 44) each feature's signatures as its operations' picks are now
    refresh_features(&mut out);
    Ok((out, report))
}

/// The fields `params` the picks give now, set on the operation `o`; but a plain value (a number,
/// a flag, a word) the person changed from what the picks gave when they were made (`gave`) is
/// theirs and stays (a spot drill's typed depth of 1 mm, not the new hole's 10.5). The places,
/// outlines and regions always follow the part.
fn merge(
    o: &mut Map<String, Value>,
    params: Map<String, Value>,
    gave: Option<&Map<String, Value>>,
) {
    // a pocket's picked outline replaces its rectangle
    if params.contains_key("paths") && o.get("type").and_then(Value::as_str) == Some("pocket") {
        o.remove("rect");
    }
    for (k, v) in params {
        let plain = |v: &Value| v.is_number() || v.is_boolean() || v.is_string();
        let theirs = match (o.get(&k), gave.and_then(|g| g.get(&k))) {
            (Some(now), Some(was)) if plain(now) && plain(was) => !alike(now, was),
            _ => false,
        };
        if !theirs {
            o.insert(k, v);
        }
    }
}

/// Two plain values the same (numbers within the 0.1 µm the picks' numbers are rounded to, twice).
fn alike(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 2.5e-4,
        _ => a == b,
    }
}

/// A pick as it was when it was made: its signature as a feature (its numbers summarised as the
/// signature keeps them: a hole's centre, top, bottom and diameter are all there).
pub fn as_picked(sig: &Value) -> Pickable {
    Pickable {
        id: String::new(),
        kind: sig["kind"].as_str().unwrap_or("").to_string(),
        label: sig["label"].as_str().unwrap_or("").to_string(),
        faces: Vec::new(),
        similar: String::new(),
        data: sig["data"].clone(),
        signature: sig.clone(),
    }
}

/// The mesh model a setup's features come from (as `setup_part` chooses it).
fn setup_model(p: &crate::project::Project, setup: &str) -> Option<String> {
    use crate::project::ModelKind;
    let s = p.setups.iter().find(|s| s.id == setup)?;
    s.part
        .iter()
        .find(|id| {
            p.models
                .iter()
                .any(|m| &m.id == *id && matches!(m.kind, ModelKind::Mesh(_)))
        })
        .or(s.part.first())
        .cloned()
}

/// Replace a model's file (its placement, setups, tools and operations kept) and find the picks
/// of every operation again: the project with the model's `file` set to `file`, and the report.
/// `mesh_of` reads mesh files, the new one among them, each by its name.
pub fn replace_model(
    project: &Value,
    model: &str,
    file: &str,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
) -> Result<(Value, Vec<OpReport>), String> {
    replace_model_named(project, model, file, mesh_of, tool_diameter, None)
}

/// [`replace_model`] with the new part's faces' names (a part built from a CAD design): picks
/// that kept their faces' names are found by them first (see [`resolve_named`]).
pub fn replace_model_named(
    project: &Value,
    model: &str,
    file: &str,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
    names: Option<&FaceNames>,
) -> Result<(Value, Vec<OpReport>), String> {
    let p = with_file(project, model, file)?;
    resolve_named(&p, mesh_of, tool_diameter, names.map(|n| (file, n)))
}

/// [`replace_model_named`] for a caller with the new file alone (its bytes, given by `mesh_of` for
/// any name): the operations of the setups whose part is `file` now. The setups whose part is
/// another file stay as they are, their operations not in the report.
pub fn replace_model_alone(
    project: &Value,
    model: &str,
    file: &str,
    mesh_of: &dyn Fn(&crate::job::MeshSource) -> Result<crate::Mesh, String>,
    tool_diameter: &dyn Fn(&crate::project::Project, u32) -> Option<f64>,
    names: Option<&FaceNames>,
) -> Result<(Value, Vec<OpReport>), String> {
    let p = with_file(project, model, file)?;
    let names = names.map(|n| (file, n));
    resolve_on(&p, mesh_of, tool_diameter, names, Some(file))
}

/// The project with mesh model `model`'s file set to `file`.
fn with_file(project: &Value, model: &str, file: &str) -> Result<Value, String> {
    let mut p = project.clone();
    let m = p["models"]
        .as_array_mut()
        .and_then(|ms| ms.iter_mut().find(|m| m["id"] == model))
        .ok_or(format!("the project has no model {model:?}"))?;
    if m["kind"] != "mesh" {
        return Err(format!(
            "model {model:?} is not a mesh: only a mesh model can be replaced"
        ));
    }
    m["file"] = json!(file);
    // (the design the old part was built from, if any, is not the new one's: the caller says
    // which, if it is one)
    if let Some(o) = m.as_object_mut() {
        o.remove("solidcraft");
    }
    // a relief built from an image, replaced by a mesh: no image settings any more (another
    // image keeps them)
    let image = [".png", ".pgm"]
        .iter()
        .any(|e| file.to_ascii_lowercase().ends_with(e));
    if !image {
        if let Some(o) = m.as_object_mut() {
            o.remove("image");
        }
    }
    Ok(p)
}

/// A project's inline tool's diameter (library tools: unknown here).
pub fn inline_tool_diameter(p: &crate::project::Project, number: u32) -> Option<f64> {
    use crate::job::ToolShape;
    p.tools
        .iter()
        .find(|t| t.number() == number)
        .and_then(|t| match t {
            crate::project::ToolEntry::Inline(t) => Some(match t.shape {
                ToolShape::Flat { diameter }
                | ToolShape::Ball { diameter }
                | ToolShape::TaperedBall { diameter, .. } => diameter,
                ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(0.0),
            }),
            _ => None,
        })
}

/// The fields an operation on a feature keeps when it is derived again from the feature
/// (survey item 44): what the person chose for the operation, not where or how big the
/// feature is (a spot drill's depth, a peck, a chamfer's width).
const OWN_FIELDS: [&str; 7] = [
    "depth",
    "peck",
    "step_down",
    "stepover",
    "width",
    "leave_z",
    "leave_xy",
];

/// Each feature's signatures taken from the first operation that cuts it (their picks, as
/// [`moved`] left them).
fn refresh_features(out: &mut Value) {
    let mut now: Vec<(String, Value)> = Vec::new();
    for s in out["setups"].as_array().into_iter().flatten() {
        for op in s["operations"].as_array().into_iter().flatten() {
            if let (Some(f), Some(p)) = (op["feature"].as_str(), op.get("picks")) {
                if !now.iter().any(|x| x.0 == f) && op.get("error").is_none() {
                    now.push((f.to_string(), p.clone()));
                }
            }
        }
    }
    for f in out
        .get_mut("features")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let id = f["id"].as_str().unwrap_or("").to_string();
        if let Some((_, p)) = now.iter().find(|x| x.0 == id) {
            f["signatures"] = p.clone();
        }
    }
}
