//! The tests that listen to the engine's phase hook. The hook is set once for the whole process
//! and every plan and simulation in the process tells it, so these tests have a binary of their
//! own, with nothing else in it, and run one at a time ([`hooked`]). A test is `<file>::<test>`
//! (`cargo test -p marcam-core --test phase_hook`).

#[path = "../common/mod.rs"]
mod common;

mod plan_steps;
mod work_progress;

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn told(what: &str) {
    plan_steps::told(what);
    work_progress::told(what);
}

/// The phase hook set (to tell every test here), and the tests held apart: one at a time, for as
/// long as what this returns is kept.
fn hooked() -> std::sync::MutexGuard<'static, ()> {
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    marcam::set_phase_hook(told);
    one
}
