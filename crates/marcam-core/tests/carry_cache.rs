//! The stock carried from the setup before, that setup planned with a plan cache
//! (`carry_stock_cached`): the same stock as planned from scratch, and an edit to the setup
//! before plans only the operation it changed.

use marcam::{Job, PlanCache};
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The two-setup knob, its turning setup with a second turning after the first (`step`: that
/// one's finishing step).
fn project(step: f64) -> String {
    let text =
        std::fs::read_to_string(root().join("examples/knob/knob_two_setups.marcam.toml")).unwrap();
    let mut v: Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    let s1 = &mut v["setups"][0];
    let mut again = s1["operations"][0].clone();
    again["id"] = json!("op1b");
    again["finish_step"] = json!(step);
    s1["operations"].as_array_mut().unwrap().push(again);
    s1["outputs"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!("op1b"));
    v.to_string()
}

fn jobs(text: &str) -> Vec<(String, Job)> {
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(text, &libs, &|_| None).unwrap()
}

/// The carried stock's key, worked out on a thread of its own (nothing remembered from before).
fn fresh(text: &str) -> u64 {
    let text = text.to_string();
    std::thread::spawn(move || {
        let mut js = jobs(&text);
        marcam::carry::carry_stock(&mut js, &|_| None, None).unwrap();
        js[1].1.carried.as_ref().unwrap().key()
    })
    .join()
    .unwrap()
}

#[test]
fn the_setup_before_planned_with_the_cache_leaves_the_same_stock() {
    let mut cache = PlanCache::new();
    for (step, planned) in [(0.4, 2), (0.3, 1), (0.25, 1)] {
        let text = project(step);
        let mut js = jobs(&text);
        cache.take_counts();
        marcam::carry::carry_stock_cached(&mut js, &|_| None, None, &mut cache).unwrap();
        let (reused, made) = cache.take_counts();
        assert_eq!(made, planned, "step {step}: planned");
        assert_eq!(reused, 2 - planned, "step {step}: reused");
        assert_eq!(
            js[1].1.carried.as_ref().unwrap().key(),
            fresh(&text),
            "step {step}: the stock carried"
        );
    }
}
