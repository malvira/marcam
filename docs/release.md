# Release and deploy

A change is **live** when its user-eye check passes against `http://localhost:8000/web/`, the
deployed app Mar uses (the bleeding edge; the stable build is on 8001, [below](#stable-port-8001)). Not before: not when the branch passes, not when it is merged.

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
6. **Tag the deploy**: `node scripts/release.mjs feature "..."` or `node scripts/release.mjs fix "..."`
   ([Versions](#versions)). Say the version with the commit when reporting it live.
7. **Sweep**: `node scripts/full-suite.mjs`, and queue what it lists.

Pushes, merges and deploys need Mar's typed go-ahead wherever Mar has not already given it. Never
force-push. The full suite never gates any of this: its failures are fixed in a later batch.

Packages (crates.io, PyPI, npm) are prepared and **not published**; publishing waits for Mar's
explicit go-ahead ([packaging.md](packaging.md)).

## Versions

Every deploy to `:8000` is a release with a version `vMAJOR.MINOR.PATCH`, tagged on `main` (Mar,
2026-11-30). `v0.1.0` is 03d9c63, what `:8000` served when this began. Every stable release (`:8001`)
is the next major (Mar, 2026-12-03): the first stable is `v1.0.0`, the next `v2.0.0`; features and fixes
between them bump minor and patch on top of it. Not strict [SemVer](https://semver.org): a major is a
stable promotion, not a breaking change.

| The deploy brings | Version | Command |
| --- | --- | --- |
| a feature | minor: 0.4.2 to 0.5.0 | `node scripts/release.mjs feature "what it is, in a line"` |
| a fix (a bug, speed, docs, tests) | patch: 0.4.2 to 0.4.3 | `node scripts/release.mjs fix "what it fixes, in a line"` |

**One fix, one commit, one patch (Mar, 2026-12-03).** A bug fix is never mixed with a feature, and every
fix is a commit of its own with its own CHANGELOG entry and its own patch version. Several fixes shipped
at once are pushed in order and each is tagged in turn, oldest first:
`node scripts/release.mjs fix "what it fixes" --commit <its commit>` (each gets the next patch, and its
notes are its own entry). The deploy and its check on `:8000` are of the last of them.

Run it from your own clone (or worktree), right after the check on `:8000` passes. The script fetches the tags, takes the
commit `marcam-serve` is at, picks the number (never choose one by hand), makes an annotated tag and
pushes it. The notes are what CHANGELOG.md gained since the last release, and the commits; nothing
in the repo changes, and entries stay under "Unreleased". `--dry-run` shows it all first. When two
threads tag at once, the second push is refused: run it again. `release.yml` then makes the
[GitHub release](https://github.com/malvira/marcam/releases) from the tag, a pre-release.

### Stable: port 8001

Mar, 2026-11-30: `:8000` is the bleeding edge; `:8001` always tracks a build that is all green on the full
suite (served from `marcam-serve-8001`, beside `marcam-serve`). Only the full-suite thread promotes
to it. After each promotion it runs

```bash
node scripts/release.mjs stable
```

which tags the commit `marcam-serve-8001` is at with the next major version, `v1.0.0` (0.10.7 to 1.0.0;
the next stable 2.0.0), and `stable-v1.0.0` beside it; its notes are what CHANGELOG.md gained since the
stable before. `release.yml` makes it GitHub's latest release, no pre-release. The deploys after it go on
from there: a feature 1.0.0 to 1.1.0, a fix 1.1.0 to 1.1.1. `git tag --list 'stable-v*' --sort=-creatordate`
lists the stables, the newest first (the older `stable-v0.x` tags were made before this rule).

Right after each stable release (Mar, 2026-12-03), the full suite runs again on the released commit, on
GitHub: the next `full-*` tag (no full run on the PC, Mar 2026-12-04; that was before chug). While a stable is being wrapped up,
only the parts that failed are run again; the fixes made for it can break checks that passed before, and
this run finds them. Its reds go into the normal fix queue.

### Rules

- `node scripts/release.mjs --check` says whether the deployed commit is tagged. Before your own
  deploy, run it: if the last deploy was not tagged, tag it first (the version it should have had).
- A deploy that fails its check on `:8000` and is rolled back gets no tag. A rollback to a tagged
  commit needs none.
- Never move or delete a pushed tag. A bad release is followed by a patch.
- Stable tags are never moved either: each promotion gets its own.
- The version in `Cargo.toml` is the crates' own, for packages ([packaging.md](packaging.md)); deploys
  do not change it.

## Installing the app (PWA)

The web app is an installable app (Mar, 2026-12-24): `web/manifest.webmanifest`, the icons in
`web/icons/` (SVG sources; `node scripts/make-pwa-icons.mjs` draws the PNGs), the service worker
`web/sw.js` and its registration `web/pwa.js`. There is no install button of our own; the
browser's is the way in.

- **Where the servers are.** On chug (an Incus container bridged onto the LAN) `:8000` and `:8001` are
  systemd user services, `marcam-server-8000` and `marcam-server-8001`, each running
  `python3 scripts/serve.py <port> . --bind 0.0.0.0 --isolated` from the `marcam-serve` and
  `marcam-serve-8001` worktrees. The same `serve.py` stamps the worker's release and serves the manifest's
  MIME type there. Addresses: `localhost` (on chug), `chug.home` and `192.168.50.133` (the LAN).
- **From `localhost:8000`** (Chrome, Edge, on chug itself): open <http://localhost:8000/web/>, then the install
  icon at the right of the address bar (or the menu: *Cast, save and share*, *Install marcam*). `localhost`
  counts as a secure context, so plain http works. The installed app is that origin: it uses `:8000`'s
  server and shows its release in the corner. Install from `:8001` for a stable one; the two are separate
  apps (a different origin each).
- **From another machine** (LAN): `http://chug.home:8000/web/` or `http://192.168.50.133:8000/web/` is *not*
  a secure context: no service worker and no install. **Installing over the LAN needs HTTPS**, so chug
  also serves the same two checkouts over TLS: **<https://chug.home:8443/web/>** (the checkout of `:8000`,
  the bleeding edge) and **<https://chug.home:8444/web/>** (the checkout of `:8001`, stable: it has the app
  only after the next stable promotion). `https://192.168.50.133:8443/web/` works too. Each https address is
  a different origin, so its install is a separate app from the http one.
- **HTTPS on chug.** `scripts/serve.py ... --cert FILE --key FILE` serves over TLS (both or neither; the
  handshake runs in the connection's own thread). The certificates are made with `openssl` in
  `~/ClaudeCode/marcam-ca/` (outside every repo, mode 0700, **never committed**): `ca.key` and `ca.crt` are
  a local certificate authority ("marcam chug local CA", ten years); `server.crt`/`server.key` are the
  server certificate for `chug.home`, `chug`, `localhost`, `192.168.50.133` and `127.0.0.1` (valid
  825 days, to 2029-03-28; to renew, sign `server.csr` again with the CA: `openssl x509 -req -in server.csr
  -CA ca.crt -CAkey ca.key -CAcreateserial -days 825 -sha256 -extfile ext.cnf -out server.crt`, then restart
  the two units). Three more systemd user services, beside the plain `:8000`/`:8001` ones, which are not
  changed: `marcam-server-8443` and `marcam-server-8444` (the same command with `--cert`/`--key`, from the
  `marcam-serve` and `marcam-serve-8001` worktrees: they need a checkout whose `scripts/serve.py` has the
  options, so they are started after the deploy that brings them) and `marcam-ca-8442`, a plain-http server
  of one folder, `~/ClaudeCode/marcam-ca/public/`, holding only the public root certificate.
- **Trusting the certificate, once per device.** Download <http://chug.home:8442/marcam-ca.crt> (or
  `http://192.168.50.133:8442/marcam-ca.crt`) and install it as a trusted root *only on a device you own*:
  - *Windows (Chrome, Edge)*: double-click the file, *Install Certificate*, *Current User*, *Place all
    certificates in the following store*, *Trusted Root Certification Authorities*, Finish, accept the
    warning. Restart the browser.
  - *Android (Chrome)*: Settings, Security (and privacy), More security settings, Encryption and
    credentials, *Install a certificate*, *CA certificate*, *Install anyway*, pick the file. Then open the
    https address and use *Install app* in Chrome's menu.
  - *Linux Chrome*: Settings, Privacy and security, Security, Manage certificates, Authorities, Import.
  Whoever holds the CA's key could make a certificate for any site this device trusts: keep `ca.key`
  where it is, and remove the root from a device by deleting it in the same place.
- **How it stays current.** `web/sw.js` is network-first for every same-origin file with
  `cache: "no-cache"` (the server's `Cache-Control` does not matter): online, a load always shows what
  the server has, and the copy kept is replaced; the kept copy answers only when the network fails. Its
  cache is named `marcam-<git describe>`: `scripts/serve.py` swaps `__BUILD__` in `/web/sw.js` for the
  checkout's `git describe --tags --always`, so every deploy is a new worker (installed at the next load,
  taking over at once), which fetches the shell again and deletes the other `marcam-*` caches. A server
  that does not stamp it (a plain static server) uses one cache, `marcam-dev`, kept fresh the same way.
  The shell list in `sw.js` (`SHELL`) must name every `web/*.js`, the CSS, the fonts and `web/gpu/`:
  `web/tests/pwa.test.mjs` fails when a new file is missing from it.
- **A deploy changes nothing here**: `web/pkg` is still copied as [below](#deploying-to-port-8000); the worker keeps `pkg/marcam.js`
  and `pkg/marcam.wasm` (not the optional `openscad`, `marcam_step` and `marcam_sc` modules, which are
  kept the first time they are used). Rolling back is the same as before.
- To uninstall or clear a stale worker while developing: DevTools, Application, Service workers,
  Unregister, and Storage, Clear site data. The tests' pages open with `?testNoSW` so the worker never
  sits between a test and the app; `pwa_eye.mjs` is the one that runs with it.

## Deploying to port 8000

Where everything lives on chug (Linux; all under `~/ClaudeCode`, beside the main clone `marcam`):

| What | Path |
| --- | --- |
| `:8000`'s checkout (a worktree of the main clone, detached at the deployed commit, kept clean) | `marcam-serve` |
| `:8001`'s checkout (the stable one) | `marcam-serve-8001` |
| the deploy script | `marcam-deploy.sh` (outside the repo) |
| the previous `web/pkg`, for a rollback | `marcam-serve-pkg-prev` |
| the engine build cache for deploys (its own `CARGO_TARGET_DIR`) | `target-serve` |
| the test lock | `pc-test-lock/pc-test-lock.sh` |
| the nightly's checkout, and its logs | `marcam-nightly`, `marcam-nightly-logs` |
| the systemd units | `~/.config/systemd/user/marcam-*.service` and `*.timer` |
| the local certificate authority and the HTTPS servers' certificate (never committed; [Installing the app](#installing-the-app-pwa)) | `marcam-ca` |

`:8000` serves `marcam-serve` with `scripts/serve.py` (`Cache-Control: no-cache`, so a browser never runs
stale JavaScript). It serves the files on disk: a deploy swaps files, and the server keeps running
(three.js is among them, `web/vendor/`: the checkout brings it, and the page asks no other server). It
also answers `/web/version.txt` with `git describe --tags --always` of its checkout, asked again at most
every 5 s, which the app shows in its lower right corner: after the deploy `v1.4.0-1-gabc1234` (the commit
past the last tag), once `release.mjs` has tagged it `v1.4.1`. `:8001` shows its stable tag the same way.
(`marcam-serve` is a worktree of the main clone, not of yours: `release.mjs` fetches each tag it pushes
into the server's checkout, so the corner says it within 5 s.) Both servers run with `--isolated` (since
the in-step merge, 2026-12-09): the server also sends COOP/COEP headers (the page cross-origin isolated:
SharedArrayBuffer, so plans are shared by the workers in step); without it the app plans on one worker.
They bind `0.0.0.0`, so Mar reaches them from other machines.

The deploy is a script, `sh ~/ClaudeCode/marcam-deploy.sh [<ref>]` (default: the newest `v*` tag; give a
commit or tag to deploy another). It does, in `marcam-serve`:

1. refuses if `git status` is not clean;
2. fetches, then keeps a copy of the current `web/pkg` in `marcam-serve-pkg-prev` (the rollback);
3. checks out the ref detached, and builds `marcam-wasm` (`release-wasm` profile, `CARGO_TARGET_DIR=target-serve`);
4. copies `marcam.wasm` and `marcam.js` into `web/pkg` straight after the checkout, and runs
   `node scripts/pkg-check.mjs` (it fails if `web/pkg` is not this commit's engine: a stale wrapper or
   wasm once let a test pass without the change it tested);
5. says `deployed <git describe> to :8000`.

It leaves `web/pkg/openscad`, `marcam_step.wasm` and `marcam_sc.wasm` alone, as they are not in git and nothing
puts them back (`sh scripts/get-openscad.sh` fetches OpenSCAD again). **If STEP import or the SolidCraft
module changed, build it yourself** (`sh scripts/build-step-wasm.sh`) and copy the result into
`marcam-serve/web/pkg`: the script does not. The server keeps running; restart it only if
`scripts/serve.py` itself changed (`systemctl --user restart marcam-server-8000`, and say so: the gap is
seconds; `marcam-server-8443` runs the same file from the same checkout, so restart it too, and
`marcam-ca-8442`, which runs it on the certificate's folder).
`https://chug.home:8443/web/` serves the same files as `:8000`, so the deploy reaches it with no step of
its own.

What `serve.py` serves: from a checkout (a directory with `web/index.html`) only `web/`, `examples/` and
`tests/fixtures/`, with `/` sent on to `/web/`; never a path with a part that starts with a dot (`.git`),
never a folder's listing. A directory that is not a checkout (the certificate's folder, port 8442) is
served whole, less dot paths and listings: `/marcam-ca.crt` as before.

Then run the user-eye check against `:8000`, through the test lock; if OpenSCAD parts could be affected, also
`node web/tests/scad_eye.mjs --url http://127.0.0.1:8000/web/`.

To roll back: in `marcam-serve`, `git checkout --detach <previous commit>` and put `marcam-serve-pkg-prev`'s files
back into `web/pkg`.

### Ports 8000 and 8001 always run

Mar uses both directly. Never stop either, never run tests or probes on their ports, never edit their
checkouts except to deploy or promote. A thread never ends its work, or its session, with either down
(Mar, 2026-12-04: they were left down when the usage ran out, and he could not start them).

On chug they are **systemd user services**, `marcam-server-8000.service` and `marcam-server-8001.service`
(`~/.config/systemd/user/`), enabled, `Restart=always` with `RestartSec=3`, running
`python3 scripts/serve.py <port> . --bind 0.0.0.0 --isolated` in `marcam-serve` and `marcam-serve-8001`. Lingering is on
for the user, so they start at boot without anyone logged in, and one that dies is started again 3 s later.
There is no watchdog script and no "deploying" marker file (the Windows PC had both until 2026-12-21).

```bash
systemctl --user status marcam-server-8000 marcam-server-8001      # both should be active (running)
systemctl --user start marcam-server-8000                          # if one is down (8001 the same)
journalctl --user -u marcam-server-8000 -n 50                      # its log
```

Never start them as children of your own shell: they end with it. The units are the one way.

The HTTPS servers and the certificate's server ([Installing the app](#installing-the-app-pwa)) are units of
the same kind and are left alone in the same way; tests never use their ports either:

| Unit | Port | Serves | State (checked 2026-12-24) |
| --- | --- | --- | --- |
| `marcam-server-8443` | 8443, HTTPS | `marcam-serve`, the same checkout as `:8000` | enabled, running (v12.2.0) |
| `marcam-server-8444` | 8444, HTTPS | `marcam-serve-8001`, the same checkout as `:8001` | installed, not enabled or started: the stable checkout (v12.0.0) has no `--cert`/`--key` in its `scripts/serve.py` yet |
| `marcam-ca-8442` | 8442, plain http | `~/ClaudeCode/marcam-ca/public/`, the root certificate only | enabled, running |

### The nightly starts on chug

(2026-12-08: GitHub's crons and the cloud's scheduled tasks fire hours late, so neither starts the nightly.)
The systemd user timer `marcam-nightly.timer` fires daily at 09:17 UTC (2:17 AM Denver) and starts
`marcam-nightly.service`, which runs `~/ClaudeCode/marcam-nightly.sh`. That wrapper brings its own checkout,
`~/ClaudeCode/marcam-nightly` (detached; nobody works in it), to `origin/main`'s head, then runs
`sh scripts/nightly-pc.sh` there. That runs `scripts/nightly-tag.sh` in a hold of the test lock (holder `nightly`): the
next `full-<n>`, GitHub's full run on it ([testing.md](testing.md)). If no run has started 15 minutes later
(exit 3), it starts chug's own full run on that commit (`scripts/pc-full.mjs`, its own hold). It runs whether
or not a Claude session is up. Its log is `~/ClaudeCode/marcam-nightly-logs/<date>.log`, and each night adds a line to
`marcam-nightly-logs/last` saying how it ended.

`marcam-cleanup.timer` (daily) runs `marcam-cleanup.sh`: it deletes the test runs' leftovers in `/tmp`
(`marcam-e2e-*`, `marcam-web-*`, `marcam-*-profile*`, over a day old), `timings/` files over 30 days old and nightly logs over 60.

On the PC a desktop-app scheduled task, "marcam nightly check" (3:00 AM), sent the bug-fix thread's session a
message; this app on chug has no scheduled task (checked 2026-12-24), so a thread reads `last` and the run itself
(`node scripts/full-suite.mjs`, or `pc-full.mjs --status`), fixes the reds and reports. To try the nightly without a tag: `sh scripts/nightly-pc.sh --dry-run` (from `marcam-nightly`), which does
everything but the tag's push and the full run, and logs to `<date>-dry.log`. To run it now:
`systemctl --user start marcam-nightly.service`; `systemctl --user list-timers` shows the next firing.

## Promoting to port 8001

What `:8001` is, and its tags: [Stable: port 8001](#stable-port-8001). When GitHub's full run (the nightly, a tag
`full-<n>` on `main` pushed from chug at 2:17 AM Denver, or any other tag `full-*`, [testing.md](testing.md)) has every gating job green on a commit that is on `main`:

1. Both of these on that commit (Mar, 2026-12-04):
   - **GitHub's full run**, every gating job: `node scripts/full-suite.mjs --run <id>` exits 0 and says
     the commit it ran on (Windows' e2e, usereye and stress on GitHub are monitors, and a red that was red on the
     current stable too is pre-existing: neither blocks, [testing.md](testing.md));
   - **the GPU part** on chug: `node scripts/gpu-part.mjs --status <commit>` exits 0. Not run on it yet:
     run it, on that commit (`node scripts/gpu-part.mjs` in a clean checkout of it).

   Or, in place of GitHub's run (Mar, 2026-12-06: "start the full run on my PC now. if good, push as
   stable"): **the local full run** (then on the PC, now chug) on that commit, every part (the GPU part's among them): `node
   scripts/pc-full.mjs --status <commit>` exits 0 ([testing.md](testing.md); v2.0.0 was promoted so). A
   red that GitHub's run of the same commit shows and the PC's did not is fixed as any other, and said.
   Promote exactly that commit, not a later `main`. The monitor jobs' reds are queued and fixed like any
   other.
2. Build the engine at that commit in your own clone.
3. Keep a copy of `marcam-serve-8001`'s `web/pkg` (the rollback), then check out the commit there and
   copy the new engine in, as for `:8000` above (`web/pkg/openscad` and `marcam_step.wasm` kept).
4. Check that `:8001` serves it: its files are the commit's, and the core path passes
   (`node web/tests/usereye.mjs --fast --url http://127.0.0.1:8001/web/`).
5. `node scripts/release.mjs stable`, then report the commit, the tag and the run's link.
6. The first promotion of a commit that has v12.2.0's `scripts/serve.py` (`--cert`, `--key`): start the
   stable checkout's HTTPS server, `systemctl --user enable --now marcam-server-8444`, and check
   <https://chug.home:8444/web/> answers. `:8001`'s own unit needs a restart only if `scripts/serve.py`
   changed since the stable before (say so: the gap is seconds).

A run that is red in a gating job (not pre-existing), or a GPU part that failed or was not run, promotes nothing; a monitor
job's red is queued and does not hold it back. After a reboot both start by themselves (systemd, above).

## Refreshing the media

The README's pictures and GIFs (`docs/media/`) are regenerated from the real app by
`scripts/media.mjs`, as a step of **each stable release** (after the promotion above, before the tag's
notes are written), and whenever a change alters what a picture shows. Docs only: the script changes no
engine, app or test code.

1. Build the engine in a clean checkout of the commit: `sh scripts/build-wasm.sh`. ffmpeg must be installed.
2. Run it inside chug's test lock (it starts its own server on a free port, never 8000 or 8001, and a
   headless Chrome): `bash ~/ClaudeCode/pc-test-lock/pc-test-lock.sh media -- node scripts/media.mjs`.
   `--list` names the captures and the files each writes; `--only knob,flowline` runs some; `--out <dir>`
   writes elsewhere to look first.
3. Look at every file (a blank 3D view or a stale label is a failed capture, not a picture). GIFs stay under
   3 MB each and PNGs a few hundred KB.
4. Commit `docs/media/` with the README change.

Captures run in software GL (Material left as coloured tiles), so they do not depend on the GPU, which the
llm-server shares. The two that need the sharp GPU views, the Material left overcut and Surface finish,
run only with `--exact`, when the GPU has about 1 GB free ([gpu.md](gpu.md)). Every capture is taken in the light
theme, whatever the host's own is. Only public parts from this
repository are shown (`examples/`, `tests/fixtures/`), never anything from `fixtures-local`.
