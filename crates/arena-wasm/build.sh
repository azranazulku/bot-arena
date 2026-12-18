#!/bin/sh
# Compiles the engine to WebAssembly and generates its JavaScript bindings.
#
# Usage: build.sh <output directory>
#
# Needs the wasm32-unknown-unknown target and a wasm-bindgen command of the same version
# as the wasm-bindgen crate.
set -eu

out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."

version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
    echo "error: wasm-bindgen $version is needed; run" >&2
    echo "  cargo install wasm-bindgen-cli --locked --version $version" >&2
    exit 1
fi

cargo build --release --locked --package arena-wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir "$out" \
    target/wasm32-unknown-unknown/release/arena_wasm.wasm
