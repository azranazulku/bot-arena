// Checks that the WebAssembly module plays exactly the same matches as arena-cli.
//
// Usage: node compare_with_cli.mjs <directory written by build.sh> <arena-cli program>
// Build the bots first with `make -C bots`.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [wasmDir, cli] = process.argv.slice(2).map((path) => resolve(path));
const bots = fileURLToPath(new URL('../../../bots/build/', import.meta.url));

const arena = await import(pathToFileURL(join(wasmDir, 'arena_wasm.js')).href);
arena.initSync({ module: readFileSync(join(wasmDir, 'arena_wasm_bg.wasm')) });

const matches = [
  ['hunter', 'spinner', 2n],
  ['spinner', 'hunter', 3n],
  ['wanderer', 'hunter', 9n],
  ['sniper', 'hunter', 10n],
  ['malicious/panic', 'sniper', 1n],
  ['wanderer', 'wanderer', 18446744073709551615n],
  ['malicious/infinite_loop', 'malicious/wild_write', 1n],
  ['malicious/bad_pointer', 'malicious/unknown_call', 1n],
];

const dir = mkdtempSync(join(tmpdir(), 'bot-arena-'));
try {
  for (const [first, second, seed] of matches) {
    const paths = [first, second].map((name) => join(bots, `${name}.elf`));
    const replay = join(dir, 'cli.replay');
    execFileSync(cli, ['run', ...paths, '--seed', `${seed}`, '--replay', replay]);
    const expected = readFileSync(replay);

    const [a, b] = paths.map((path) => readFileSync(path));
    const battle = new arena.BrowserMatch(a, b, seed);
    for (let frame; (frame = battle.step()); ) frame.free();
    const actual = Buffer.from(battle.replay());

    const replayed = new arena.BrowserReplay(expected);
    for (let frame; (frame = replayed.step()); ) frame.free();
    assert.equal(replayed.outcome(), battle.outcome());
    replayed.free();
    battle.free();

    assert.ok(expected.equals(actual), `${first} vs ${second}, seed ${seed} differs`);
    console.log(`same replay (${actual.length} bytes): ${first} vs ${second}, seed ${seed}`);
  }
} finally {
  rmSync(dir, { recursive: true });
}

assert.throws(() => arena.checkBot(new Uint8Array([1, 2, 3])), /truncated/);
assert.throws(() => arena.checkBot(new TextEncoder().encode('#!/bin/sh')), /not an ELF file/);
assert.throws(() => new arena.BrowserReplay(new Uint8Array([1, 2, 3])));
console.log('invalid files are rejected');
