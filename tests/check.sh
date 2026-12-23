#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test --locked --release
cargo build --locked --release --example loopback --features harness
server="${CARGO_TARGET_DIR:-target}/release/examples/loopback"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
javac -encoding UTF-8 -d "$out" android/src/dev/lumo/Link.java tests/{Interop,Streaming,Resume}.java
java -cp "$out" dev.lumo.Interop "$server"
java -cp "$out" dev.lumo.Resume "$server"
java -Xmx24m -cp "$out" dev.lumo.Streaming "$server"
