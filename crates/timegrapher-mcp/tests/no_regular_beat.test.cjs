// No regular beat is said in the server's words (core's), which it sends as
// `timegrapher/no_beat`; the view types none of its own.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const { MINUS } = require("./core_digits.cjs");
const html = fs.readFileSync(process.env.TIMEGRAPHER_TEST_VIEW_HTML || path.join(__dirname, "../src/view.html"), "utf8");
function definition(name) {
  const match = html.match(new RegExp(`^function ${name}\\([^\\n]+\\}\\s*$`, "m")) || html.match(new RegExp(`^function ${name}\\([^\\n]*\\{[\\s\\S]*?^\\}`, "m"));
  if (!match) throw new Error(`Missing ${name}`);
  return match[0];
}
// The no-beat heading the server puts in the page: core's
// measure::NO_WATCH_TITLE, read from core so the test holds the view to it.
const NO_BEAT_TITLE = fs.readFileSync(path.join(__dirname, "../../timegrapher-core/src/measure.rs"), "utf8")
  .match(/pub const NO_WATCH_TITLE: &str = "([^"]+)";/)[1];
const context = vm.createContext({ MINUS,
  NO_BEAT_TITLE, WIND_NOT_GIVEN: "wind not given",
  fileName: () => "take.flac", timeLabel: String, positionName: String,
  liveStrip: () => "", stripCards: () => "", trendStrip: () => "",
});
vm.runInContext(["chosenBeatError", "esc", "fixedDigits", "num", "recordingView", "recordView"].map(definition).join("\n"), context);
// The session view's Positions pane, with what it draws around the table stubbed.
Object.assign(context, { POSITIONS: { DU: ["DU", "Dial Up"] }, tile: () => "", signed: String, abs: Math.abs, limitsCard: () => "",
  positionLineChart: () => "", PANE_MIN_CHART: 320, ICONS: null, paneShown: { rate: true, amplitude: true, beat_error: true },
  PANE_KINDS: [["rate", "--rate"], ["amplitude", "--amplitude"], ["beat_error", "--beat-error"]] });
vm.runInContext(["sessionView", "positionsPane", "testPane", "icon", "columnHead", "paneToggles"].map(definition).join("\n"), context);

const said = "No regular beat found (too few beats to time). There are no rate, amplitude or beat error readings.";

test("a recording with no regular beat says the server's sentence", () => {
  const markup = context.recordingView({ watch_heard: false, bph: 28800, lift_deg: 52, jitter_us: 8600 }, null, null, said);
  assert.ok(markup.includes(`<b>${NO_BEAT_TITLE}</b>${said}</div>`), markup);
});

test("a recording with no regular beat and no rate set names no beat rate", () => {
  const markup = context.recordingView({ watch_heard: false, bph: null, lift_deg: 55, duration_s: 120, jitter_us: 3491 }, null, null, said);
  assert.ok(!markup.includes("beats per hour"), markup);
  assert.ok(markup.includes("120 · lift angle 55°"), markup);
  const set = context.recordingView({ watch_heard: false, bph: 21600, lift_deg: 55, duration_s: 120 }, null, null, said);
  assert.ok(set.includes("120 · 21600 beats per hour · lift angle 55°"), set);
});

test("a take's check with no regular beat says the server's sentence", () => {
  const markup = context.recordView({ position: "DU", seconds: 60, check: { watch_heard: false, bph: 28800, timing_scatter_ms: 8.6 } }, null, said);
  assert.ok(markup.includes(`<b>${NO_BEAT_TITLE}</b>${said}</div>`), markup);
});

// A take's check with no rate set gives `bph` null (record/3, #2738): its
// heading names no beat rate, and with one set it names that one.
test("a take's check with no regular beat and no rate set names no beat rate", () => {
  const check = (bph) => ({ watch_heard: false, bph, timing_scatter_ms: 8.6 });
  const none = context.recordView({ position: "DU", seconds: 60, check: check(null) }, null, said);
  assert.ok(!none.includes("beats per hour"), none);
  assert.ok(none.includes("60 recorded</p>"), none);
  const set = context.recordView({ position: "DU", seconds: 60, check: check(28800) }, null, said);
  assert.ok(set.includes("60 recorded · 28800 beats per hour</p>"), set);
});

