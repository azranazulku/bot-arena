#!/bin/sh
# Builds what the app embeds: the engine as WebAssembly and the built-in bots.
# The build gives both a hashed file name, so browsers never mix up versions.
set -eu
cd "$(dirname "$0")/.."

make -s -C ../bots
mkdir -p generated/bots
for bot in hunter sniper spinner wanderer; do
    cp "../bots/build/$bot.elf" generated/bots/
done
../crates/arena-wasm/build.sh generated/engine
# The app imports the module's URL, not its contents; see src/types/assets.d.ts.
rm generated/engine/arena_wasm_bg.wasm.d.ts
