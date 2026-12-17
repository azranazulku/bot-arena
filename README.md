# Bot Arena

[![CI](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/azranazulku/bot-arena/actions/workflows/ci.yml?branch=main)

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

## Security

Bots are treated as untrusted code. `rv-core` contains no unsafe Rust, and clippy rejects common panicking constructs in it. CI fuzzes the emulator and the ELF loader briefly on every push; see [fuzz/README.md](fuzz/README.md) to run the fuzzers yourself.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Design

[docs/DESIGN.md](docs/DESIGN.md) describes the planned game, the architecture and the security model.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
