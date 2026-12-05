// Tag a deploy: the commit :8000's checkout (marcam-serve) is at gets the next version, pushed to
// GitHub, where release.yml makes the release of it. Run it once the deploy is checked on :8000.
//
//   node scripts/release.mjs feature "Pockets open at the side"     0.4.2 -> 0.5.0
//   node scripts/release.mjs fix "Tool change of the Z1"            0.4.2 -> 0.4.3
//   node scripts/release.mjs stable                                 what :8001 serves, all green on the
//                                                                   full suite: the next major, 0.10.6 -> 1.0.0
//   node scripts/release.mjs --check     is the deployed commit tagged? (exit 1 when not)
//
// --dry-run says what it would do. --commit <sha> instead of the deployed commit. --serve <folder>
// (or MARCAM_SERVE) when marcam-serve is not beside this checkout. --first <version> for the first.
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const git = (args, o = {}) =>
  execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 26, stdio: ["pipe", "pipe", "pipe"], ...o }).trim();
const ok = (args) => {
  try { git(args); return true; } catch { return false; }
};
const die = (m, code = 1) => {
  console.error(`release: ${m}`);
  process.exit(code);
};

const words = [];
const opt = {};
for (let a = process.argv.slice(2); a.length; ) {
  const w = a.shift();
  if (w === "--check" || w === "--dry-run") opt[w] = true;
  else if (["--commit", "--serve", "--first"].includes(w)) opt[w] = a.shift() ?? die(`${w} needs a value`, 2);
  else if (w.startsWith("--")) die(`unknown option ${w}`, 2);
  else words.push(w);
}
const [kind, ...rest] = words;
const title = rest.join(" ").replace(/\s+/g, " ").trim();
if (!opt["--check"] && kind !== "stable" && (!["feature", "fix"].includes(kind) || !title))
  die('usage: node scripts/release.mjs feature|fix "what changed, in a line" [--dry-run]\n       node scripts/release.mjs stable [--dry-run]\n       node scripts/release.mjs --check', 2);

git(["fetch", "--quiet", "--tags", "origin", "+refs/heads/main:refs/remotes/origin/main"]);
const serve = opt["--serve"] ?? (kind === "stable" ? join(root, "..", "marcam-serve-8001") : process.env.MARCAM_SERVE ?? join(root, "..", "marcam-serve"));
let commit = opt["--commit"];
if (!commit) {
  try { commit = git(["-C", serve, "rev-parse", "HEAD"]); } catch { die(`no deployed checkout at ${serve} (--serve, or --commit)`); }
}
try { commit = git(["rev-parse", "--verify", `${commit}^{commit}`]); } catch { die(`${commit} is not in this clone nor on origin/main: push it to main first`); }
const short = commit.slice(0, 7);
if (!ok(["merge-base", "--is-ancestor", commit, "origin/main"])) die(`${short} is not on origin/main: releases are tagged on main`);

// the version tags, newest first
const versions = (args) => git(["tag", "--list", "v*", ...args]).split("\n")
  .map((t) => /^v(\d+)\.(\d+)\.(\d+)$/.exec(t)).filter(Boolean)
  .map((m) => ({ tag: m[0], n: m.slice(1).map(Number) }))
  .sort((a, b) => b.n[0] - a.n[0] || b.n[1] - a.n[1] || b.n[2] - a.n[2]);

const push = (tag, message) => {
  if (opt["--dry-run"]) {
    console.log(`\n${message}`);
    process.exit(0);
  }
  // (verbatim: the notes' headings start with #, which git would drop as comments)
  git(["tag", "--annotate", "--cleanup=verbatim", "--file=-", tag, commit], { input: message });
  try {
    git(["push", "--quiet", "origin", `refs/tags/${tag}`]);
  } catch (e) {
    git(["tag", "--delete", tag]);
    die(`the push failed and ${tag} was not made; another thread may have just taken it: run this again\n${e.stderr || e.message}`);
  }
  // (the server's checkout may be of another clone: the tag fetched into it, so the app's lower right
  // corner, its git describe, says this release at once and not the one before)
  try {
    execFileSync("git", ["-C", serve, "fetch", "--quiet", "origin", `+refs/tags/${tag}:refs/tags/${tag}`], { stdio: "pipe" });
  } catch (e) {
    console.error(`warning: ${tag} not fetched into ${serve}; its version shows once it fetches: ${String(e.stderr || e.message).trim()}`);
  }
};

