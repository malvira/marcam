// A command that uses the GPU (cargo test -p marcam-gpu), under web/tests/gpu_guard.mjs's lock
// and watch:
//   node scripts/gpu-run.mjs <command> [arguments ...]
import { spawn } from "node:child_process";
import { basename } from "node:path";
import { gpuGuard, onGpu } from "../web/tests/gpu_guard.mjs";

// (a script run by node starts a browser; cargo and the rest draw by themselves)
await gpuGuard({ native: !/^node(\.exe)?$/.test(basename(process.argv[2] || "")) });
// (a browser test started by the command: the lock is this one's)
const child = onGpu(spawn(process.argv[2], process.argv.slice(3), { stdio: "inherit", env: { ...process.env, MARCAM_GPU_LOCKED: "1" } }));
child.on("error", (e) => {
  console.log(`FAIL  ${e.message}`);
  process.exit(1);
});
child.on("exit", (code) => process.exit(code ?? 1));
