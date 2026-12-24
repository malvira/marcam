// B5: a doc that names a repo path or script that does not exist fails the fast gate.
//   node scripts/check-doc-paths.mjs [--list]
// Scans README.md, CLAUDE.md, CONTRIBUTING.md, AGENTS.md, docs/**/*.md and adapters/**/*.md for
// (a) markdown links to relative paths (resolved from the doc's folder) and
// (b) backticked repo paths (resolved from the repo root): they start with a top-level folder of
// the repo or end in a known extension. A :line suffix, a #anchor and a ?query are dropped; a path
// with * is a glob that must match at least one file. "Exists" means tracked by git (so a path that
// is only on one machine, or only built, does not pass here and fail in CI). Fenced code blocks are
// not scanned (shell sessions, sample output). No dependencies.
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { dirname, join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TOP = ["crates/", "web/", "scripts/", "docs/", "examples/", "tests/", "adapters/", "skills/", ".github/"];
const EXT = /\.(rs|mjs|js|sh|py|md|json|toml)$/;

// Intended non-existent paths: [regex over the normalised path, reason]. Keep it small.
const ALLOW = [
  [/^(target|target-prof)\//, "build output, not tracked"],
  [/^(web\/pkg|pkg)(\/|$)/, "built by scripts/build-wasm.sh, not tracked"],
  [/^tests\/local\//, "local-only test parts, gitignored"],
  [/^web\/tests\/(out|screenshots)\//, "test output, gitignored or generated per run"],
  [/^timings\//, "written by check.sh at run time, gitignored"],
  [/fixtures-local/, "Mar's local fixtures, outside the repo"],
  [/^(~|\$HOME|\/)/, "absolute or home-directory path on a machine, not the repo"],
  [/^crates\/(theme|look|craft-plugin)\//, "SolidCraft's own crates (docs/THIRD-PARTY.md, docs/adapters/solidcraft.md, architecture.md), not in this repo"],
  [/^(plugin|view|toolpaths|tools|claude_desktop_config)\.json$|^name\.marcam\.toml$/, "files inside a plugin zip, a saved project or a user's config, named by their kind, not repo files"],
  [/^(perf-assessment|matleft-cpu-stragglers|matleft-combined)\//, "notes kept beside the checkout / on chug, outside the repo"],
  [/^tests\/firmware-timing$/, "programs on the survey branch (docs/profiles.md), not on main"],
  [/^(marcam-deploy\.sh|marcam-cleanup\.sh|pc-test-lock\/)/, "chug's deploy, cleanup and test-lock scripts, outside the repo (docs/release.md)"],
  [/^https?:|^[a-z]+:\/\//, "URL"],
];

const tracked = new Set(execFileSync("git", ["ls-files", "-z"], { cwd: root, maxBuffer: 1 << 28 }).toString().split("\0").filter(Boolean));
const dirs = new Set();
for (const f of tracked) for (let d = posix.dirname(f); d !== "."; d = posix.dirname(d)) dirs.add(d);
// A path under crates/, web/, scripts/, docs/, examples/, adapters/, skills/ or .github/ is found at
// the repo root only. Any other is found as the tail of a tracked path: the docs write crate-relative
// names (`tests/fast/golden.rs`, `strategy/parting.rs`, `gpu/exact.js`) for files under crates/*/ or web/.
const all = [...tracked, ...dirs];
const tails = new Set();
for (const f of all) { const parts = f.split("/"); for (let i = 0; i < parts.length; i++) tails.add(parts.slice(i).join("/")); }
const ROOTED = ["crates/", "web/", "scripts/", "docs/", "examples/", "adapters/", "skills/", ".github/"];
const exists = (p) => { const q = p.replace(/\/$/, ""); return ROOTED.some((r) => q.startsWith(r)) ? tracked.has(q) || dirs.has(q) : tails.has(q); };
const globRe = (g) => new RegExp("^" + g.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*\*\//g, "(?:.*/)?").replace(/\*\*/g, ".*").replace(/\*/g, "[^/]*").replace(/\?/g, "[^/]") + "$");
const globHit = (g) => { const re = globRe(g.replace(/^\*\*\//, "")); for (const f of all) { const parts = f.split("/"); for (let i = 0; i < parts.length; i++) if (re.test(parts.slice(i).join("/"))) return true; } return false; };

const docs = ["README.md", "CLAUDE.md", "CONTRIBUTING.md", "AGENTS.md"].filter((f) => existsSync(join(root, f)));
const walk = (d) => {
  for (const n of readdirSync(join(root, d))) {
    const p = posix.join(d, n);
    if (statSync(join(root, p)).isDirectory()) walk(p);
    else if (n.endsWith(".md")) docs.push(p);
  }
};
for (const d of ["docs", "adapters"]) if (existsSync(join(root, d))) walk(d);

let checked = 0;
const bad = [];
const check = (doc, line, raw, norm) => {
  if (ALLOW.some(([re]) => re.test(norm) || re.test(raw))) return;
  checked++;
  if (norm.includes("*") ? globHit(norm) : exists(norm)) return;
  bad.push(`${doc}:${line}: ${raw} (looked for ${norm})`);
};
const clean = (s) => s.replace(/[?#].*$/, "").replace(/:\d+(-\d+)?(:\d+)?$/, "");

for (const doc of docs) {
  let fence = false;
  readFileSync(join(root, doc), "utf8").split("\n").forEach((text, i) => {
    if (/^\s*(```|~~~)/.test(text)) { fence = !fence; return; }
    if (fence) return;
    const line = i + 1;
    // (a) [text](target): relative, not a URL, mailto or bare anchor
    for (const m of text.matchAll(/\]\(\s*<?([^)\s>]+)/g)) {
      const t = m[1];
      if (/^([a-z][a-z0-9+.-]*:|#|\/\/)/i.test(t)) continue;
      const p = clean(t);
      if (!p) continue;
      check(doc, line, t, p.startsWith("/") ? p.slice(1) : posix.normalize(posix.join(posix.dirname(doc), p)));
    }
    // (b) `path`: a repo path, with no spaces
    for (const m of text.matchAll(/`([^`\s]+)`/g)) {
      const raw = m[1];
      if (/^[a-z][a-z0-9+.-]*:\/\//i.test(raw)) continue;
      const p = clean(raw.replace(/^\.\//, ""));
      if (!/^[\w.\-@/*~$]+$/.test(p) || p.includes("..")) continue;
      if (!(TOP.some((t) => p.startsWith(t)) || EXT.test(p))) continue;
      // a file-name pattern (".marcam.json", ".sh", "*.rs") names a kind of file, not a file
      if (/^\*?\.[\w.]*$/.test(p) || p.startsWith("*.")) continue;
      check(doc, line, raw, p);
    }
  });
}

if (process.argv.includes("--list")) for (const [re, why] of ALLOW) console.log(`allow ${re}: ${why}`);
console.log(`${checked} doc path references checked in ${docs.length} docs`);
if (bad.length) {
  for (const b of bad) console.log(`FAIL ${b}`);
  console.log(`FAIL ${bad.length} doc path(s) do not exist: fix the doc, or (intended) allow it in scripts/check-doc-paths.mjs with a reason`);
  process.exit(1);
}