// Beats expected are given only where beats are counted (Norm 148 on
// #2943): with none, as while the verdict waits under 10 s, the view draws
// no Beats tile, never "0 of  expected" (Vernon 192).
test("a take's check with no beats expected draws no Beats tile", () => {
  const tile = context.tile;
  context.tile = (title, cls, value, unit, note) => `[${title}|${value}|${note}]`;
  try {
    const check = (expected) => ({ watch_heard: true, bph: 28800, beats_found: expected ? 238 : 0, beats_expected: expected });
    const waiting = context.recordView({ position: "DU", seconds: 8, check: check(null) }, null, said);
    assert.ok(!waiting.includes("expected"), waiting);
    assert.ok(!waiting.includes("[Beats"), waiting);
    const counted = context.recordView({ position: "DU", seconds: 30, check: check(240) }, null, said);
    assert.ok(counted.includes("[Beats|238|of 240 expected]"), counted);
  } finally {
    context.tile = tile;
  }
});

test("the sentence is escaped", () => {
  const markup = context.recordingView({ watch_heard: false }, null, null, "<img src=x>");
  assert.ok(markup.includes("&lt;img") && !markup.includes("<img"), markup);
});

test("a session reading with no regular beat gets core's heading in its row", () => {
  const line = (title) => ({ title, lanes: [{ position: "DU", name: "Dial Up (DU)", value: null }], averages: [] });
  const markup = context.sessionView({
    readings: [{ position: "DU", wind_h: 0, measurement: { watch_heard: false } }],
    report: { states: [{ wind_h: 0 }], position_lines: [{ wind_h: 0, name: "Full wind",
      rate: line("Rate"), amplitude: line("Amplitude"), beat_error: line("Beat Error") }] },
  }, null);
  assert.ok(markup.includes(`>${NO_BEAT_TITLE}</td>`), markup);
});

// A session whose rate was only guessed has `bph` null (session/4, #2566):
// its header says "Auto", as core's session header does, and no rate.
test("a session with no rate heard says Auto, not a blank rate", () => {
  const line = (title) => ({ title, lanes: [{ position: "DU", name: "Dial Up (DU)", value: null }], averages: [] });
  const doc = (bph) => ({ bph, lift_deg: 52,
    readings: [{ position: "DU", wind_h: 0, bph, measurement: { watch_heard: false } }],
    report: { states: [{ wind_h: 0 }], position_lines: [{ wind_h: 0, name: "Full wind",
      rate: line("Rate"), amplitude: line("Amplitude"), beat_error: line("Beat Error") }] },
  });
  const none = context.sessionView(doc(null), null);
  assert.ok(none.includes('<p class="sub">Auto · lift angle 52°</p>'), none);
  assert.ok(!none.includes("beats per hour"), none);
  const set = context.sessionView(doc(28800), null);
  assert.ok(set.includes('<p class="sub">28800 beats per hour · lift angle 52°</p>'), set);
});

// Every place the view heads a reading with no regular beat takes core's
// heading: none of its own wording is left in the page.
test("the view types no no-beat heading of its own", () => {
  const typed = html.split("\n").filter((l) => !/^\s*\/\//.test(l) && /no regular beat/i.test(l));
  assert.deepEqual(typed, []);
});

// Under 10 s no beats are counted: a dash and core's words, never a 0,
// which reads as no beats heard (#3011).
test("a recording whose beats are not counted yet says so in the server's words", () => {
  const real = vm.createContext({ MINUS, BASE_DIGITS: {}, abs: Math.abs, signed: String, fileName: () => "", timeLabel: String,
    analyzeRate: () => ({ value: null, basis: "" }), recordingCards: () => "", tile: (title, cls, value, unit, note) => `[${title}|${value}|${note}]` });
  vm.runInContext(["chosenBeatError", "esc", "fixedDigits", "num", "recordingView", "readingTiles"].map(definition).join("\n"), real);
  const doc = { watch_heard: true, bph: 28800, beats_found: 0, duration_s: 8 };
  const waiting = real.recordingView(doc, null, null, null, null, "beats not counted <yet>");
  assert.ok(waiting.includes("[Beats|–|beats not counted &lt;yet&gt;]"), waiting);
  assert.ok(real.recordingView({ ...doc, beats_found: 95 }).includes("[Beats|95|"));
});
