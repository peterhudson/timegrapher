// The charts over time where readings are missing (#3941), through the
// page's own script: the lines lift there, and the box under the pointer
// gives one time and only the lines with a value at it.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const html = fs.readFileSync(process.env.TIMEGRAPHER_TEST_VIEW_HTML ||
  path.join(__dirname, "../src/view.html"), "utf8");
const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
const root = { clientWidth: 640, querySelectorAll: () => [], innerHTML: "" };
const context = vm.createContext({
  window: { parent: { postMessage() {} }, matchMedia: () => ({ matches: false }), addEventListener() {} },
  document: { documentElement: { dataset: {} }, body: {}, getElementById: () => root },
  ResizeObserver: class { observe() {} }, setTimeout: () => 1, clearTimeout() {},
});
vm.runInContext(script, context);

const strokes = (svg, color) => [...svg.matchAll(/<path d="([^"]*)"[^>]*stroke="var\((--[a-z-]+)\)"/g)]
  .filter((m) => m[2] === color).map((m) => m[1].split("M").length - 1);

// Points at a chart's time and reads the box's text.
function pointer(title) {
  const [id, chart] = [...vm.runInContext("charts", context)].filter(([, c]) => c.o.title === title).pop();
  const events = {}, tip = { style: {}, offsetWidth: 100, innerHTML: "" };
  const parts = { ".tip": tip, ".cursor": { style: {}, setAttribute() {} },
    svg: { addEventListener: (name, fn) => { events[name] = fn; }, getBoundingClientRect: () => ({ left: 0, width: chart.W }) } };
  context.wireCharts({ querySelectorAll: () => [{ dataset: { chart: id }, querySelector: (n) => parts[n] }] });
  return (t) => {
    events.pointermove({ clientX: chart.sx(t) });
    return tip.innerHTML.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
  };
}

const live = { t_s: [10, 11, 12, 13, 14], rate: [1, 2, null, 3, 4], amplitude: [232, 234, null, 238, 239],
  beat_error: [0.2, 0.25, null, 0.3, 0.8], beat_error_source: ["unlock", "unlock", null, "unlock", "drop"] };

test("the live lines lift where there was no reading", () => {
  const svg = context.stripCards(context.trendStrip(live));
  assert.deepEqual(strokes(svg, "--rate"), [2]);
  assert.deepEqual(strokes(svg, "--amplitude"), [2]);
});

test("a live measure with no reading yet draws no chart", () => {
  const svg = context.stripCards(context.trendStrip({ ...live, amplitude: [null, null, null, null, null] }));
  assert.ok(svg.includes("<h2>Rate</h2>") && !svg.includes("<h2>Amplitude</h2>"), svg);
});

test("the box gives one time, and only the lines read then", () => {
  context.stripCards(context.trendStrip(live));
  const at = pointer("Beat Error");
  assert.equal(at(11), "0:11 From the Unlock 0.25 ms");
  assert.equal(at(14), "0:14 From the Drop 0.80 ms");
  // In the hole it reads the nearest time that has one.
  assert.equal(at(12.2), "0:13 From the Unlock 0.30 ms");
});

test("a saved chart's box gives every line read at its time, and leaves out one that was not", () => {
  context.stripCards({ amplitude: [[10, 270], [11, 271], [12, 272]],
    amplitude_tick: [[10, 280], [11, 281], [12, 282]], amplitude_tock: [[10, 260], [11, null], [12, 262]] });
  const at = pointer("Amplitude");
  assert.equal(at(10), "0:10 Average Amplitude 270° Amplitude from Tick 280° Amplitude from Tock 260°");
  assert.equal(at(11), "0:11 Average Amplitude 271° Amplitude from Tick 281°");
});

test("a chart a few seconds long writes each time once (#3951)", () => {
  for (const span of [2, 4, 7]) {
    const amplitude = Array.from({ length: span + 1 }, (_, i) => [11 + i, 270 + i]);
    const labels = [...context.stripCards({ amplitude }).matchAll(/<text[^>]*>(\d+:\d\d)<\/text>/g)].map((m) => m[1]);
    assert.ok(labels.length >= 2, `${span} s: ${labels}`);
    assert.equal(new Set(labels).size, labels.length, `${span} s: ${labels}`);
  }
});
