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
| the rules on this page | this page only (CONTRIBUTING.md links here) |

`crates/marcam-cli/src/mcp.rs` embeds several docs (`include_str!`): `mcp.md`,
`custom-toolpaths.md`, `api.md`, `profiles.md`, `embedding.md`, `roadmap.md` and
`docs/adapters/solidcraft.md` (the others all under `docs/`). Moving or renaming one breaks the build.

## Scope

- **New features only when Mar asks for them in words.** Otherwise work on stability, glitch fixes
  and speed. True simultaneous 4-axis toolpaths are the engine's main strand
  ([docs/roadmap.md](docs/roadmap.md)).
- **No UI changes** (layout, controls, appearance) unless Mar explicitly asks. A glitch fix is a
  pure bug fix: nothing else on the screen changes.
- **marcam is a general CAM.** The impeller is only a test case, not what the engine is for. When
  there are alternatives (two ways to finish, two ways to order passes), each becomes a selectable
  option, not a choice made for everyone (Mar, 2026-12-19).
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
- Operations are driven by picking model features. Path coordinates typed by hand are a hidden
  Advanced option.
- Every operation field comes pre-filled with a sensible default from the engine's registry
  (`ops.rs`), never from the page.
- Parting leaves a neck to saw by hand by default; it cuts right through only when it is set to
  (Right through, Mar 2026-12-05: `strategy/parting.rs`).
- Toolpaths and G-code are computed on the CPU and are the same on every host
  ([docs/gpu.md](docs/gpu.md), `det.rs`).
- **Material left's picture of the rest stays exact** ([docs/gpu.md](docs/gpu.md)). A moving or
  resting frame never fills a stopped pixel from its neighbour and never shows a coarse mesh in its
  place (Mar, 2026-12-11: sharp, the slow pixels carried over). Building the picture's shader on
  the first toggle of Material left was tried and dropped: the programs are drawn once ahead
  instead (CHANGELOG, 2026-12-05).

## Working

- All dev work runs on **chug** (Linux, the main clone at `~/ClaudeCode/marcam`) since 2026-12-21, not in
  the cloud. Mar's Windows PC (FRACTAL-WIN) only with Mar's approval.
- Several threads work at once: use your own clone or worktree, never someone else's checkout.
- Anything heavy (browser suites, GPU runs, the user-eye check, the fast gate) goes through chug's
  test lock: `~/ClaudeCode/pc-test-lock/pc-test-lock.sh <name> -- <command>`. One holder at a time;
  GPU runs also share the GPUs with the llm-server ([docs/testing.md](docs/testing.md), "GPU and WebGL").
- **Code on Sonnet, with an Opus review before the checkout tests** (Mar, 2026-12-18): the change
  is written by a Sonnet thread; an Opus review of the diff comes before `check.sh --fast` and the
  user-eye check.
- **The e2e updates ship with each change** (Mar, 2026-12-21): a change that alters what the app
  does updates `web/tests/e2e.mjs` and the user-eye section in the same commit, not in a later
  fix-up.
- **Never stop or replace the servers on ports 8000 and 8001**, and never touch their checkouts
  (`marcam-serve`, `marcam-serve-8001`) except to deploy or promote ([docs/release.md](docs/release.md)).
  Tests use other ports. Never leave either down: they are systemd user services
  (`marcam-server-8000`, `marcam-server-8001`; `Restart=always`) that start at log in and restart
  on their own ([docs/release.md](docs/release.md#ports-8000-and-8001-always-run)).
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
