# Rust SDK

Everything needed to write a bot in Rust: the [arena-sdk](arena-sdk) library and a [template](template). The library has no dependencies and documents the calls, the actions and `TurnState`; run `cargo doc --open` in its directory to read it.

You need a recent stable [Rust toolchain](https://rustup.rs) and the RISC-V target:

```sh
rustup target add riscv32im-unknown-none-elf
```

Start from the template:

```sh
cp -r sdk/rust/template sdk/rust/my-bot
cd sdk/rust/my-bot
cargo build --release
```

This builds `src/main.rs` as `target/riscv32im-unknown-none-elf/release/bot`, an ELF file without an extension. If you copy the template somewhere else, change the path of `arena-sdk` in its `Cargo.toml`. Run cargo inside the bot's directory, because the build settings are in its `.cargo/config.toml`.

A bot uses `#![no_std]` and `#![no_main]`, and names its main function with `arena_sdk::entry!(main)`. `arena_sdk::log!` works like `println!` and writes to the debug panel. A panic logs the file and line, without the message, and stops the bot for the rest of the match.

There is no heap, and floating point is emulated in software, which is slow. Code, data and stack share 960 KiB of memory, and the ELF file must not be larger than 256 KiB; the template is about 5 KB.

The calls are safe functions. The unsafe code is limited to the `ecall` and `ebreak` instructions and the entry point.
