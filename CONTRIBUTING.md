# Contributing to marcam

The entry point for contributors, most of whom are AI agents. The standing rules are in
[CLAUDE.md](CLAUDE.md).

> **Keep the docs current.** Every change that affects design, operations, tests, scripts,
> release steps or roadmap status updates the matching doc in the same commit or PR. A PR without
> the doc update is incomplete. CLAUDE.md has the table of which doc goes with what.

## Docs

| Doc | What it holds |
| --- | --- |
| [CLAUDE.md](CLAUDE.md) | the standing rules, short |
| [README.md](README.md) | what marcam does, the operations, the app |
| [docs/architecture.md](docs/architecture.md) | how it is built: crates, pipeline, conventions |
| [docs/roadmap.md](docs/roadmap.md) | what is done, the current phase, what is next |
| [docs/testing.md](docs/testing.md) | the fast gate, the full suite, goldens, user-eye checks |
| [docs/release.md](docs/release.md) | from branch to merge to the server on port 8000 |
| [docs/api.md](docs/api.md) | the supported API and the project format |
| [docs/embedding.md](docs/embedding.md) | embedding the engine, per language |
| [docs/profiles.md](docs/profiles.md) | machine profiles, tool libraries, Makera facts |
| [docs/gpu.md](docs/gpu.md) | what the GPU may and may not do, and the sharp stock view |
| [docs/custom-toolpaths.md](docs/custom-toolpaths.md) | toolpaths from outside G-code |
| [docs/operation-plugins.md](docs/operation-plugins.md) | script generators and plugins (a proposal) |
| [docs/mcp.md](docs/mcp.md) | the MCP server |
| [skills/marcam/SKILL.md](skills/marcam/SKILL.md) | the agent skill: from a part idea to checked G-code (OpenSCAD or SolidCraft) |
| [docs/packaging.md](docs/packaging.md) | crates.io, PyPI, npm (prepared, not published) |
| [docs/adapters/solidcraft.md](docs/adapters/solidcraft.md), [docs/adapters/freecad.md](docs/adapters/freecad.md) | the CAD adapters |
| [docs/THIRD-PARTY.md](docs/THIRD-PARTY.md) | code that is not ours |
| [CHANGELOG.md](CHANGELOG.md) | what changed, in a user's words |

## Quick start

