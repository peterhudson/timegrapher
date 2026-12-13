#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
cd "$root"
out=${1:?supply output html path}
target=${CARGO_TARGET_DIR:-$root/target}
wasm="$target/wasm32-unknown-unknown/release"
mkdir -p "$target/quick"
cargo build --locked -p libm --release --target wasm32-unknown-unknown
libs=("$wasm"/deps/liblibm-*.rlib)
if [[ ${#libs[@]} -ne 1 || ! -e "${libs[0]}" ]]; then
   echo "Use a clean CARGO_TARGET_DIR to pick a single locked libm" >&2
   exit 1
fi
rustc --edition 2021 --crate-type cdylib -C opt-level=3 -C strip=symbols --target wasm32-unknown-unknown --extern libm="${libs[0]}" "$here/model.rs" -o "$target/quick/page.wasm"
python3 - "$here/index.html" "$target/quick/page.wasm" "$out" <<'PY'
import sys,base64
from pathlib import Path
shell,wasm,out=map(Path,sys.argv[1:])
assert shell.read_text().count('@WASM@')==1
out.write_text(shell.read_text().replace('@WASM@',base64.b64encode(wasm.read_bytes()).decode()))
PY
