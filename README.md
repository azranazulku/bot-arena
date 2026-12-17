# Bot Arena

[![CI](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml/badge.svg)](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml)

Bot Arena is a programming game in development. Players will write bots in C or Rust, compile them to RISC-V, and have them compete against each other. The bots run inside an emulator written for this project, which isolates them from the host, gives each one the same instruction budget, and makes every match reproducible.

## Status

Working, in the `rv-core` crate:

- RV32IM emulator
- Instruction budget (fuel) that can pause and resume a program
- Loader for 32-bit RISC-V ELF executables

Not built yet: the game engine, the bot SDK, the server and the web interface. There is nothing to play at this point.

## Running the tests

You need a recent stable [Rust toolchain](https://rustup.rs).

```sh
cargo test
```

## Design

[docs/DESIGN.md](docs/DESIGN.md) describes the planned game, the architecture and the security model.
