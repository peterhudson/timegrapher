#!/usr/bin/env bash
# Builds the stand model page: the crate for wasm32-unknown-unknown,
# embedded as base64 in one HTML file (#3135 spec section 2). The model
# page and the blog publish this file as it is: no hand port, ever.
#
#   crates/timegrapher-stand-model/page/build.sh OUT.html
#
# Needs: rustup target add wasm32-unknown-unknown
set -euo pipefail
out=${1:?usage: build.sh OUT.html}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
cd "$root"
cargo rustc --locked --release -p timegrapher-stand-model --lib \
  --target wasm32-unknown-unknown --crate-type cdylib -- -C debuginfo=0 -C strip=symbols
wasm="${CARGO_TARGET_DIR:-$root/target}/wasm32-unknown-unknown/release/timegrapher_stand_model.wasm"
commit=$(git rev-parse HEAD 2>/dev/null || echo unknown)
if [ -n "$(git status --porcelain -- crates/timegrapher-stand-model 2>/dev/null)" ]; then
  commit="$commit (with local changes)"
fi
python3 - "$here/shell.html" "$wasm" "$commit" "$out" <<'PY'
import base64, sys
shell, wasm, commit, out = sys.argv[1:]
page = open(shell, encoding="utf-8").read()
page = page.replace("@WASM@", base64.b64encode(open(wasm, "rb").read()).decode("ascii"))
page = page.replace("@COMMIT@", commit)
open(out, "w", encoding="utf-8").write(page)
PY
echo "wrote $out ($(wc -c < "$out") bytes) from $commit; wasm at $wasm"
