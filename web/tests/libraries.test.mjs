// The person's tool libraries reach every engine command that reads the project's tools.
//
// (Mar: "X -90°: tool library "my-tools" is not loaded") a project with one of the person's own
// tools (their "My tools") failed every engine call the page made without their libraries:
// turning the part, picks, replacing a model. The engine reads `opts.libraries` in each
// command that resolves the project's tools; the page adds them to the commands on its list
// (WITH_LIBRARIES, web/app.js). Each such command is on that list, or its every call passes
// them itself.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const rust = readFileSync(join(root, "crates", "marcam-wasm", "src", "lib.rs"), "utf8");
const app = readFileSync(join(root, "web", "app.js"), "utf8");
const camel = (s) => s.replace(/_([a-z])/g, (_, c) => c.toUpperCase());

// the engine's commands that read the person's libraries (themselves, or by a helper that does:
// the setup's part for picks, a carried piece), and where their options are
const fns = [...rust.matchAll(/\n\s*(pub )?fn ([a-z_0-9]+)(?:<[^>]*>)?\(([^)]*)\)/g)].map((m, i, all) => ({ pub: !!m[1], name: m[2], params: m[3], body: rust.slice(m.index, all[i + 1]?.index ?? rust.length) }));
const readers = new Set(fns.filter((f) => f.name !== "libraries" && /libraries\(&[a-z_]+\)/.test(f.body)).map((f) => f.name));
for (let grew = true; grew; ) {
  grew = false;
  for (const f of fns) if (!readers.has(f.name) && [...readers].some((r) => new RegExp(`\\b${r}\\(`).test(f.body))) (readers.add(f.name), (grew = true));
}
const reads = [];
for (const f of fns) {
  if (!f.pub || !readers.has(f.name) || f.name === "libraries") continue;
  const params = f.params.split(",").map((p) => p.trim().split(":")[0].trim()).filter(Boolean);
  const call = /libraries\(&([a-z_]+)\)/.exec(f.body)?.[1];
  // (else the options parsed first into a value of their own: `serde_json::from_str(opts)`)
  const parsed = /serde_json::from_str[^(]*\((?:if )?([a-z_]+)/.exec(f.body)?.[1];
  reads.push({ cmd: camel(f.name), at: params.includes(call) ? params.indexOf(call) : params.indexOf(parsed) });
}
assert.ok(reads.length >= 15, `found only ${reads.length} commands that read the libraries`);

const list = new Set(JSON.parse(/const WITH_LIBRARIES = new Set\((\[[^\]]*\])\)/.exec(app)[1]));
// the page's calls of a command (engine, engineOn), each with its own text
const web = readdirSync(join(root, "web")).filter((f) => f.endsWith(".js")).map((f) => readFileSync(join(root, "web", f), "utf8")).join("\n");
const callsOf = (cmd) => web.split("\n").filter((l) => new RegExp(`engine(?:On)?\\([^)]*"${cmd}"`).test(l));
const bad = [];
for (const { cmd, at } of reads) {
  if (list.has(cmd)) {
    // (added as the second argument: that must be where the command takes its options)
    if (at !== 1) bad.push(`${cmd}: on WITH_LIBRARIES, but its options are argument ${at + 1}`);
    continue;
  }
  const calls = callsOf(cmd);
  const without = calls.filter((l) => !/librar/.test(l));
  if (without.length) bad.push(`${cmd}: reads the project's tools, not on WITH_LIBRARIES, and called without the libraries: ${without.map((l) => l.trim().slice(0, 120)).join(" | ")}`);
}
assert.deepEqual(bad, [], bad.join("\n"));
console.log(reads.filter((r) => !list.has(r.cmd)).map((r) => r.cmd + " (" + callsOf(r.cmd).length + " calls)").join(", "));
console.log(`${reads.length} engine commands read the person's libraries; each gets them (${[...list].filter((c) => reads.some((r) => r.cmd === c)).length} by WITH_LIBRARIES)`);
