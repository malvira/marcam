// (probe, not committed) the exact programs built and first drawn by themselves soon after load
export async function run() {
  const { ExactStock } = await import("../gpu/exact.js");
  window.__marcam.exactOnSoftware = true;
  const t0 = performance.now();
  while (!ExactStock.warm && performance.now() - t0 < 30000) await new Promise((r) => setTimeout(r, 100));
  const began = Math.round(performance.now() - t0);
  const ok = ExactStock.warm ? await ExactStock.warm : false;
  return JSON.stringify({ began, done: Math.round(performance.now() - t0), ok, build: window.__marcam.exactBuildLog || null, warm: window.__marcam.exactWarmLog || null });
}
