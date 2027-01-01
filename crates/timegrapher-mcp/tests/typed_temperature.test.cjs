// A temperature typed in for a take, in the session view (#739): core's line
// as it is, and nothing where none was given.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const { MINUS } = require("./core_digits.cjs");
const html = fs.readFileSync(process.env.TIMEGRAPHER_TEST_VIEW_HTML || path.join(__dirname, "../src/view.html"), "utf8");
function definition(name) {
  const match = html.match(new RegExp(`^function ${name}\\([^\\n]*\\{[\\s\\S]*?^\\}`, "m"));
  if (!match) throw new Error(`Missing ${name}`);
  return match[0];
}
const oneLine = (name) => html.match(new RegExp(`^function ${name}\\([^\\n]+\\}\\s*$`, "m"))?.[0] ?? definition(name);
const context = vm.createContext({ MINUS, POSITIONS: { DU: ["DU", "Dial Up"] } });
vm.runInContext(["esc", "positionName", "sessionView"].map(oneLine).join("\n"), context);

test("the session view gives core's line on the temperature", () => {
  const doc = { readings: [{ position: "DU", measurement: {} }], report: { temperature: "Temperature: 22.5 °C, typed in." } };
  assert.ok(context.sessionView(doc, null).includes("<p>Temperature: 22.5 °C, typed in.</p>"));
  delete doc.report.temperature;
  assert.ok(!context.sessionView(doc, null).includes("Temperature"));
});
