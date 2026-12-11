//! Machining features (survey item 44, STEP-NC-style): what operations cut, named once in the
//! project ([`crate::project::Project::features`]), several operations sharing one (a spot
//! drill, a drill and a chamfer on the same holes), in the spirit of ISO 14649's workingsteps
//! (a feature, an operation, a tool). Not STEP-NC itself: no Part 21 files are read or written;
//! the process listing is JSON.
//!
//! An operation that cuts a feature names it (`feature`); its picks are the feature's, and
//! when the model is replaced the feature is found again once ([`crate::replace::resolve`])
//! and every operation on it derived again from what was found. Operations keep a copy of the
//! picks (the app reads them), rewritten from the feature. A project without features is
//! read, planned and saved exactly as before.

use serde_json::{json, Value};

/// Give operations that picked the same features one feature each: every operation with
/// picks and no feature, grouped by setup, index angle and picks (the same signatures, in any
/// order), gets a feature for its group (`f1`, `f2` ..., numbered after any already there),
/// named by the first pick's label. Returns the project and the new features' ids.
pub fn adopt(project: &Value) -> Result<(Value, Vec<String>), String> {
    let mut out = project.clone();
    let mut feats: Vec<Value> = out["features"].as_array().cloned().unwrap_or_default();
    let mut n = feats.len();
    let mut made = Vec::new();
    let setups = out["setups"]
        .as_array_mut()
        .ok_or("the project has no setups")?;
    for s in setups.iter_mut() {
        let sid = s["id"].as_str().unwrap_or("").to_string();
        for op in s["operations"].as_array_mut().into_iter().flatten() {
            if op.get("feature").is_some() {
                continue;
            }
            let Some(picks) = op["picks"].as_array().filter(|p| !p.is_empty()) else {
                continue;
            };
            let index_a = op["index_a"].as_f64().unwrap_or(0.0);
            let key = sorted(picks);
            let found = feats.iter().find(|f| {
                f["setup"] == sid.as_str()
                    && f["index_a"].as_f64().unwrap_or(0.0) == index_a
                    && f["signatures"].as_array().map(|g| sorted(g)) == Some(key.clone())
            });
            let id = match found {
                Some(f) => f["id"].as_str().unwrap_or("").to_string(),
                None => {
                    n += 1;
                    let mut id = format!("f{n}");
                    while feats.iter().any(|f| f["id"] == id.as_str()) {
                        n += 1;
                        id = format!("f{n}");
                    }
                    let kinds: Vec<&str> =
                        picks.iter().filter_map(|g| g["kind"].as_str()).collect();
                    let kind = if kinds.windows(2).all(|w| w[0] == w[1]) {
                        kinds.first().copied().unwrap_or("mixed")
                    } else {
                        "mixed"
                    };
                    let label = picks[0]["label"].as_str().unwrap_or(kind);
                    let name = if picks.len() > 1 {
                        format!("{label} (x{})", picks.len())
                    } else {
                        label.to_string()
                    };
                    let mut f = json!({"id": id, "name": name, "kind": kind, "setup": sid,
                        "signatures": picks});
                    if index_a != 0.0 {
                        f["index_a"] = json!(index_a);
                    }
                    feats.push(f);
                    made.push(id.clone());
                    id
                }
            };
            op["feature"] = json!(id);
        }
    }
    if !feats.is_empty() {
        out["features"] = Value::Array(feats);
    }
    Ok((out, made))
}

/// The signatures as sorted JSON text, for comparing pick lists in any order.
fn sorted(sigs: &[Value]) -> Vec<String> {
    let mut v: Vec<String> = sigs.iter().map(Value::to_string).collect();
    v.sort();
    v
}

/// Pick a feature again: its signatures `signatures` (what [`crate::replace::signature`] gives
/// for the pickables chosen), its error cleared. Then [`crate::replace::resolve`] derives every
/// operation on it again from them.
pub fn repick(project: &Value, id: &str, signatures: Vec<Value>) -> Result<Value, String> {
    let mut out = project.clone();
    let f = out
        .get_mut("features")
        .and_then(Value::as_array_mut)
        .and_then(|l| l.iter_mut().find(|f| f["id"] == id))
        .ok_or_else(|| format!("no feature {id}"))?;
    f["signatures"] = Value::Array(signatures);
    if let Some(o) = f.as_object_mut() {
        o.remove("error");
    }
    Ok(out)
}

/// The process listing, STEP-NC-style: each feature with the operations that cut it in order
/// (their setup, id, name, type and tool), and the operations that cut no feature.
/// `seconds` gives an operation's time where known (setup, op id).
pub fn listing(project: &Value, seconds: &dyn Fn(&str, &str) -> Option<f64>) -> Value {
    let mut steps: Vec<(Option<String>, Value)> = Vec::new();
    for s in project["setups"].as_array().into_iter().flatten() {
        let sid = s["id"].as_str().unwrap_or("");
        for op in s["operations"].as_array().into_iter().flatten() {
            let oid = op["id"].as_str().unwrap_or("");
            let mut w = json!({"setup": sid, "op": oid, "name": op["name"], "type": op["type"],
                "tool": op["tool"]});
            if let Some(t) = seconds(sid, oid) {
                w["seconds"] = json!((t * 10.0).round() / 10.0);
            }
            if let Some(e) = op.get("error") {
                w["error"] = e.clone();
            }
            steps.push((op["feature"].as_str().map(str::to_string), w));
        }
    }
    let features: Vec<Value> = project["features"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let id = f["id"].as_str().unwrap_or("");
            let ops: Vec<Value> = steps
                .iter()
                .filter(|(k, _)| k.as_deref() == Some(id))
                .map(|(_, w)| w.clone())
                .collect();
            let mut v = json!({"id": id, "name": f["name"], "kind": f["kind"], "setup": f["setup"],
                "count": f["signatures"].as_array().map_or(0, Vec::len), "workingsteps": ops});
            if let Some(e) = f.get("error") {
                v["error"] = e.clone();
            }
            v
        })
        .collect();
    let rest: Vec<Value> = steps
        .iter()
        .filter(|(k, _)| k.is_none())
        .map(|(_, w)| w.clone())
        .collect();
    json!({"features": features, "other_operations": rest})
}
