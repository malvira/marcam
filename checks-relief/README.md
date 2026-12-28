# GPU checks for fix/relief-surface-finish-v4 (scratch: never merge this branch)

The fix is commit 642ec05a on `fix/relief-surface-finish-v4`; its base, main, is d95c6e62 (v15.0.3). This branch is
that fix plus this folder only. The checks need a real GPU (not software GL) with at least 400 MB free, and Chrome.

## 1. Two checkouts, each with its engine built

```
git fetch origin fix/relief-surface-finish-v4 checks/relief-gpu-v4
git worktree add ../mc-base d95c6e62
git worktree add ../mc-fix  origin/checks/relief-gpu-v4      # the fix + these scripts
# in each:  sh scripts/build-wasm.sh   (Windows: scripts/build-wasm.ps1)
# then copy web/pkg's marcam_step.wasm and OpenSCAD modules from any working checkout if they are missing
```

Serve each from its root: `python scripts/serve.py 8091 .` in mc-base, `python scripts/serve.py 8092 .` in mc-fix.

Environment for every command below: `MARCAM_E2E_GPU=1 MARCAM_GPU_FREE_MB=400`. One GPU test at a time.

## 2. Material left and Surface finish pictures: knob and op_impeller (should be the same), plaque (should change)

From mc-fix (the scripts live there; `WT` picks which checkout's test harness is used, the URL which engine runs):

```
WT=../mc-base node checks-relief/capture.mjs --url http://127.0.0.1:8091/web/ --out px --part knob   --tag base
WT=.          node checks-relief/capture.mjs --url http://127.0.0.1:8092/web/ --out px --part knob   --tag fix
WT=../mc-base node checks-relief/capture.mjs --url http://127.0.0.1:8091/web/ --out px --part opimp  --tag base
WT=.          node checks-relief/capture.mjs --url http://127.0.0.1:8092/web/ --out px --part opimp  --tag fix
WT=../mc-base node checks-relief/capture.mjs --url http://127.0.0.1:8091/web/ --out px --part plaque --tag base
WT=.          node checks-relief/capture.mjs --url http://127.0.0.1:8092/web/ --out px --part plaque --tag fix
```

Each writes `px/<part>-matleft-<tag>.png`, `px/<part>-finish-<tag>.png` and `px/<part>-<tag>.json` (renderer, part
sign, finish legend, page errors). Compare: `python checks-relief/cmp.py px/knob-matleft-base.png px/knob-matleft-fix.png`
(prints differing pixels and the largest channel difference), and the same for `-finish-` and for opimp.

Pass:
- the renderer in each json is the real GPU, not SwiftShader or llvmpipe; no `error`, no page errors
- knob: 0 differing pixels in both pictures; op_impeller: 0, or a handful at most (chug saw 7 px of noise on the busy ring
  at the old fix version). Anything more: send the pictures
- plaque: base json `partSign` -1 and its matleft picture has a fuchsia Overcut band on the relief's left and front edges
  and rings in the middle; fix json `partSign` +1, no fuchsia on the relief away from its outer edges, and its
  `finishLegend` no longer "waiting for the sharp view" (the finish picture coloured on the relief)

## 3. Hand-off: exact_same on the knob (fix only)

```
node web/tests/exact_same.mjs --project knob      # from mc-fix; it starts its own server on its own checkout
```

Pass: it exits 0; chug's earlier result
for the same check was 14 same / 0 different.

## 4. Optional: the plaque with the CPU tail forced (fix only)

```
WT=. node checks-relief/tail_check.mjs --url http://127.0.0.1:8092/web/ --project plaque --rounds 2 --out tail \
  --flags '{"exactWorkMax":200,"exactResumeWork":5,"exactResumeMs":1}' \
  --tail '{"after":1,"max":2000000,"timeout":60000,"warmTimeout":60000,"early":60000}' --assert --pictures-only
```

Pass: exit 0.

Also the app's own check of the fix: `node web/tests/usereye.mjs --url http://127.0.0.1:8092/web/ --only "an open relief in the vise"`
(must say "all passed").

Do not run impeller-13 there (it is only on chug). Send back: each cmp.py line, each json's renderer, partSign and
finishLegend, the exact_same and usereye last lines, and the plaque pictures.