// (Mar, 2026-12-03) every stable release is the next major version: v1.0.0, then v2.0.0, ...; features
// and fixes between them bump minor and patch on top of it. The commit gets vN.0.0 (the release, its
// notes: what CHANGELOG.md gained since the stable before) and stable-vN.0.0 (release.yml makes it the
// latest, no pre-release). A pushed tag is never moved: each promotion gets its own.
if (kind === "stable") {
  const already = git(["tag", "--list", "stable-v*", "--points-at", commit]).split("\n").filter(Boolean)[0];
  if (already) {
    console.log(`${short} is ${already} already`);
    process.exit(0);
  }
  const all = versions([]);
  const major = (all[0]?.n[0] ?? 0) + 1;
  const name = `v${major}.0.0`;
  const was = git(["tag", "--list", "stable-v*", "--sort=-creatordate"]).split("\n")[0];
  let notes = "";
  if (was) {
    const diff = git(["diff", "--unified=0", `${was}..${commit}`, "--", "CHANGELOG.md"]);
    const added = diff.split("\n").filter((l) => l.startsWith("+") && !l.startsWith("+++"))
      .map((l) => l.slice(1).trimEnd()).join("\n").replace(/\n{3,}/g, "\n\n").trim();
    const log = git(["log", "--no-merges", "--format=- %s (%h)", `${was}..${commit}`]);
    notes = [added, log && `Commits since ${was}:\n\n${log}`].filter(Boolean).join("\n\n");
  }
  const message = [`${name}: stable, the full suite all green`, notes].filter(Boolean).join("\n\n") + "\n";
  console.log(`${name} and stable-${name} at ${short}${was ? `, after ${was}` : ", the first stable"}${all[0] ? ` (the last version ${all[0].tag})` : ""}`);
  if (opt["--dry-run"]) {
    console.log(`\n${message}`);
    process.exit(0);
  }
  push(name, message);
  push(`stable-${name}`, `${name}: stable, the full suite all green\n`);
  console.log(`pushed ${name} and stable-${name}; its release: https://github.com/malvira/marcam/releases/tag/${name}`);
  process.exit(0);
}

const have = versions(["--points-at", commit])[0];
if (have) {
  console.log(`${short} is ${have.tag} already (a rollback to it needs no tag of its own)`);
  process.exit(0);
}
if (opt["--check"]) die(`${short} is deployed but has no tag: node scripts/release.mjs feature|fix "..."`);

const last = versions([])[0];
let next = opt["--first"] ?? "0.1.0";
if (last) {
  if (opt["--first"]) die(`there are versions already (${last.tag})`, 2);
  // versions go up along main: an older commit than the last release gets none
  if (!ok(["merge-base", "--is-ancestor", last.tag, commit]))
    die(`${last.tag} is not in ${short}: it is older than the last release (a rollback to an untagged commit stays untagged)`);
  const [a, b, c] = last.n;
  next = kind === "feature" ? `${a}.${b + 1}.0` : `${a}.${b}.${c + 1}`;
}
if (!/^\d+\.\d+\.\d+$/.test(next)) die(`${next} is not a version`, 2);
const tag = `v${next}`;

// the notes: what CHANGELOG.md gained since the last release, and the commits
let notes = "";
if (last) {
  const diff = git(["diff", "--unified=0", `${last.tag}..${commit}`, "--", "CHANGELOG.md"]);
  const added = diff.split("\n").filter((l) => l.startsWith("+") && !l.startsWith("+++"))
    .map((l) => l.slice(1).trimEnd()).join("\n").replace(/\n{3,}/g, "\n\n").trim();
  const log = git(["log", "--no-merges", "--format=- %s (%h)", `${last.tag}..${commit}`]);
  notes = [added, log && `Commits since ${last.tag}:\n\n${log}`].filter(Boolean).join("\n\n");
}
const message = [`${tag}: ${title}`, notes].filter(Boolean).join("\n\n") + "\n";

console.log(`${tag} (${kind}${last ? `, after ${last.tag}` : ", the first"}) at ${short}`);
push(tag, message);
console.log(`pushed ${tag}; its release: https://github.com/malvira/marcam/releases/tag/${tag}`);
