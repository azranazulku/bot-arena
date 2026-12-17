# Bot Arena

[![CI](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml?branch=main)

Bot Arena is a programming game in development. Players will write bots in C or Rust, compile them to RISC-V, and have them compete against each other. The bots run inside an emulator written for this project, which isolates them from the host, gives each one the same instruction budget, and makes every match reproducible.

## Status

Working, in the `rv-core` crate:

- RV32IM emulator
- Instruction budget (fuel) that can pause and resume a program
- Loader for 32-bit RISC-V ELF executables

The emulator passes 49 of the 51 user-level RV32I and RV32M tests (`rv32ui` and `rv32um`) in the official [riscv-tests](https://github.com/riscv-software-src/riscv-tests) suite. The other two are not run because they cover features that are left out on purpose:

- `fence_i` needs the Zifencei extension.
- `ma_data` expects misaligned loads and stores to work; here they trap.

The tests run in a small [custom environment](tests/riscv/env/riscv_test.h), because the standard one needs CSRs and machine mode, which the emulator does not have.

Not built yet: the game engine, the bot SDK, the server and the web interface. There is nothing to play at this point.

## Running the tests

You need a recent stable [Rust toolchain](https://rustup.rs), plus clang and LLD to build the RISC-V test programs. On macOS, install them with Homebrew, since Apple's clang has no RISC-V target:

```sh
brew install llvm lld
```

On Debian or Ubuntu, use `sudo apt install clang lld make`. Then, from the repository root:

```sh
git submodule update --init
make -C tests/riscv
make -C tests/c-smoke
cargo test
```

## Security

Bots are treated as untrusted code. `rv-core` contains no unsafe Rust, and clippy rejects common panicking constructs in it. CI fuzzes the emulator and the ELF loader briefly on every push; see [fuzz/README.md](fuzz/README.md) to run the fuzzers yourself.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Design

[docs/DESIGN.md](docs/DESIGN.md) describes the planned game, the architecture and the security model.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
