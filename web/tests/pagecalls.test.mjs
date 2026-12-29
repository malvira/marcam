// The limits on a browser test's page calls (pagecalls.mjs), against a made-up browser: no browser, no GPU.
//   node web/tests/pagecalls.test.mjs
import { pageCalls } from "./pagecalls.mjs";

let failed = 0;
const check = (name, ok, detail = "") => {
  if (!ok) failed++;
  console.log(`${ok ? "ok  " : "FAIL"}  ${name}${ok ? "" : `  (${detail})`}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** A browser's end of the connection: `answer(msg)` gives a result, or undefined for none. */
function made(answer, opts = {}) {
  const ws = { readyState: 1, send: (t) => { const m = JSON.parse(t); setTimeout(() => { const result = answer(m, ws); if (result !== undefined) ws.onmessage({ data: JSON.stringify({ id: m.id, result }) }); }, 1); } };
  const page = pageCalls(ws, { capMs: 60, probeMs: 40, state: "STATE", ...opts });
  page.attach("s1");
  return { ws, page };
}
const why = (p) => p.then(() => "answered", (e) => e.message);
const isState = (m) => m.params.expression === "STATE";
const said = { result: { value: "planning" } };

{
  const { page } = made((m) => ({ ok: m.method }));
  const r = await page.send("Page.enable", {}, "s1");
  await sleep(100);
  check("an answered call: its result, nothing given up", r.ok === "Page.enable" && page.lost === null);
}
{
  const { page } = made((m) => (m.method === "Browser.getVersion" ? {} : isState(m) ? said : undefined));
  const both = await Promise.all([why(page.send("Runtime.evaluate", { expression: "await  engine()" }, "s1")), why(page.send("Runtime.evaluate", { expression: "other" }, "s1"))]);
  check("the page answers, the call waits in vain: said, with what the page is doing", /Runtime.evaluate await engine\(\): the page answers.*planning/.test(both[0]) && both[1] === both[0], both.join(" | "));
  const t0 = Date.now();
  const later = await why(page.send("Page.enable", {}, "s1"));
  check("every later call fails at once with the same", later === both[0] && Date.now() - t0 < 30, later);
  check("a question still goes through", (await page.look()) === "planning");
  page.reset();
  check("after a reset calls are asked again", page.lost === null && /no answer/.test(await why(page.send("Page.enable", {}, "s1"))));
}
{
  // (busy until its script is ended; what was asked is then answered with an error, which is not what is said)
  let busy = true, first = null;
  const { page, ws } = made((m) => {
    if (m.method === "Browser.getVersion") return {};
    if (m.method === "Runtime.terminateExecution") { busy = false; ws.onmessage({ data: JSON.stringify({ id: first, error: { message: "Execution was terminated" } }) }); return {}; }
    if (!isState(m)) first ??= m.id;
    return !busy && isState(m) ? said : undefined;
  });
  const e = await why(page.send("Runtime.evaluate", { expression: "for (;;);" }, "s1"));
  check("a busy page: told from a dead one by ending its script", /the page was busy: a script in it ran on and on/.test(e), e);
}
{
  const { page } = made((m) => (m.method === "Browser.getVersion" ? {} : undefined));
  const e = await why(page.send("Page.enable", {}, "s1"));
  check("a dead page, the browser answering", /the page is dead/.test(e), e);
}
{
  const { page, ws } = made(() => undefined);
  const p = why(page.send("Page.enable", {}, "s1"));
  ws.onmessage({ data: JSON.stringify({ method: "Inspector.targetCrashed", params: {}, sessionId: "s1" }) });
  check("a page that crashed: at once", (await p) === "the page crashed", await p);
}
{
  const { page } = made(() => undefined, { exited: () => null });
  const e = await why(page.send("Page.enable", {}, "s1"));
  check("a browser that does not answer", /the browser does not answer/.test(e), e);
}
{
  const { page, ws } = made(() => undefined, { capMs: 5000, exited: () => "its process ended: SIGKILL" });
  const p = why(page.send("Page.enable", {}, "s1"));
  ws.readyState = 3;
  ws.onclose();
  const e = await p, later = await why(page.send("Page.enable", {}, "s1"));
  page.reset();
  const after = await why(page.send("Page.enable", {}, "s1"));
  check("a browser gone: at once, with how it ended, also after a reset", [e, later, after].every((x) => /the browser is gone \(its process ended: SIGKILL\)/.test(x)), [e, later, after].join(" | "));
}
{
  const { page } = made(() => undefined, { capMs: 5000 });
  const p = why(page.send("Page.enable", {}, "s1"));
  page.giveUp("still going after 45 min");
  check("given up by the test: what waits ends with its reason", (await p) === "still going after 45 min");
}
{
  // (between two calls: the next one fails with the page given up, not before)
  const { page, ws } = made(() => undefined, { capMs: 5000 });
  ws.readyState = 3;
  ws.onclose();
  const e = await why(page.send("Page.enable", {}, "s1"));
  check("a browser gone between calls: given up by the time the next call fails", /the browser is gone/.test(e) && page.lost !== null, e);
}
{
  // (a page crashed while it was being found out why it did not answer, and a new one opened)
  const asked = [];
  const { page, ws } = made((m) => {
    asked.push([m.sessionId, m.method]);
    return m.sessionId === "s2" || m.method === "Browser.getVersion" ? (isState(m) ? said : {}) : undefined;
  });
  const p = why(page.send("Runtime.evaluate", { expression: "old" }, "s1"));
  await sleep(80);
  ws.onmessage({ data: JSON.stringify({ method: "Inspector.targetCrashed", params: {}, sessionId: "s1" }) });
  const e = await p;
  page.reset();
  page.attach("s2");
  const fresh = await why(page.send("Page.enable", {}, "s2"));
  await sleep(200);
  check("a new page is left alone by what was being found out of the old one", e === "the page crashed" && fresh === "answered" && page.lost === null && !asked.some(([s, m]) => s === "s2" && m !== "Page.enable"), JSON.stringify([e, fresh, page.lost?.message, asked]));
}
console.log(failed ? `${failed} failed` : "all passed");
process.exit(failed ? 1 : 0);
