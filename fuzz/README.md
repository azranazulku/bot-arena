# Fuzzing

These [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) targets look for guest input that makes `rv-core` panic. CI runs each of them for about 60 seconds on every push. Fuzzing finds bugs, but it does not prove that there are none.

| Target | Input |
| --- | --- |
| `run_words` | Arbitrary instruction words, run with limited fuel. Also checks that pausing and resuming gives the same result. |
| `load_elf` | Arbitrary bytes, passed to the ELF loader. |
| `run_elf` | A valid ELF file around arbitrary code, with a few header bytes overwritten. Accepted files are run with limited fuel. |

## Setup

```sh
rustup toolchain install nightly
cargo install cargo-fuzz --locked
```

## Running

From the repository root, run a target for 60 seconds:

```sh
cargo +nightly fuzz run run_words -- -max_total_time=60
```

Without `-max_total_time`, it runs until it finds a failure or is stopped.

## When a target fails

The failing input is saved in `fuzz/artifacts/<target>/`. Reproduce it with:

```sh
cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>
```

Fix the bug and add the input as a regular unit test in `rv-core`, so that `cargo test` covers it from then on.
