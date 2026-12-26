// The live view while record_position records (#1887), from the full
// embedded script with a host and timers the test drives: a library
// `watch` with no `folder` follows the take too, a poll given up on leaves
// nothing pending, and each call starts its live state afresh.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const html = fs.readFileSync(process.env.TIMEGRAPHER_TEST_VIEW_HTML ||
  path.join(__dirname, "../src/view.html"), "utf8");
const script = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)][0][1];

function host() {
  const messages = [];
  const listeners = new Map();
  const timers = [];
  const root = { innerHTML: "Waiting", clientWidth: 640, querySelectorAll: () => [] };
  const parent = { postMessage(m) { messages.push(structuredClone(m)); } };
  const window = { parent, matchMedia: () => ({ matches: false }),
    addEventListener(name, cb) { listeners.set(name, cb); } };
  const context = vm.createContext({ window,
    document: { documentElement: { dataset: {}, scrollWidth: 640, scrollHeight: 200 }, body: {},
      getElementById: () => root },
    ResizeObserver: class { observe() {} },
    setTimeout(fn, ms) { timers.push({ fn, ms, done: false }); return timers.length; },
    clearTimeout(id) { if (timers[id - 1]) timers[id - 1].done = true; },
  });
  vm.runInContext(script, context, { filename: "embedded-view.js" });
  const input = (args) => listeners.get("message")({ source: parent, data: {
    jsonrpc: "2.0", method: "ui/notifications/tool-input", params: { arguments: args } } });
  const polls = () => messages.filter((m) => m.method === "tools/call" && m.params.name === "recording_status");
  const fire = (ms) => timers.filter((t) => !t.done && t.ms === ms).forEach((t) => { t.done = true; t.fn(); });
  const result = (params) => listeners.get("message")({ source: parent, data: {
    jsonrpc: "2.0", method: "ui/notifications/tool-result", params } });
  return { messages, timers, input, result, polls, fire, root,
    pending: () => vm.runInContext("pending.size", context),
    live: () => vm.runInContext("live && { position: live.position }", context) };
}

test("a recording under a library watch, with no folder, has a live view", () => {
  const h = host();
  h.input({ watch: "Pepsi", position: "DU", seconds: 60 });
  assert.equal(h.polls().length, 1, "the view asks for the take as it is heard");
  assert.equal(h.live().position, "DU");
});

test("a poll given up on leaves nothing pending", async () => {
  const h = host();
  const before = h.pending();
  h.input({ folder: "/tmp/test", position: "DU" });
  assert.equal(h.pending(), before + 1);
  h.fire(5000);
  await new Promise((r) => setImmediate(r));
  assert.equal(h.pending(), before, "the timed-out request still waits in pending");
});

test("each call starts its live state afresh", () => {
  const h = host();
  h.input({ folder: "/tmp/test", position: "DU" });
  const first = h.timers.filter((t) => !t.done).length;
  h.input({ watch: "Pepsi", position: "CU" });
  assert.equal(h.live().position, "CU");
  h.input({ file: "/tmp/test/DU.wav" });
  assert.equal(h.live(), null, "a call that records nothing keeps no live state");
  assert.ok(first > 0);
});

test("a call that records nothing clears the last call's live frame, and only that (#1916)", () => {
  const h = host();
  h.input({ folder: "/tmp/test", position: "DU" });
  assert.match(h.root.innerHTML, /<h1>Live<\/h1>/);
  h.input({ recording: "/tmp/test/DU.wav" });
  assert.equal(h.root.innerHTML, "Waiting", "the page as it opened");
  h.result({ isError: true, content: [{ text: "drawn" }] });
  const drawn = h.root.innerHTML;
  assert.match(drawn, /drawn/);
  h.input({ recording: "/tmp/test/CU.wav" });
  assert.equal(h.root.innerHTML, drawn, "a result stays until the next one");
});

test("the Beats tile takes its words from the result's own key (#3011)", () => {
  const h = host();
  h.result({ structuredContent: { schema: "timegrapher.analyze/3", watch_heard: true, beats_found: 0, duration_s: 8, lift_deg: 52 },
    _meta: { "timegrapher/beats_not_counted": "not counted yet" } });
  assert.match(h.root.innerHTML, /Beats<[\s\S]*–[\s\S]*not counted yet/);
});

test("a recording's card says where its beat error was read, as its check does (#3939)", () => {
  const card = (check) => {
    const h = host();
    h.result({ structuredContent: { schema: "timegrapher.record/3", position: "DU", seconds: 10,
      check: { watch_heard: true, rate_s_per_day: 1, amplitude_deg: 270, ...check } } });
    return h.root.innerHTML;
  };
  const drop = card({ beat_error_ms: 0.159, beat_error_source: "drop" });
  assert.ok(drop.includes("from the drop") && !drop.includes("from the unlock"), drop);
  const unlock = card({ beat_error_ms: -0.3, beat_error_source: "unlock" });
  assert.ok(unlock.includes("from the unlock") && !unlock.includes("from the drop"), unlock);
  const none = card({ beat_error_ms: null, beat_error_source: null });
  assert.doesNotMatch(none, /from the (unlock|drop)/);
  const old = card({ beat_error_ms: 0.159 });
  assert.ok(old.includes(">0.16<"), old);
  assert.doesNotMatch(old, /from the (unlock|drop)/);
});

test("a take with no amplitude shows a dash alone (#3951)", () => {
  const card = (amplitude_deg) => {
    const h = host();
    h.result({ structuredContent: { schema: "timegrapher.record/3", position: "DU", seconds: 10,
      check: { watch_heard: true, rate_s_per_day: 1, amplitude_deg, beat_error_ms: 0.2, beat_error_source: "drop" } } });
    return h.root.innerHTML;
  };
  const none = card(null);
  assert.ok(none.includes('<div class="value">–</div>') && !none.includes("–°"), none);
  assert.ok(card(270).includes('<div class="value">270°</div>'));
  const mean = (amplitude_mean) => {
    const h = host();
    h.result({ structuredContent: { schema: "timegrapher.session/4", lift_deg: 52,
      report: { states: [{ x: 1, d_rate: 2, amplitude_mean, positions: [] }] } } });
    return h.root.innerHTML.split("Mean Amplitude")[1].split("Largest")[0];
  };
  assert.ok(mean(null).includes('<div class="value">–</div>'), mean(null));
  assert.ok(mean(270).includes('<div class="value">270°</div>'), mean(270));
});
