# Release and deploy

A change is **live** when its user-eye check passes against `http://localhost:8000/web/`, the
deployed app Mar uses. Not before: not when the branch passes, not when it is merged.

## The path

1. **Branch** off the latest `main`, in your own clone or worktree.
2. **Gate** on a test port: `sh scripts/check.sh --fast`, then the feature's own check,
   `node web/tests/usereye.mjs --only "<heading words>"` ([testing.md](testing.md)). The docs are
   updated in the same branch.
3. **Merge to `main`** and push.
4. **Deploy** to `:8000` (below).
5. **Check on `:8000`**: the same user-eye check with
   `--url http://127.0.0.1:8000/web/ --only "<heading words>"`. Only now say "live", with the
   commit.
6. **Sweep**: `node scripts/full-suite.mjs`, and queue what it lists.

Pushes, merges and deploys need Mar's typed go-ahead wherever Mar has not already given it. Never
force-push. The full suite never gates any of this: its failures are fixed in a later batch.

Packages (crates.io, PyPI, npm) are prepared and **not published**; publishing waits for Mar's
explicit go-ahead ([packaging.md](packaging.md)).

## Deploying to port 8000

There is no deploy script. `:8000` serves `C:\Users\malvira\ClaudeCode\marcam-serve`, a git worktree
of the main clone, detached at the deployed commit and kept clean, with `scripts/serve.py`
(`Cache-Control: no-cache`, so a browser never runs stale JavaScript). It serves the files on disk: a
deploy swaps files, and the server keeps running.

1. Build the engine at the merged commit, in your own clone: `sh scripts/build-wasm.sh` (and
   `sh scripts/build-step-wasm.sh` if STEP import changed).
2. Keep a copy of `marcam-serve`'s `web/pkg`, for a rollback.
3. In `marcam-serve`: check that `git status` is clean, fetch, and
   `git checkout --detach <merged commit>`. Straight after it, copy your `web/pkg/marcam.js` and
   `web/pkg/marcam.wasm` (and `marcam_step.wasm`, if rebuilt) into its `web/pkg`: between the two, the
   page and the engine do not match.
4. **Keep `web/pkg/openscad` and `web/pkg/marcam_step.wasm` there.** `web/pkg` is not in git, so
   nothing puts them back (`sh scripts/get-openscad.sh` fetches OpenSCAD again).
5. Run the user-eye check against `:8000`; if OpenSCAD parts could be affected, also
   `node web/tests/scad_eye.mjs --url http://127.0.0.1:8000/web/` (CI skips it).

To roll back: check out the previous commit there and put its `web/pkg` copy back.

### Port 8000 always runs

Mar uses it directly. Never stop it, never run tests or probes on its port, never edit its checkout
except to deploy. If `scripts/serve.py` itself changed, restart it straight away, so the gap is
seconds. After a reboot (or if it died), start it detached:

```powershell
Start-Process python -ArgumentList 'scripts\serve.py','8000','.' -WorkingDirectory C:\Users\malvira\ClaudeCode\marcam-serve -WindowStyle Hidden
```

### Port 8001: the latest all-green build

`:8000` is bleeding edge: every merge, on the fast suite. `:8001` always runs the latest build whose
**full suite is all green** on both Ubuntu and Windows (Mar, 2026-11-30). It is a server of its own:
`C:\Users\malvira\ClaudeCode\marcam-serve-8001`, a worktree detached at the promoted commit.

When a full run (on `main`, or a tag `full-*`, [testing.md](testing.md)) ends all green:

1. Check that every job of that run succeeded, and which commit it ran on
   (`node scripts/full-suite.mjs --run <id>`). Promote exactly that commit, not a later `main`.
2. Build the engine at that commit in your own clone.
3. Keep a copy of `marcam-serve-8001`'s `web/pkg` (the rollback), then check out the commit there and
   copy the new engine in, as for `:8000` above (`web/pkg/openscad` and `marcam_step.wasm` kept).
4. Check that `:8001` serves it: its files are the commit's, and the core path passes
   (`node web/tests/usereye.mjs --fast --url http://127.0.0.1:8001/web/`).
5. Report the commit, its version tag (the existing SemVer tag, if it has one) and the run's link.

Nothing else is ever deployed there. A run that is red in any job promotes nothing. After a reboot, start
it as `:8000` is started, with `8001` and `marcam-serve-8001`.
