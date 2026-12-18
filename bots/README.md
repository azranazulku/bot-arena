# Bots

Built-in bots, written with the [C SDK](../sdk/c):

- [spinner](spinner.c) turns left until it sees the enemy, then fires. It is the example from the design document.
- [wanderer](wanderer.c) drives around at random and fires when the enemy is straight ahead.
- [hunter](hunter.c) searches for the enemy, approaches it from a favourable side and fires. It logs a message whenever its plan changes.

The bots in [malicious](malicious) misbehave on purpose. The tests use them to check that a bot cannot break the engine or block a match.

Build all of them with `make -C bots`. The ELF files are written to `bots/build`.
