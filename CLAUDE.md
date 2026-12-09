# Rules for agents working on marcam

Read this first, then [CONTRIBUTING.md](CONTRIBUTING.md). marcam is a CAM engine in Rust with a
web app; Mar is the maintainer.

## Docs stay current (standing rule)

**Every change that affects design, operations, tests, scripts, release steps or roadmap status
updates the matching doc in the same commit or PR. Without the doc update it is incomplete.**

| You changed | Update |
| --- | --- |
| crates, modules, schema, conventions, the registry, checks, workers | [docs/architecture.md](docs/architecture.md) |
| an operation type or its fields | README "Operations", and the docs that name it |
| the API (Rust, WASM, C, Python, CLI, MCP) | [docs/api.md](docs/api.md), [docs/embedding.md](docs/embedding.md), [docs/mcp.md](docs/mcp.md) |
| machine profiles, tool libraries, posts | [docs/profiles.md](docs/profiles.md) |
| GPU simulation or the sharp stock view | [docs/gpu.md](docs/gpu.md) |
| tests, `scripts/`, CI workflows | [docs/testing.md](docs/testing.md) |
| build, deploy or release steps | [docs/release.md](docs/release.md), [docs/packaging.md](docs/packaging.md) |
| something done, started, dropped or newly planned | [docs/roadmap.md](docs/roadmap.md) |
| anything a user notices | [CHANGELOG.md](CHANGELOG.md), under "Unreleased" |
| the rules on this page | this page and CONTRIBUTING.md's "Project rules" |

`crates/marcam-cli/src/mcp.rs` embeds several docs (`include_str!`): `mcp.md`,
`custom-toolpaths.md`, `api.md`, `profiles.md`, `embedding.md`, `roadmap.md` and
`adapters/solidcraft.md` (all under `docs/`). Moving or renaming one breaks the build.

## Scope

- **Feature freeze since 2026-11-20.** Work on stability and glitch fixes. The exception is true
  simultaneous 4-axis toolpaths ([docs/roadmap.md](docs/roadmap.md)). Anything else new needs Mar
  to ask for it in words.
- **No UI changes** (layout, controls, appearance) unless Mar explicitly asks. A glitch fix is a
  pure bug fix: nothing else on the screen changes.
- Keep the engine embeddable: a small, stable, versioned API, and nothing host-specific in
  `marcam-core` (no browser, dialog, network or CAD-program assumptions).
- Part generators are test fixtures (`crates/marcam-fixtures`, `tests/fixtures/`), never engine
  features.

## How the app must behave

- Everything updates live in the background. No Generate buttons. The person may pause an
  operation: a click on its badge in the tree (a pause mark; a click again plans once). New
  operations start paused.
- View actions (camera, toggles, playback) never plan again.
- Background updates never reset a field, jump the camera or flicker. The one exception is the
  toolpaths of a replan: cleared, and drawn again live as they are planned (Mar, 2026-12-09).
- Results show whether they are current or updating. Exports always use up-to-date results.
- Save screen space: the 3D viewer gets it.
- Every operation field comes pre-filled with a sensible default from the engine's registry
  (`ops.rs`), never from the page.
- Parting leaves a neck to saw by hand by default; it cuts right through only when it is set to
  (Right through, Mar 2026-12-05: `strategy/parting.rs`).
- Toolpaths and G-code are computed on the CPU and are the same on every host
  ([docs/gpu.md](docs/gpu.md), `det.rs`).

## Working

- All dev work runs on Mar's PC (FRACTAL-WIN, Windows), not in the cloud.
- Several threads work at once: use your own clone or worktree, never someone else's checkout.
- **Never stop or replace the servers on ports 8000 and 8001**, and never touch their checkouts
  (`marcam-serve`, `marcam-serve-8001`) except to deploy or promote ([docs/release.md](docs/release.md)).
  Tests use other ports. Never leave either down; any you start, start detached
  (`start-marcam-servers.cmd`).
- Merge gate: `sh scripts/check.sh --fast` plus the feature's own user-eye check. The full suite
  never gates ([docs/testing.md](docs/testing.md)).
- Call a feature "live" only after its user-eye check passes against `:8000` itself.
- **Every deploy to `:8000` is tagged**, once its check there passes: `node scripts/release.mjs
  feature "..."` (minor) or `fix "..."` (patch). Each stable is the next major, `release.mjs stable`
  ([docs/release.md](docs/release.md#versions)). `:8000` is the bleeding edge; `:8001` is the latest
  build all green on the full suite, promoted and tagged stable by the full-suite thread only.
- **One fix, one commit, one patch.** Never mix a bug fix with a feature. Each fix is its own commit
  with its own CHANGELOG entry, tagged with its own patch version (several shipped together: pushed in
  order, each tagged in turn with `release.mjs fix --commit`).
- Progress notes say only what was read from logs. While fixing, rerun only what failed.
- Pushes, merges and deploys need Mar's typed go-ahead wherever Mar has not already given it.
  Never force-push or rewrite published history.

## Never commit

- Mar's parts: model and project files (`tests/local/`, the `fixtures-local` folder beside the
  checkout). Tests that use them skip when they are absent.
- Makera's vendor files (`profiles/_downloads/`), OpenSCAD's build, anything under `web/pkg/`.
- Secrets, e-mail addresses, personal paths.
