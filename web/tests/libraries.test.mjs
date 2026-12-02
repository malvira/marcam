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

// the engine's commands that read the person's libraries, and where their options are
const reads = [];
const fns = [...rust.matchAll(/pub fn ([a-z_0-9]+)\(([^)]*)\)/g)];
fns.forEach((m, i) => {
  const body = rust.slice(m.index, fns[i + 1]?.index ?? rust.length);
  const call = /libraries\(&([a-z_]+)\)/.exec(body);
  if (!call) return;
  const params = m[2].split(",").map((p) => p.trim().split(":")[0].trim()).filter(Boolean);
  // (else the options parsed first into a value of their own: `serde_json::from_str(opts)`)
  const parsed = /serde_json::from_str[^(]*\((?:if )?([a-z_]+)/.exec(body)?.[1];
  const named = params.includes(call[1]) ? params.indexOf(call[1]) : params.indexOf(parsed);
  reads.push({ cmd: camel(m[1]), at: named });
});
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
console.log(`${reads.length} engine commands read the person's libraries; each gets them (${[...list].filter((c) => reads.some((r) => r.cmd === c)).length} by WITH_LIBRARIES)`);
