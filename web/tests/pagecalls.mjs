// The DevTools connection of a browser test, no call on it waited for without end. A call the browser never
// answers (a script of the page running on and on, a page that crashed, a browser gone, or an engine call the page
// itself waits for in vain) held stress 4/4 of full-54 on Windows for two hours without a word: `waitFor`'s limit
// is looked at between calls only. Here each call has its limit; once one runs out, why is found and said, the page
// is given up, and every later call of what was running fails at once with the same reason, until `reset`.
//
//   const page = pageCalls(ws, { capMs, state, exited });
//   page.send(method, params, sessionId, ms)     as the protocol has it
//   page.attach(sessionId)                       the page looked at when a call is not answered
//   page.lost                                    null, or the error everything now fails with
//   page.giveUp(why)                             given up by the caller (a scenario past its time)
//   page.reset()                                 a new page: calls go through again

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** `capMs`: a call's limit. `probeMs`: the limit of each question asked to find out why. `state`: an expression that
 *  says what the page is doing (its status, the engine calls waiting). `exited()`: how the browser's process ended,
 *  or null. `onEvent(msg)`: each event. */
export function pageCalls(ws, { capMs = 300000, probeMs = 10000, state = "document.title", exited = () => null, onEvent = () => {} } = {}) {
  let id = 0, session = null, crashed = false, closed = null, finding = false, turn = 0;
  const waiters = new Map();
  const brief = (method, params) => `${method}${params.expression ? ` ${params.expression.replace(/\s+/g, " ").slice(0, 160)}` : ""}`;
  const gone = () => `the browser is gone (${exited() ?? "its connection closed, its process still there"})`;
  const end = (e) => {
    for (const [n, w] of [...waiters]) if (!w.question) (waiters.delete(n), clearTimeout(w.timer), w.reject(e));
  };
  function raw(method, params, sessionId, ms, onLate, question = false) {
    // (gone: told once the page is given up for it, so no caller sees a failed call of a page not given up)
    if (closed || ws.readyState !== 1) return broken().then(() => Promise.reject(new Error(gone())));
    return new Promise((resolve, reject) => {
      const n = ++id;
      const timer = setTimeout(() => onLate((e) => (waiters.delete(n), reject(e))), ms);
      waiters.set(n, { resolve, reject, question, timer });
      ws.send(JSON.stringify({ id: n, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  }
  /** A question while finding out why: its answer, or null when none comes. */
  const ask = (method, params = {}, sessionId = undefined, ms = probeMs) => raw(method, params, sessionId, ms, (drop) => drop(new Error("no answer")), true).catch(() => null);
  const evaluate = (expression) => ask("Runtime.evaluate", { expression, returnByValue: true }, session);
  /** The connection is gone: everything fails. (Its process's end is told a moment after its connection's.) */
  const broken = () => (closed ||= sleep(200).then(() => void page.giveUp(gone())));
  /** Why a call was not answered. (Given up and reset meanwhile: nothing more is asked, of the new page least.) */
  async function why() {
    const mine = turn;
    if (closed) return gone();
    if (!(await ask("Browser.getVersion"))) return closed ? gone() : `the browser does not answer (${exited() ?? "its process still there"})`;
    if (crashed) return "the page crashed";
    if (mine !== turn) return "";
    if (!session) return "there is no page yet";
    let r = await evaluate(state);
    if (mine !== turn) return "";
    if (r) return `the page answers, so what was asked of it waits for something that does not come: ${r.result?.value ?? r.exceptionDetails?.exception?.description ?? "?"}`;
    // (the one thing a busy page takes: its script ended)
    await ask("Runtime.terminateExecution", {}, session);
    if (mine !== turn) return "";
    r = await evaluate(state);
    if (closed) return gone();
    if (crashed) return "the page crashed";
    if (r) return `the page was busy: a script in it ran on and on, and it answered once that was ended: ${r.result?.value ?? "?"}`;
    return "the page is dead: it does not answer, nor once its script was ended, and the browser does";
  }
  const page = {
    lost: null,
    attach(sessionId) {
      session = sessionId;
      crashed = false;
    },
    giveUp(message) {
      page.lost ||= new Error(message);
      end(page.lost);
      return page.lost;
    },
    reset() {
      turn++;
      finding = crashed = false;
      session = page.lost = null;
    },
    /** The connection known to be gone by other means than its close. */
    broken,
    /** One call, also of a page given up (its picture), with a short limit: null when not answered. */
    ask,
    /** What the page is doing, or that it does not say. */
    look: async () => (await evaluate(state))?.result?.value ?? "the page does not answer",
    send(method, params = {}, sessionId = undefined, ms = capMs) {
      if (page.lost) return Promise.reject(page.lost);
      return raw(method, params, sessionId, ms, async () => {
        // (one look for all the calls not answered; each is ended with the others)
        if (finding) return;
        finding = true;
        const mine = turn;
        const reason = await why();
        if (mine !== turn) return;
        finding = false;
        page.giveUp(`no answer in ${Math.round(ms / 1000)} s to ${brief(method, params)}: ${reason}`);
      });
    },
  };
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && waiters.has(msg.id)) {
      const w = waiters.get(msg.id);
      // (while it is found out why a call was not answered: the others end with that, not with what the looking
      // itself did to them, as "Execution was terminated")
      if (finding && !w.question) return;
      waiters.delete(msg.id);
      clearTimeout(w.timer);
      msg.error ? w.reject(new Error(msg.error.message)) : w.resolve(msg.result);
    } else if (msg.method) {
      if (msg.method === "Inspector.targetCrashed" && msg.sessionId === session) {
        crashed = true;
        page.giveUp("the page crashed");
      }
      onEvent(msg);
    }
  };
  ws.onclose = () => void broken();
  return page;
}
