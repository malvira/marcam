#!/bin/sh
# STEP import and SolidCraft designs (SolidCraft's kernel and design crates, fetched by cargo from
# its GitHub repository at the pinned revision): lints, the engine tests (tests/solidcraft.rs: the
# designs in tests/fixtures/solidcraft), the CLI with its `step` feature, the browser's STEP and
# SolidCraft modules and the web app importing STEP files. scripts/check.sh runs this unless MARCAM_SKIP_STEP is
# set (CI runs it as a job of its own).
set -e
cd "$(dirname "$0")/.."
# (the time before each command, so that a log that ends in a cancelled job says which one it was in: the job went from 8 to 90 minutes
# on GitHub between 12-13 and 12-22: to about 20 when main's build cache was gone and each run built everything from nothing, then to 70
# and more with SolidCraft's design crates. chug has them built)
stamp() { echo "=== $(date -u +%H:%M:%S) $*"; }
stamp "cargo clippy -p marcam-step --all-targets -- -D warnings"
cargo clippy -p marcam-step --all-targets -- -D warnings
stamp "cargo clippy -p marcam-step --no-default-features --lib --target wasm32-unknown-unknown -- -D warnings"
cargo clippy -p marcam-step --no-default-features --lib --target wasm32-unknown-unknown -- -D warnings
stamp "cargo clippy -p marcam-step --no-default-features --features solidcraft --lib --target wasm32-unknown-unknown -- -D warnings"
cargo clippy -p marcam-step --no-default-features --features solidcraft --lib --target wasm32-unknown-unknown -- -D warnings
# (the crates from outside, SolidCraft's most of all, at opt-level 1 for these tests, marcam's own at 3 as ever: where nothing is built
# yet, as on GitHub, this build is most of the job; on 4 CPUs of chug, 2026-12-25: 616 s against 994 s, and the tests 29 s against 24)
stamp "cargo test -p marcam-step"
cargo test -p marcam-step --config 'profile.test.package."*".opt-level=1' --config 'profile.test.package."*".debug=false'

stamp "sh scripts/build-wasm.sh"
sh scripts/build-wasm.sh
stamp "sh scripts/build-step-wasm.sh"
sh scripts/build-step-wasm.sh
stamp "node web/tests/step.mjs"
node web/tests/step.mjs
# the SolidCraft parts, with the module just built (the browser shards of CI skip these: they run the build job's
# engine, without it; anywhere else a missing module fails them)
stamp "node web/tests/solidcraft.test.mjs"
node web/tests/solidcraft.test.mjs
stamp "node web/tests/usereye.mjs --only solidcraft"
node web/tests/usereye.mjs --only solidcraft
stamp done
echo "STEP CHECKS PASSED"
