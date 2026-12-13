#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
cd "$root"
out=${1:?supply output html path}
target=${CARGO_TARGET_DIR:-$root/target}
wasm="$target/wasm32-unknown-unknown/release"
mkdir -p "$target/quick"
cargo build --locked -p timegrapher-stand-model --release --example points
if [ ! -s "$target/quick/seed.txt" ]; then
   echo '0 0 0 0' | "$target/release/examples/points" > "$target/quick/seed.txt"
fi
python3 - "$target/quick" <<'PY'
from pathlib import Path
import sys,struct,math
root=Path(sys.argv[1])
values=list(map(float,(root/'seed.txt').read_text().split()))
assert len(values)==361 and all(map(math.isfinite,values))
(root/'seed.bin').write_bytes(struct.pack('<360f',*values[:360]))
PY
cargo build --locked -p timegrapher-stand-model --release --target wasm32-unknown-unknown
STAND_SEED="$target/quick/seed.bin" rustc --edition 2021 --crate-type cdylib -C opt-level=3 -C strip=symbols --target wasm32-unknown-unknown --extern timegrapher_stand_model="$wasm/libtimegrapher_stand_model.rlib" -L dependency="$wasm/deps" "$here/model.rs" -o "$target/quick/page.wasm"
python3 - "$here/index.html" "$target/quick/page.wasm" "$out" <<'PY'
import sys,base64
from pathlib import Path
shell,wasm,out=map(Path,sys.argv[1:])
assert shell.read_text().count('@WASM@')==1
out.write_text(shell.read_text().replace('@WASM@',base64.b64encode(wasm.read_bytes()).decode()))
PY
