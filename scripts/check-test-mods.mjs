// A test file that is in no test binary is never run, and nothing says so: a test binary of several
// files (crates/*/tests/<name>/main.rs, each file beside it a module: `mod <file>;`) must name every
// .rs file beside its main.rs, and name none that is not there. In the fast gate (under a second).
//   node scripts/check-test-mods.mjs
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const bad = [];
let binaries = 0;
let files = 0;
for (const crate of readdirSync(join(root, "crates"))) {
  const tests = join(root, "crates", crate, "tests");
  if (!existsSync(tests)) continue;
  for (const name of readdirSync(tests)) {
    const main = join(tests, name, "main.rs");
    if (!statSync(join(tests, name)).isDirectory() || !existsSync(main)) continue;
    binaries++;
    const where = `crates/${crate}/tests/${name}`;
    // (`mod x;` on a line of its own; one taken in from elsewhere has `#[path = ...]` on the line before)
    const lines = readFileSync(main, "utf8").split(/\r?\n/);
    const mods = new Set();
    lines.forEach((l, i) => {
      const m = /^(?:pub(?:\([a-z]+\))? )?mod ([a-z0-9_]+);/.exec(l);
      if (m && !/^#\[path\b/.test(lines[i - 1] || "")) mods.add(m[1]);
    });
    const here = new Set(readdirSync(join(tests, name)).filter((f) => f.endsWith(".rs") && f !== "main.rs").map((f) => f.slice(0, -3)));
    files += here.size;
    for (const f of here) if (!mods.has(f)) bad.push(`${where}/${f}.rs is not in the test binary: add \`mod ${f};\` to ${where}/main.rs`);
    for (const m of mods) if (!here.has(m) && !existsSync(join(tests, name, m, "mod.rs"))) bad.push(`${where}/main.rs names \`mod ${m};\`, and there is no ${where}/${m}.rs`);
  }
}
for (const b of bad) console.log(`  ${b}`);
if (bad.length) {
  console.log(`FAIL ${bad.length} test file(s) not in their test binary`);
  process.exit(1);
}
console.log(`PASS every test file is in its test binary (${files} files in ${binaries} binaries)`);
