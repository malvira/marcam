//! A SolidCraft design at its saved values, from the model SolidCraft saved with it
//! (`cache/model.json` and `cache/bodies.bin`, docs/design-container.md in SolidCraft): the final
//! state's bodies decoded from SolidCraft's native B-rep encoding and meshed by the kernel the STEP
//! import already holds, each face named as SolidCraft named it. No feature engine: it cannot
//! change a value. Evaluation (feature/solidcraft-slim).
use marcam::Mesh;
use serde_json::Value;

/// A design's saved model, meshed.
#[derive(Debug, Clone)]
pub struct CachedPart {
    pub mesh: Mesh,
    /// B-rep faces (numbered 1..=faces in `mesh.faces`).
    pub faces: usize,
    /// Each face's persistent name, `<body>/<name>`, face 1 first.
    pub face_names: Vec<String>,
}

/// A design (`.sc`, a container) at its saved values. An error when it has no saved model, or
/// one that is not of this document (`cache/model.json`'s digests of `document.json` and
/// `cache/bodies.bin`), so a design changed since it was saved is never shown as it was.
pub fn read_design(sc: &[u8], chord: f64) -> Result<CachedPart, String> {
    use sha2::{Digest, Sha256};
    if !marcam::archive::is_zip(sc) {
        return Err("not a SolidCraft design container".into());
    }
    let list = marcam::archive::entries(sc)?;
    let part = |name: &str| marcam::archive::read(sc, name, &list);
    let (document, model, bodies) = match (
        part("document.json"),
        part("cache/model.json"),
        part("cache/bodies.bin"),
    ) {
        (Ok(d), Ok(m), Ok(b)) => (d, m, b),
        _ => return Err("the design has no saved model".into()),
    };
    let m: Value = serde_json::from_slice(&model).map_err(|e| format!("model cache: {e}"))?;
    let hex = |b: &[u8]| {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>()
    };
    let is = |key: &str, v: String| m.get(key).and_then(Value::as_str) == Some(v.as_str());
    if !is("document", hex(&document)) || !is("payload", hex(&bodies)) {
        return Err("the design's saved model is not of this document".into());
    }
    read(&model, &bodies, chord)
}

fn idx(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| n as usize)
}

/// The saved model's final bodies, meshed within `chord` mm. `model` is `cache/model.json`,
/// `bodies` is `cache/bodies.bin`, both as the design holds them.
pub fn read(model: &[u8], bodies: &[u8], chord: f64) -> Result<CachedPart, String> {
    let m: Value = serde_json::from_slice(model).map_err(|e| format!("model cache: {e}"))?;
    if m.get("format").and_then(Value::as_str) != Some("solidcraft-model-cache/10") {
        return Err("model cache: not format solidcraft-model-cache/10".into());
    }
    let bad = |what: &str| format!("model cache: no {what}");
    let slices = m
        .get("slices")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("slices"))?;
    let stored = m
        .get("bodies")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("bodies"))?;
    let model = m.get("model").ok_or_else(|| bad("model"))?;
    let model_bodies = model
        .get("model_bodies")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("model bodies"))?;
    let names = model
        .get("names")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("names"))?;
    let last = model
        .get("states")
        .and_then(Value::as_array)
        .and_then(|s| s.last())
        .ok_or_else(|| bad("states"))?;
    let finals = last
        .get("bodies")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("final bodies"))?;
    let chord = if chord.is_finite() && chord > 0.0 {
        chord
    } else {
        crate::DEFAULT_CHORD
    };
    // the mesh SolidCraft exports (and the full module meshes) at this chord
    let spec = solidcraft_kernel::MeshSpec::chord(chord);
    let mut mesh = Mesh::default();
    let mut face_names = Vec::new();
    let mut next_face = 0u32;
    for f in finals {
        let mb = f
            .get(0)
            .and_then(idx)
            .and_then(|i| model_bodies.get(i))
            .ok_or_else(|| bad("model body"))?;
        let name = mb.get("name").and_then(Value::as_str).unwrap_or("Body");
        let slice = mb
            .get("body")
            .and_then(idx)
            .and_then(|b| stored.get(b))
            .and_then(|s| s.get(0))
            .and_then(idx)
            .and_then(|s| slices.get(s))
            .ok_or_else(|| bad("body slice"))?;
        // a slice is [offset, length]
        let (a, n) = (
            slice.get(0).and_then(idx).unwrap_or(0),
            slice.get(1).and_then(idx).unwrap_or(0),
        );
        let bytes = bodies
            .get(a..a.saturating_add(n))
            .ok_or_else(|| bad("body bytes"))?;
        if bytes.starts_with(b"SCMESH01") {
            return Err(format!("model cache: {name} is a mesh body, not read here"));
        }
        let body = solidcraft_kernel::decode_native_body(bytes)
            .map_err(|e| format!("model cache: {name}: {e}"))?;
        let (m, _) = body
            .export_mesh(&spec)
            .map_err(|e| format!("model cache: {name}: {e}"))?;
        let base = next_face;
        for (t, fi) in m.triangles.iter().zip(&m.tri_face) {
            mesh.triangles.push(t.map(|i| {
                let v = m.positions[i as usize];
                [v.x, v.y, v.z]
            }));
            mesh.faces.push(base + fi + 1);
        }
        let n = m.tri_face.iter().copied().max().map_or(0, |f| f + 1);
        next_face = base + n;
        let fnames = mb
            .get("names")
            .and_then(idx)
            .and_then(|i| names.get(i))
            .and_then(|n| n.get("faces"))
            .and_then(Value::as_array);
        for k in 0..n as usize {
            let fname = fnames
                .and_then(|a| a.get(k))
                .and_then(Value::as_str)
                .unwrap_or("");
            face_names.push(format!("{name}/{fname}"));
        }
    }
    Ok(CachedPart {
        faces: next_face as usize,
        face_names,
        mesh,
    })
}
