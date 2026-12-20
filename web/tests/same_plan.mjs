// The same project planned by the command line and in the browser: the same G-code, every line
// (indexed roughing's angles differed: the browser's workers looked for them over the part, the
// planner over 5 mm of bar past its ends too).
//
//   node web/tests/same_plan.mjs [project files ...]      (none: the reference projects below)
//
// Needs the command line built (cargo build --release -p marcam-cli; MARCAM_BIN names another).
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { denserStl, sleep, startApp, waitFor } from "./harness.mjs";
import { softwareGl } from "./gpu_guard.mjs";

softwareGl();

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1")), "../..");
const exe = process.env.MARCAM_BIN || join(root, "target", "release", process.platform === "win32" ? "marcam.exe" : "marcam");
if (!existsSync(exe)) {
  console.log(`FAIL  no command line at ${exe}: cargo build --release -p marcam-cli`);
  process.exit(1);
}
const dir = mkdtempSync(join(tmpdir(), "marcam-same-"));
const run = (args) => execFileSync(exe, args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });

/** A bladed part fine enough for the browser to share its angle search out among workers: the
 *  finned hub, denser; indexed roughing at six angles, a finish, a parting. */
function dense() {
  writeFileSync(join(dir, "dense_hub.stl"), denserStl(readFileSync(join(root, "tests", "fixtures", "finned_hub.stl")), 2));
  const file = join(dir, "dense.marcam.toml");
  writeFileSync(file, `schema_version = "0.2"
name = "dense"

[[models]]
id = "part"
name = "dense_hub.stl"
kind = "mesh"
file = "dense_hub.stl"
axis = "x"
translate = [-34.0, 0.0, 0.0]

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-3.175x12"

[[tools]]
number = 2
library = "makera-starter"
tool = "ball-2x12"

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [1, 2]

[setups.stock]
shape = "cylinder"
radius = 13.0
length = 60.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false

[[setups.operations]]
id = "op1"
type = "rough3d"
tool = 1
index_a = 0.0
x_range = [-34.0, -4.0]
y_range = [-12.0, 12.0]
stepover = 1.25
sample = 0.5
step_down = 1.6
floor = 4.0
leave_z = 0.25
leave_xy = 0.25
pattern = "adaptive"
index_count = 6
feed = 300.0
plunge_feed = 60.0

[[setups.operations]]
id = "op2"
type = "rotary_parallel"
tool = 2
pattern = "line"
x_range = [-8.0, -12.0]
stepover_mm = 1.0
sample_mm = 0.25
feed = 375.0
plunge_feed = 60.0

[[setups.operations]]
id = "op3"
type = "parting"
tool = 1
x = -34.0
stop_radius = 4.0
depth_per_rev = 0.3
feed = 180.0
plunge_feed = 60.0

[[setups.outputs]]
name = "dense"
title = "dense"
reset_a = false
operations = ["op1", "op2", "op3"]
`);
  const out = join(dir, "dense.marcam");
  run(["convert", file, "--bundle", out]);
  return out;
}

const given = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const projects = given.length
  ? given.map((f) => resolve(f))
  : [dense(), join(root, "examples", "knob", "knob.marcam.toml"), join(root, "examples", "knob", "knob_parting.marcam.toml"), join(root, "examples", "knob", "knob_indexed.marcam.toml")];
let bad = 0;
const app = await startApp();
const { js, S } = app;
try {
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "started", 120000);
  await js("window.confirm = () => true; true");
  for (const f of projects) {
    // the command line's: its files (a bundle's beside its parts)
    const out = mkdtempSync(join(dir, "cli-"));
    const cliOut = join(out, "nc");
    run(["run", f, "--out", cliOut]);
    const cli = Object.fromEntries(readdirSync(cliOut).filter((n) => n.endsWith(".nc")).map((n) => [n.replace(/\.nc$/, ""), readFileSync(join(cliOut, n), "utf8").replace(/\r\n/g, "\n")]));
    // the browser's
    await js("window.__r0 = window.__marcam.state.result; true");
    const open = join(out, basename(f));
    copyFileSync(f, open);
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [open], nodeId });
    await sleep(1500);
    await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.state.result !== window.__r0 && window.__marcam.planIdle() !== false"), `${basename(f)} planned`, 900000);
    await sleep(1000);
    const web = Object.fromEntries(JSON.parse(await js("JSON.stringify(window.__marcam.state.result.programs.map((p) => [p.name, p.gcode]))")).map(([n, g]) => [n, String(g).replace(/\r\n/g, "\n")]));
    for (const n of Object.keys(web)) {
      // (the command line names a setup's files with it when there are several)
      const c = cli[n] ?? Object.entries(cli).find(([k]) => k.endsWith(n))?.[1];
      const a = web[n].split("\n"), b = (c ?? "").split("\n");
      const k = a.findIndex((l, i) => l !== b[i]);
      const same = c != null && a.length === b.length && k < 0;
      console.log(`${same ? "PASS" : "FAIL"}  ${basename(f)}: ${n}: ${a.length} lines in the browser, ${c == null ? "none" : b.length} from the command line${same ? ", the same" : `; first differ at ${k + 1}: ${a[k]} | ${b[k]}`}`);
      if (!same) bad++;
    }
  }
} catch (e) {
  bad++;
  console.log("FAIL ", e.message.slice(0, 600));
} finally {
  await app.close();
}
console.log(bad ? `${bad} FAILED` : "ALL PASS");
process.exit(bad ? 1 : 0);
