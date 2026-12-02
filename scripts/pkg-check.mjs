// Whether web/pkg (the engine the page loads) was built from this checkout: its wrapper the
// source's, its wasm newer than the engine's sources. Exit 1, saying why, if not. Run before a
// deploy (docs/release.md); the test harness checks the same before serving the app.
//   node scripts/pkg-check.mjs [checkout]
import { resolve } from "node:path";
import { stalePkg } from "../web/tests/harness.mjs";

const why = stalePkg(resolve(process.argv[2] || "."));
console.log(why ? `STALE ENGINE: ${why}` : "web/pkg is this checkout's engine");
process.exit(why ? 1 : 0);
