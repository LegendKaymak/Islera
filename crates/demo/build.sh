#!/bin/sh
# Builds the demo into one HTML file: crates/demo/build.sh out.html
set -e
cd "$(dirname "$0")/../.."
cargo build --release -p hdx-demo --target wasm32-unknown-unknown $HDX_CARGO_FLAGS
python3 - "$1" <<'P'
import base64, sys
wasm = base64.b64encode(open("target/wasm32-unknown-unknown/release/hdx_demo.wasm", "rb").read()).decode()
open(sys.argv[1], "w").write(open("crates/demo/web/index.html").read().replace("@WASM@", wasm))
P
