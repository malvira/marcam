#!/bin/sh
# Everything the project promises, in one go: format, lints, Rust tests, the WebAssembly
# package (tested under Node), the Python wheel (tested in a fresh venv) and the web app
# (headless Chrome/Edge; no network needed: three.js is in web/vendor/).
#
# Two suites. --fast: what merges are gated on, 10 minutes at most, serious breakage only: it
# builds, the engine's own tests and every golden G-code, gouges and collisions caught, the
# command line, the engine in WebAssembly, the app loads, plans, simulates, plays and saves
# G-code, and the core path as a person drives it. It stops at the first failure. Without it, the
# full suite: every check, run in the background (CI: nightly, and on a tag full-*). It runs all of them whatever fails, and lists the failures at the end
# (scripts/full-suite.mjs lists the last CI run's).
cd "$(dirname "$0")/.."
FAILED=""
UNMEASURED=""
# (Windows, nobody at the PC: EcoQoS put the fast gate at half speed, 764 s against 398 in the
# evening) the test processes out of power throttling while this runs, as pc-full.mjs does
# (scripts/win-full-speed.ps1); not when a watcher is already on (MARCAM_FULL_SPEED) or wanted off
# (MARCAM_FULL_THROTTLED). Started in a subshell: not a job of this shell, so `wait` does not wait for it
if [ -z "$MARCAM_FULL_SPEED$MARCAM_FULL_THROTTLED" ] && [ -r /proc/$$/winpid ] && command -v powershell >/dev/null 2>&1; then
  ( powershell -NoProfile -ExecutionPolicy Bypass -File "$(pwd -W)/scripts/win-full-speed.ps1" -RootPid "$(cat /proc/$$/winpid)" >/dev/null 2>&1 & )
  export MARCAM_FULL_SPEED=1
