// The wasm build's golden hashes against APPROVED.toml (#3135 spec test 1):
// the same cable bits over the sweep and the same pictures as the native
// build on every CI system.
//
//   node golden.mjs <timegrapher_stand_model.wasm> <APPROVED.toml> [quick]
//
// With `quick`, only the sample normal CI checks (tests/approved.rs,
// QUICK): 6 down from behind and the front, and the cradle joint at 30°.
// The slow job checks all 25.
import { readFileSync } from 'node:fs';

const [wasmPath, approvedPath, mode] = process.argv.slice(2);
const QUICK = [1, 13, 9];
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath), {});
const x = instance.exports;
const hashOf = (i) => {
  const n = x.golden(i);
  return new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.hash(), n));
};
const toml = readFileSync(approvedPath, 'utf8');
const section = toml.split('\n[golden]\n')[1] ?? '';
const sweep = /sweep = "([0-9a-f]*)"/.exec(section)?.[1];
const list = (key) => [...(new RegExp(`${key} = \\[([^\\]]*)\\]`).exec(section)?.[1] ?? '').matchAll(/"([0-9a-f]*)"/g)].map((m) => m[1]);
const want = [sweep, ...list('behind'), ...list('front')];
let bad = 0;
const check = mode === 'quick' ? QUICK : want.map((_, i) => i);
check.forEach((i) => {
  const w = want[i];
  const got = hashOf(i);
  const ok = got === w && got.length === 64;
  if (!ok) bad++;
  console.log(`${ok ? 'same' : 'DIFFERENT'} golden ${i}: ${got || '(NaN or none)'}`);
});
if (want.length !== 25 || bad) {
  console.error(`${bad} of ${want.length} golden hashes differ in wasm`);
  process.exit(1);
}
console.log(`wasm matches APPROVED.toml: ${check.length} of ${check.length} checked (of 25)`);
