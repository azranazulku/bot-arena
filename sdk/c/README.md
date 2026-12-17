# C SDK

Everything needed to write a bot in C: [arena.h](arena.h) documents the calls, the actions and `TurnState`.

You need clang and LLD. On macOS, install them with `brew install llvm lld`; Apple's clang has no RISC-V target. On Debian or Ubuntu, use `sudo apt install clang lld make`.

Start from the [template](template):

```sh
cp -r sdk/c/template my-bot
make -C my-bot SDK="$PWD/sdk/c"
```

This builds `my-bot/bot.c` as `my-bot/build/bot.elf`.

There is no C standard library. The SDK only provides `memcpy`, `memmove`, `memset` and `memcmp`, and floating point is not available. Code, data and stack share 960 KiB of memory, and its ELF file must not be larger than 256 KiB.