fi
# (Mar) each check's and each test's time: the node harnesses through web/tests/timings.mjs, the Rust
# tests through scripts/cargo-test-timed.mjs, each step's total in sections.jsonl; all under
# MARCAM_TIMINGS_DIR (default timings/ here), kept with CI's check-* artifacts and the PC's full runs
export MARCAM_TIMINGS_DIR="${MARCAM_TIMINGS_DIR:-$(pwd)/timings}"
mkdir -p "$MARCAM_TIMINGS_DIR"
here=$(pwd -W 2>/dev/null || pwd)
case "$here" in /*) timings_url="file://$here/web/tests/timings.mjs" ;; *) timings_url="file:///$here/web/tests/timings.mjs" ;; esac
export NODE_OPTIONS="${NODE_OPTIONS:+$NODE_OPTIONS }--import=$timings_url"
# MARCAM_PART: the full suite in parts, each a job of its own in CI (all in one ran into its 350
# minutes there): engine, e2e, usereye or stress. Every step is in one part ("all": in each); a
# part that is none of these is an error. Not set: everything.
PART=engine
case "$MARCAM_PART" in "" | engine | e2e | usereye | stress) ;; *) echo "MARCAM_PART: no part \"$MARCAM_PART\""; exit 2 ;; esac
# step <name> <command...>: runs it, says how long it took; a failure is said and, in the fast
# suite, ends it
step() {
  name=$1
  shift
  if [ -n "$MARCAM_PART" ] && [ "$PART" != all ] && [ "$PART" != "$MARCAM_PART" ]; then return 0; fi
  # (MARCAM_RUST_SHARD k/n, k > 1: of the engine part, only its Rust tests' shard; shard 1 runs the rest)
  if [ "$PART" = engine ] && [ "${MARCAM_RUST_SHARD%%/*}" != "" ] && [ "${MARCAM_RUST_SHARD%%/*}" != 1 ] && [ "$RUST" != 1 ]; then return 0; fi
  s0=$(date +%s)
  echo "--- $name"
  rc=0
  # (its output kept as it goes, to be read after: a check that printed FAIL fails the step whatever
  # the process's exit code was; full-14's viewer monkey said 3 failures and exited 0)
  out=$(mktemp)
  rcf=$(mktemp)
  # MARCAM_TEST_LOCK (the PC, scripts/pc-full.mjs): each step takes the machine's test lock for itself,
  # so other threads' tests get turns between; its own seconds, without the wait, said
  if [ -n "$MARCAM_TEST_LOCK" ]; then
    { bash "$MARCAM_TEST_LOCK" full-suite -- sh -c 's=$(date +%s); "$@"; r=$?; echo "--- ran $(( $(date +%s) - s )) s"; exit $r' sh "$@" 2>&1; echo $? > "$rcf"; } | tee "$out"
  else
    { "$@" 2>&1; echo $? > "$rcf"; } | tee "$out"
  fi
  rc=$(cat "$rcf" 2>/dev/null || echo 1)
  [ -n "$rc" ] || rc=1
  if [ "$rc" -eq 0 ] && grep -q '^FAIL ' "$out"; then
    echo "FAIL  $name: a check above said FAIL, but its process exited 0"
    rc=1
  fi
  rm -f "$out" "$rcf"
  printf '{"name":"%s","part":"%s","fast":%s,"s":%s,"pass":%s}\n' "$(printf '%s' "$name" | sed 's/"/\\"/g')" "${MARCAM_PART:-all}" "$([ -n "$FAST" ] && echo true || echo false)" "$(( $(date +%s) - s0 ))" "$([ $rc -eq 0 ] && echo true || echo false)" >> "$MARCAM_TIMINGS_DIR/sections.jsonl"
  # (87: frame times taken beside a busy llm-server, not judged: web/tests/gpu_guard.mjs; no pass, no failure)
  if [ $rc -eq 87 ]; then
    echo "--- $name: NOT MEASURED, $(( $(date +%s) - s0 )) s"
    UNMEASURED="$UNMEASURED
  $name"
  elif [ $rc -eq 0 ]; then
    echo "--- $name: ok, $(( $(date +%s) - s0 )) s"
  else
    echo "CHECK FAILED  $name ($(( $(date +%s) - s0 )) s)"
    FAILED="$FAILED
  $name"
    # (86: the GPU driver reset under a test, web/tests/gpu_guard.mjs: nothing more runs)
    if [ $rc -eq 86 ]; then
      echo "GPU DRIVER RESET: stopped"
      exit 86
    fi
    if [ -n "$FAST" ]; then exit 1; fi
  fi
}
# shards <part> <n> <name> <shard variable> <command...>: (MARCAM_PARALLEL=m, the PC's full run, Mar
# 2026-12-07: "fully utilize it") the part's n shards as steps of their own, m at once, each its own
# browser, port and profile (the harnesses pick them); their output said in order once all are done
shards() {
  if [ -n "$MARCAM_PART" ] && [ "$PART" != "$MARCAM_PART" ]; then return 0; fi
  sp=$1 sn=$2 sname=$3 svar=$4
  shift 4
  # (MARCAM_SHARD_LOGS, set by scripts/pc-full.mjs: each shard's output there as it goes, kept, to be
  # read live and watched for a stall; else a temporary folder)
  if [ -n "$MARCAM_SHARD_LOGS" ]; then sdir="$MARCAM_SHARD_LOGS/$sp"; rm -rf "$sdir"; mkdir -p "$sdir"; else sdir=$(mktemp -d); fi
  k=1
  while [ $k -le "$sn" ]; do
    while [ "$(jobs -p | wc -l)" -ge "$MARCAM_PARALLEL" ]; do sleep 2; done
    ( step "$sname $k/$sn" env "$svar=$k/$sn" "$@" > "$sdir/$k.out" 2>&1 ) &
    k=$((k + 1))
  done
  wait
  k=1
  while [ $k -le "$sn" ]; do
    cat "$sdir/$k.out"
    if grep -q "^CHECK FAILED" "$sdir/$k.out"; then
      FAILED="$FAILED
  $sname $k/$sn"
    fi
    k=$((k + 1))
  done
  [ -n "$MARCAM_SHARD_LOGS" ] || rm -rf "$sdir"
}
if [ "$1" = "--fast" ]; then
  FAST=1
  # (no retry in the gate: scripts/cargo-test-timed.mjs runs a failed test once more only in the full suite)
  export MARCAM_NO_RETRY=1
  t0=$(date +%s)
  step "format" cargo fmt --all -- --check
  step "lints" cargo clippy --workspace --exclude marcam-step --all-targets -- -D warnings
  # (the engine's fast tests are one test binary, crates/marcam-core/tests/fast/: a file there is in the
  # gate; golden.rs in it and the CLI's knob run: every golden G-code, byte for byte)
  step "engine: unit tests, golden G-code, export, gouges, collisions, simulation" \
    node scripts/cargo-test-timed.mjs engine-fast --release -p marcam-core --lib --test fast
  step "command line" node scripts/cargo-test-timed.mjs cli-fast --release -p marcam-cli --lib --test cli
  step "WebAssembly build" sh scripts/build-wasm.sh
  step "engine in WebAssembly" node crates/marcam-wasm/js/test.mjs
  step "meshes" node web/tests/meshes.test.mjs
  step "the part's shading" node web/tests/shading.test.mjs
  step "projects" node web/tests/project.test.mjs
  step "a re-made setup keeps its operations' values" node web/tests/opkeep.test.mjs
  step "the person's tool libraries, to every command that reads the project's tools" node web/tests/libraries.test.mjs
  step "surface picking" node web/tests/surfacepick.test.mjs
  step "exact stock: one batch on the GPU at a time" node web/tests/exact_fence.test.mjs
  step "the CPU hand-off: chunks queued in the workers, stopped, the mesh first" node web/tests/castqueue.test.mjs
  step "the GPUs shared with an llm-server" node web/tests/llm_share.test.mjs
  step "browsers left by earlier tests, the GPU a test draws on" node web/tests/test_browsers.test.mjs
  step "the limits on a browser test's page calls" node web/tests/pagecalls.test.mjs
  step "the full run's stall watch" node web/tests/stallwatch.test.mjs
  step "scrub fields: steps and typed values" node web/tests/scrub.test.mjs
  step "the stock's size handles: snaps, Shift fine" node web/tests/stockgizmo.test.mjs
  step "the handles' snaps: 0.1 mm, Shift fine" node web/tests/dragsnap.test.mjs
  step "the tool list: remove, reorder, renumber" node web/tests/toolorder.test.mjs
  step "NC exports: put in another order, renumbered, their status" node web/tests/exports.test.mjs
  step "NC exports: one with an operation in error is refused" node web/tests/exportrefused.test.mjs
  step "export all NC: folders and names, what is not written, the zip" node web/tests/exportall.test.mjs
  step "packs of NC exports: what each is planned as, their edits" node web/tests/packs.test.mjs
  step "View > Text size: steps, keys, remembered" node web/tests/uiscale.test.mjs
  step "the 3D view's grid: steps, numbers, where they are" node web/tests/viewgrid.test.mjs
  step "SolidCraft parts: parameters, values, files" node web/tests/solidcraft.test.mjs
  step "installable app: manifest, icons, worker shell, serve.py headers" node web/tests/pwa.test.mjs
  step "docs name only paths that exist" node scripts/check-doc-paths.mjs
  step "every test file is in its test binary" node scripts/check-test-mods.mjs
  step "the server: no dot paths, no listings, only the app's folders" node web/tests/serve.test.mjs
  step "web app: loads, plans, simulates, plays, saves G-code" env MARCAM_E2E_FAST=1 node web/tests/e2e.mjs
  # (Mar) the core path as a person drives it: real clicks and typing
  step "web app: the core path as a person drives it" node web/tests/usereye.mjs --fast
  echo "FAST CHECKS PASSED in $(( $(date +%s) - t0 )) s"
  exit 0
fi
# a full run on purpose continues past a failure; "check.sh --stop" ends at the first one
# (Mar, 2026-12-04) one automatic retry: a check that fails is run again once, by itself; passed then, it
# is said as FLAKY (scripts/retry.mjs for the node harnesses, scripts/cargo-test-timed.mjs for Rust tests)
RETRY="node scripts/retry.mjs"
[ "$1" = "--stop" ] && FAST=1
step "format" cargo fmt --all -- --check
# STEP import builds SolidCraft's kernel: MARCAM_SKIP_STEP leaves it to scripts/check-step.sh
# (CI runs that as a job of its own)
if [ -n "$MARCAM_SKIP_STEP" ]; then
  step "lints" cargo clippy --workspace --exclude marcam-step --all-targets -- -D warnings
else
  step "lints" cargo clippy --workspace --all-targets -- -D warnings
fi
step "lints (gpu)" cargo clippy -p marcam-cli --features gpu --all-targets -- -D warnings
# (MARCAM_RUST_SHARD=k/n, CI's engine-<k> jobs: shard k of them, scripts/rust-shard.mjs)
if [ -n "$MARCAM_RUST_SHARD" ]; then
  RUST=1
  step "Rust tests $MARCAM_RUST_SHARD" node scripts/rust-shard.mjs "$MARCAM_RUST_SHARD"
  RUST=
else
  step "Rust tests" node scripts/cargo-test-timed.mjs all --no-fail-fast
fi
# the GPU prototype against the CPU (skips, saying so, without a hardware GPU)
# one test at a time: several GPU devices opened at once have hung (a test burned 15 min of
# CPU in parallel, 5 s alone)
step "GPU tests" node scripts/gpu-run.mjs cargo test --no-fail-fast -p marcam-gpu -- --nocapture --test-threads=1
# the SolidCraft plugin: tests, the guest linted and packed, and the real host when
# SOLIDCRAFT_CLI names a solidcraft-cli (skipped otherwise, saying so)
step "command line build" cargo build -p marcam-cli
step "SolidCraft adapter" node scripts/cargo-test-timed.mjs solidcraft --no-fail-fast -p marcam-solidcraft
step "SolidCraft guest lints" cargo clippy -p marcam-solidcraft --lib --target wasm32-unknown-unknown -- -D warnings
step "SolidCraft plugin" sh scripts/build-solidcraft-plugin.sh
step "SolidCraft end to end" sh scripts/e2e-solidcraft.sh
# the C ABI: its library, the C example and (with a .NET SDK) the C# example
step "C ABI" sh scripts/test-capi.sh
# the embedding examples in Rust, Python and Node (docs/embedding.md)
step "embedding examples" sh scripts/test-embed.sh
# the FreeCAD adapter, with the wheel, against a mocked FreeCAD API
step "FreeCAD adapter" sh scripts/test-freecad.sh
PART=all
# MARCAM_PREBUILT (CI: the build job's engine and release command line, downloaded): checked to be this
# checkout's (scripts/pkg-check.mjs), not built again
if [ -n "$MARCAM_PREBUILT" ]; then
  step "WebAssembly build (prebuilt): this checkout's engine" node scripts/pkg-check.mjs
else
  step "WebAssembly build" sh scripts/build-wasm.sh
fi
PART=engine
step "engine in WebAssembly" $RETRY crates/marcam-wasm/js/test.mjs
step "Python wheel" sh scripts/test-python.sh
step "meshes" $RETRY web/tests/meshes.test.mjs
step "the part's shading" $RETRY web/tests/shading.test.mjs
step "projects" $RETRY web/tests/project.test.mjs
step "the person's tool libraries, to every command that reads the project's tools" $RETRY web/tests/libraries.test.mjs
step "surface picking" $RETRY web/tests/surfacepick.test.mjs
step "exact stock: one batch on the GPU at a time" $RETRY web/tests/exact_fence.test.mjs
step "the CPU hand-off: chunks queued in the workers, stopped, the mesh first" $RETRY web/tests/castqueue.test.mjs
step "the GPUs shared with an llm-server" $RETRY web/tests/llm_share.test.mjs
step "browsers left by earlier tests, the GPU a test draws on" $RETRY web/tests/test_browsers.test.mjs
step "the limits on a browser test's page calls" $RETRY web/tests/pagecalls.test.mjs
step "the full run's stall watch" $RETRY web/tests/stallwatch.test.mjs
step "scrub fields: steps and typed values" $RETRY web/tests/scrub.test.mjs
step "the stock's size handles: snaps, Shift fine" $RETRY web/tests/stockgizmo.test.mjs
step "the handles' snaps: 0.1 mm, Shift fine" $RETRY web/tests/dragsnap.test.mjs
step "the tool list: remove, reorder, renumber" $RETRY web/tests/toolorder.test.mjs
step "NC exports: put in another order, renumbered, their status" $RETRY web/tests/exports.test.mjs
step "View > Text size: steps, keys, remembered" $RETRY web/tests/uiscale.test.mjs
step "the 3D view's grid: steps, numbers, where they are" $RETRY web/tests/viewgrid.test.mjs
step "OpenSCAD parts: variables, values, files" $RETRY web/tests/scad.test.mjs
step "SolidCraft parts: parameters, values, files" $RETRY web/tests/solidcraft.test.mjs
step "installable app: manifest, icons, worker shell, serve.py headers" $RETRY web/tests/pwa.test.mjs
step "docs name only paths that exist" node scripts/check-doc-paths.mjs
step "every test file is in its test binary" node scripts/check-test-mods.mjs
step "the server: no dot paths, no listings, only the app's folders" $RETRY web/tests/serve.test.mjs
PART=e2e
step "web app (e2e)" $RETRY web/tests/e2e.mjs
if [ -n "$MARCAM_PREBUILT" ]; then
  step "command line build (release, prebuilt)" sh -c '[ -x target/release/marcam ] || [ -f target/release/marcam.exe ] || { echo "no prebuilt command line in target/release"; exit 1; }'
else
  step "command line build (release)" cargo build --release -p marcam-cli
fi
step "the same plan, command line and browser" $RETRY web/tests/same_plan.mjs
PART=usereye
# (under the machine's test lock, held 30 minutes at most: in several runs)
if [ -n "$MARCAM_PARALLEL" ]; then
  shards usereye 5 "web app as a person drives it (usereye)" MARCAM_USEREYE_SHARD $RETRY web/tests/usereye.mjs
elif [ -n "$MARCAM_TEST_LOCK" ]; then
  for k in 1 2 3 4 5; do step "web app as a person drives it (usereye) $k/5" env MARCAM_USEREYE_SHARD=$k/5 $RETRY web/tests/usereye.mjs; done
else
  step "web app as a person drives it (usereye)${MARCAM_USEREYE_SHARD:+ $MARCAM_USEREYE_SHARD}" $RETRY web/tests/usereye.mjs
fi
PART=e2e
# the exact stock the same however it came to be drawn
step "the exact stock, the same however drawn" $RETRY web/tests/exact_same.mjs --project knob_indexed
step "OpenSCAD parts as a person sees them" $RETRY web/tests/scad_eye.mjs
step "installable app: worker, offline start, never stale after a deploy" $RETRY web/tests/pwa_eye.mjs
# stateful UI tests: scripted scenarios and the seeded monkey (fixed seeds)
PART=stress
if [ -n "$MARCAM_PARALLEL" ]; then
  shards stress 6 "stateful UI (stress)" MARCAM_STRESS_SHARD $RETRY web/tests/stress.mjs
elif [ -n "$MARCAM_TEST_LOCK" ]; then
  for k in 1 2 3 4 5 6; do step "stateful UI (stress) $k/6" env MARCAM_STRESS_SHARD=$k/6 $RETRY web/tests/stress.mjs; done
else
  step "stateful UI (stress)${MARCAM_STRESS_SHARD:+ $MARCAM_STRESS_SHARD}" $RETRY web/tests/stress.mjs
fi
PART=e2e
step "viewer monkey" $RETRY web/tests/viewmonkey.mjs --seeds 1,2,3,4 --actions 50
# the simulation fuzz in the browser (fixed seeds; the engine-level one runs with cargo test)
step "simulation fuzz" $RETRY web/tests/simfuzz.mjs
# playback smoothness and a responsive page during background work (MARCAM_PERF_SLACK
# loosens the frame budget on slow machines)
step "frame budget (perf)" $RETRY web/tests/perf.mjs --gate
PART=engine
if [ -z "$MARCAM_SKIP_STEP" ]; then step "STEP import" sh scripts/check-step.sh; else echo "STEP checks skipped (MARCAM_SKIP_STEP)"; fi
if [ -n "$FAILED" ]; then
  echo "FULL SUITE FAILED:$FAILED"
  exit 1
fi
if [ -n "$UNMEASURED" ]; then
  echo "NO FAILURES, BUT NOT MEASURED (the llm-server was busy or could not be read; run them again):$UNMEASURED"
  exit 87
fi
echo "ALL CHECKS PASSED${MARCAM_PART:+ (part $MARCAM_PART)}"
