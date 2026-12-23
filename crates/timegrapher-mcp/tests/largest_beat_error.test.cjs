// The session view's tiles give the largest beat error and the position it
// was read in, from core's `report.states[].beat_error_max` (#2364), and
// leave the tile out when core gives none.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const html = fs.readFileSync(process.env.TIMEGRAPHER_TEST_VIEW_HTML || path.join(__dirname, "../src/view.html"), "utf8");
function definition(name) {
  const match = html.match(new RegExp(`^function ${name}\\([^\\n]+\\}\\s*$`, "m")) || html.match(new RegExp(`^function ${name}\\([^\\n]*\\{[\\s\\S]*?^\\}`, "m"));
  if (!match) throw new Error(`Missing ${name}`);
  return match[0];
}
// Each tile as its label, figure, unit and note, so a test reads them back.
const context = vm.createContext({
  NO_BEAT_TITLE: "", POSITIONS: { "6H": ["CL", "Crown Left (CL, 6H)"] }, limitsCard: () => "",
  tile: (label, color, value, unit, note) => `[${label}|${value}|${unit}|${note}]`,
  signed: String, num: (v, d) => (Number.isFinite(v) ? v.toFixed(d) : "–"),
  testPane: () => "", positionsPane: () => "",
});
vm.runInContext(["esc", "positionName", "sessionView"].map(definition).join("\n"), context);

const view = (state) => context.sessionView({ readings: [], report: { states: [state], position_lines: [] } }, null);

test("the largest beat error is a tile naming its position", () => {
  const markup = view({ wind_h: 0, beat_error_max: { position: "6H", beat_error_ms: 0.7 } });
  assert.ok(markup.includes("[Largest Beat Error|0.70|ms|in Crown Left (CL, 6H)]"), markup);
});

test("no largest beat error, no tile", () => {
  assert.ok(!view({ wind_h: 0, beat_error_max: null }).includes("Largest Beat Error"));
  assert.ok(!view({ wind_h: 0 }).includes("Largest Beat Error"));
});

test("the largest beat error carries its ± as core writes it (#2893)", () => {
  const state = { wind_h: 0, beat_error_max: { position: "6H", beat_error_ms: 0.7 } };
  const doc = { readings: [], report: { states: [state], position_lines: [] } };
  const markup = context.sessionView(doc, null, null, { states: [{ beat_error_max: "0.05" }] });
  assert.ok(markup.includes("[Largest Beat Error|0.70|± 0.05 ms|in Crown Left (CL, 6H)]"), markup);
  const bare = context.sessionView(doc, null, null, { states: [{ beat_error_max: null }] });
  assert.ok(bare.includes("[Largest Beat Error|0.70|ms|in Crown Left (CL, 6H)]"), bare);
});

test("a test not of the six names how many stops its largest difference is over (#3727)", () => {
  const row = (position, rate_s_per_day) => ({ position, rate_s_per_day });
  const state = { wind_h: 0, x: 1, d_rate: 4, positions: [row("CB", 3), row("10H30", -1)] };
  const markup = (more) => context.sessionView({ readings: [], report: { states: [state], position_lines: [], ...more } }, null);
  assert.ok(markup({ test_positions: ["CB", "10H30"] }).includes("[Largest Difference over 2 stops|4.0|"), markup());
  assert.ok(markup().includes("[Largest Difference|4.0|"), markup());
});
