// A Complication Test's take in the session view (#3945): its results in
// core's words, then each reading's tiles by its stretch, with no averages.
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
const context = vm.createContext({ MINUS, POSITIONS: { DU: ["DU", "Dial Up"] }, timeLabel: String,
  readingTiles: (f) => `[${f.rate} ± ${f.ratePm}]`, rateBasis: () => "" });
vm.runInContext(["esc", "positionName", "takeTiles", "sessionView"].map(definition).join("\n"), context);

test("a Complication Test's take shows each stretch and no averages", () => {
  const reading = (complication, rate_s_per_day) => ({ position: "DU", label: ".", complication, measurement: { rate_s_per_day } });
  const doc = { readings: [reading("off", 4), reading("on", -3), reading("off", 5)],
    report: { states: [], position_lines: [], test_note: "On less Off: said by core.", complication: { test: "whole" } } };
  const pm = { states: [], readings: [{ rate: "0.1" }, { rate: "0.2" }, { rate: "0.3" }] };
  const markup = context.sessionView(doc, null, null, pm);
  assert.ok(markup.startsWith("<h1>Complication Test</h1>"), markup);
  const at = ["On less Off: said by core.", "Dial Up, Off", "[4 ± 0.1]", "Dial Up, On", "[-3 ± 0.2]", "Dial Up, Off", "[5 ± 0.3]"];
  let from = 0;
  for (const words of at) {
    const i = markup.indexOf(words, from);
    assert.ok(i >= 0, `${words} after ${from}: ${markup}`);
    from = i + words.length;
  }
  assert.ok(!markup.includes("Mean Rate"), markup);
});

test("any other take is headed as before, with no tiles for each reading", () => {
  const markup = context.sessionView({ readings: [{ position: "DU", measurement: {} }], report: {} }, null);
  assert.ok(markup.startsWith("<h1>Multi-Position Test</h1>"), markup);
  assert.ok(!markup.includes("as the take reads it"), markup);
});
