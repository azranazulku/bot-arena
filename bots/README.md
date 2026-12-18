# Bots

Built-in bots, written with the [C SDK](../sdk/c) and, for the sniper, the [Rust SDK](../sdk/rust):

- [spinner](spinner.c) turns left until it sees the enemy, then fires. It is the example from the design document.
- [wanderer](wanderer.c) drives around at random and fires when the enemy is straight ahead.
- [hunter](hunter.c) searches for the enemy, approaches it from a favourable side and fires. It logs a message whenever its plan changes.
- [sniper](sniper.rs) fires at the enemy's starting position from out of sight if it can, then waits in long corridors and moves on when nobody comes.

The bots in [malicious](malicious) misbehave on purpose. The tests use them to check that a bot cannot break the engine or block a match.

Build all of them with `make -C bots`. This needs the tools described in both SDKs. The ELF files are written to `bots/build`.
