# Bot Arena

[![CI](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml?branch=main)

Bot Arena is a programming game in development. Players write bots, compile them to RISC-V, and have them compete against each other. Bots can be written in C today; a Rust SDK is planned. The bots run inside an emulator written for this project, which isolates them from the host, gives each one the same instruction budget, and makes every match reproducible.

## Status

Working:

- **Emulator** (`rv-core`): RV32IM, an instruction budget that can pause and resume a program, and a loader for 32-bit RISC-V ELF executables
- **Game engine** (`arena-engine`): the Tank Arena rules, the calls available to bots, and replays that can be verified
- **[C SDK](sdk/c)** and [built-in bots](bots)
- **Command-line tool** (`arena-cli`): plays, draws and verifies matches

Not built yet: the Rust SDK, the browser playground, the server with its ladder, and the web interface. For now, matches can only be played on the command line.

The emulator passes 49 of the 51 user-level RV32I and RV32M tests (`rv32ui` and `rv32um`) in the official [riscv-tests](https://github.com/riscv-software-src/riscv-tests) suite. The other two are not run because they cover features that are left out on purpose:

- `fence_i` needs the Zifencei extension.
- `ma_data` expects misaligned loads and stores to work; here they trap.

The tests run in a small [custom environment](tests/riscv/env/riscv_test.h), because the standard one needs CSRs and machine mode, which the emulator does not have.

## Setup

You need a recent stable [Rust toolchain](https://rustup.rs), plus clang and LLD to build RISC-V programs. On macOS, install them with Homebrew, since Apple's clang has no RISC-V target:

```sh
brew install llvm lld
```

On Debian or Ubuntu, use `sudo apt install clang lld make`. Run all commands below from the repository root.

## Playing a match

```sh
make -C bots
cargo run --release -p arena-cli -- run bots/build/hunter.elf bots/build/spinner.elf --seed 2 --render
```

`--render` draws every turn; without it, only the result is printed. `--replay <file>` saves the match, and `verify` checks a saved one:

```sh
cargo run --release -p arena-cli -- verify <file> [<bot1.elf> <bot2.elf>]
```

Without the bots, this checks that the result follows from the recorded actions. With them, it plays the match again and checks that every turn is identical.

To write your own bot, start from the template described in the [SDK README](sdk/c/README.md).

## Running the tests

```sh
git submodule update --init
make -C tests/riscv
make -C tests/c-smoke
make -C bots
cargo test
```

## Security

Bots are treated as untrusted code. `rv-core` and `arena-engine` contain no unsafe Rust, and clippy rejects common panicking constructs in them. CI fuzzes the emulator and the ELF loader briefly on every push; see [fuzz/README.md](fuzz/README.md) to run the fuzzers yourself.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Design

[docs/DESIGN.md](docs/DESIGN.md) describes the game, the planned architecture and the security model, and lists where the implementation differs.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