You need Rust (CI pins 1.99.1, with `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target),
Node 22, Python 3, and Chrome, Edge or Chromium. On Windows the `.sh` scripts run in Git Bash.

Build the command line and plan an example:

```bash
cargo build --release -p marcam-cli
```

```bash
target/release/marcam run examples/knob/knob.marcam.toml --out out
```

Build the engine for the browser, then serve this checkout on a port that is **not 8000**:

```bash
sh scripts/build-wasm.sh
```

```bash
python scripts/serve.py 8002 .
```

Open <http://localhost:8002/web/>. (`sh web/serve.sh 8002`, or `web/serve.ps1 -Port 8002`, does
both steps, without `serve.py`'s no-cache header.) Optional modules: `sh scripts/build-step-wasm.sh`
for STEP parts, `sh scripts/get-openscad.sh` for `.scad` parts (a download).

Run the merge gate (10 minutes at most):

```bash
sh scripts/check.sh --fast
```

## Repo map

| Path | What |
| --- | --- |
| `crates/marcam-core` | the engine (library `marcam`): schema, registry, planning, posts, simulation, checks; built-in profiles in its `profiles/` |
| `crates/marcam-cli` | the `marcam` command and the MCP server |
| `crates/marcam-wasm` | the JSON API every binding shares, and its WebAssembly exports (`js/marcam.js` wraps them; `npm/` is the package) |
| `crates/marcam-capi` | the C ABI (`include/marcam.h`, generated) |
| `crates/marcam-py` | the Python module |
| `crates/marcam-step` | STEP import (SolidCraft's kernel) and the `marcam-step` command |
| `crates/marcam-gpu` | stock simulation with wgpu (optional) |
| `crates/marcam-fixtures` | writes the parts the examples and tests use |
| `crates/web-time-shim` | a stand-in for `web-time`, patched in for the STEP module |
| `adapters/` | SolidCraft plugin, FreeCAD |
| `web/` | the browser app: plain ES modules, three.js from a CDN, no bundler; `web/gpu/` shaders; `web/tests/` browser suites |
| `web/pkg/` | the built engine (not in git) |
| `examples/` | example projects, their output, and `embed/` per language |
| `tests/golden/` | G-code that must not change |
| `tests/fixtures/` | parts and projects for tests |
| `scripts/` | build, check and serve scripts |
| `.github/workflows/` | `fast.yml` (the gate), `ci.yml` (the full suite), `release.yml` (a GitHub release per version tag) |

## Workflow

1. Your own clone or worktree, a branch off the latest `main`.
2. Make the change, its tests, and **its doc update**.
3. A feature, or anything a person sees: add or extend its user-eye check
   ([docs/testing.md](docs/testing.md#user-eye-checks)).
4. `sh scripts/check.sh --fast`, then the user-eye check on a test port.
5. Merge, deploy, check on `:8000`, and tag the deploy (`node scripts/release.mjs feature|fix "..."`):
   [docs/release.md](docs/release.md).
6. The full suite runs behind; its failures go to the fix queue and are fixed in a batch.

A PR uses [the template](.github/pull_request_template.md), its "Docs updated" box ticked.

### Adding or changing an operation

1. `job.rs`: the parameters (a variant of `Operation`).
2. `ops.rs`: its `OperationType` in `registry()`, and its values in `defaults()`. Every field gets
   a default. The app draws its form from the registry.
3. `strategy/`: the planner, emitting moves into a `Builder`.
4. `lib.rs`: dispatch, the gouge check, and what the plan cache's key must cover.
5. `project.rs` and `pickables.rs`: the geometry it takes and how picks fill its fields.
6. Tests: gouge, verifier, the simulated result and 3D left material; a user-eye section; and the
   places that list or count every type (`crates/marcam-wasm/js/test.mjs`, `web/tests/e2e.mjs`).
7. Docs: README "Operations", CHANGELOG, [docs/architecture.md](docs/architecture.md),
   [docs/roadmap.md](docs/roadmap.md).

## Project rules

- **Feature freeze** since 2026-11-20, except true simultaneous 4-axis toolpaths. Otherwise
  stability and glitch fixes, and whatever Mar asks for.
- **No UI changes** (layout, controls, appearance) unless Mar explicitly asks. Glitch fixes are
  pure bug fixes.
- **Live, in the background.** No Generate buttons. View actions never plan again. Background
  updates never reset fields, jump the camera or flicker (except a replan's toolpaths: cleared and
  drawn again live as they are planned, Mar 2026-12-09). Results show current or updating;
  exports always use up-to-date results. The one hold is the person's: a click on an operation's
  badge pauses it (a pause mark; the ones after it wait), another resumes it with one plan. New
  operations start paused.
- **Screen space goes to the viewer.**
- **Every operation field is pre-filled** with a sensible default from the engine's registry.
- **Operations are driven by picking** model features. Path coordinates typed by hand are a
  hidden Advanced option.
- **Parting leaves a neck for a hand saw by default**; it cuts right through only when set to
  (Right through, Mar 2026-12-05).
- **Dev work runs on Mar's PC** (FRACTAL-WIN), not in the cloud.
- **Part generators are test fixtures**, outside the engine.
- **Mar's model and project files stay out of this public repo.** Makera's vendor files are not
  vendored: profiles are written from the facts in them, with the sources cited.
- **Ports 8000 and 8001 always run** (the deployed build and the stable one), for Mar; `start-marcam-servers.cmd` starts whichever is down, and the "marcam servers" task starts them at log on and restarts one that stops; a deploy that stops one writes `marcam-servers.deploying` first ([release.md](docs/release.md#ports-8000-and-8001-always-run)).
- **Every deploy to port 8000 is a tagged release**: a minor bump for a feature, a patch bump for fixes,
  and each stable release (port 8001) the next major ([docs/release.md](docs/release.md#versions)).
  **One fix, one commit, one patch**: a bug fix is never mixed with a feature; each fix is a commit of
  its own, with its own CHANGELOG entry and its own patch version.
  **Port 8001** serves the stable one, all green on the full suite.
- **The engine stays embeddable**: a small, stable, versioned API, no host-specific assumptions.
- **Docs are updated with every change** (top of this page).

### Git

- Commit with the identity the checkout is configured with; no real e-mail addresses in files.
- Never force-push or rewrite published history.
- Never commit `target/`, `web/pkg/`, `profiles/_downloads/` or `tests/local/`.
