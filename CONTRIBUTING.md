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

You need Rust (CI pins 1.99.1 in `.github/workflows/*.yml`, with `rustfmt`, `clippy` and the
`wasm32-unknown-unknown` target; the repo has no `rust-toolchain` file), Node 22, Python 3, and
Chrome, Edge or Chromium. The project is developed on Linux (chug); on Windows the `.sh` scripts run in Git Bash.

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
| `web/` | the browser app: plain ES modules, three.js in `web/vendor/`, no bundler; `web/gpu/` shaders; `web/tests/` browser suites |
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
4. `sh scripts/check.sh --fast`, then the user-eye check on a test port, both inside chug's test lock
   (`~/ClaudeCode/pc-test-lock/pc-test-lock.sh <name> -- <command>`, [testing.md](docs/testing.md)).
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

The rules (scope, how the app must behave, working, never commit) live in one place:
**[CLAUDE.md](CLAUDE.md)**. Read it; they are not repeated here. Two points about this page:

- The workflow above is how a change goes from a branch to `:8000`; CLAUDE.md says what it may
  contain and what must never be committed.
- **Docs are updated with every change** (the box at the top of this page).

### Git

- Commit with the identity the checkout is configured with; no real e-mail addresses in files.
- Never force-push or rewrite published history.
- Never commit `target/`, `web/pkg/`, `profiles/_downloads/` or `tests/local/`.
