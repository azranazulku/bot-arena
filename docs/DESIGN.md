# Bot Arena — Design Document

Dec 17, 2026 · Azra

## Project overview

Bot Arena is a programming game platform where bots written by players in C or Rust run inside our own RISC-V emulator and compete against each other. The emulator is the engine of the project; the game, the web interface and the ranking system are built on top of it.

**How it works:**

1. The player writes a bot from the SDK template and compiles it to RISC-V (output: an ELF file).
2. They try the bot against built-in bots in the browser playground. No server is needed; the emulator runs in the browser as WebAssembly.
3. When it is ready, they upload it; the bot enters the ladder, plays matches against other bots automatically and receives an Elo rating.
4. The replay of every match can be watched.

**Why an emulator instead of a real processor:** The emulator provides three things:

- **Cage:** Bot code cannot touch the outside world in any way; it can only use the defined system calls.
- **Meter:** Every bot gets the same instruction budget per turn. The winner is whoever writes efficient code, not whoever has the faster computer.
- **Determinism:** The same seed and the same bots produce exactly the same match every time. Replays and cheat detection come for free as a result.

**What the project covers:** A single project brings together processor architecture (the emulator), security (running untrusted code), system design (queue, worker, API) and product (a playable web application).

**Implementation status:** Everything described here exists except where noted. The playground is public; the server, the ladder and the rest of the full version run locally with Docker Compose and are not deployed anywhere. [Changes from the original design](#changes-from-the-original-design) lists where the implementation differs.

## MVP game: Tank Arena

The first game is deliberately simple: grid-based, turn-based, two tanks. The goal is not the game itself but proving that the engine works; new games can be added to the same engine later.

| Rule | Value |
| --- | --- |
| Map | 32 × 32 grid, random walls (generated from the seed) |
| Players | 2 tanks (MVP), later up to 4 |
| Health | 3 per tank |
| Actions | Move forward, turn left, turn right, fire, scan, wait |
| Vision | A tank sees only the cone in front of it; the `scan` action reveals the surroundings for one turn |
| Turn resolution | Actions are collected simultaneously, then applied in a fixed order (movement first, then projectiles) |
| Instruction budget | 100,000 RISC-V instructions per turn; a bot that exceeds it is treated as having chosen `wait` for that turn |
| End of match | When one tank remains, or at 500 turns; if it is a draw, remaining health decides |

Randomness comes only from the match seed. If a bot wants a random number, it also gets a seed-dependent value from the engine, so the same match always replays in the same way.

**Detailed rules**, as implemented in `arena-engine`:

- **Map:** The layout is symmetric under a 180-degree rotation, so neither side has an advantage, and there is always a path between the tanks. The edge of the map acts as a wall.
- **Movement:** A tank cannot enter a wall. If both tanks want the same tile or try to swap places, both stay where they are.
- **Vision:** The cone is 90 degrees wide and reaches 8 tiles ahead. After a `scan`, the tank sees in every direction within the same range for one turn. Walls block the view.
- **Shots:** A projectile reaches its target in the same turn, has unlimited range and stops at the first wall or tank. A hit costs 1 health. Both tanks can hit each other in the same turn.
- **End:** If both tanks are destroyed in the same turn, or have equal health after 500 turns, the match is a draw.
- **Crashed bots:** The tank of a crashed bot waits for the rest of the match, and the match continues.

The numbers (map size, budget, turn limit) are starting values and will be tuned after the first trials.

## Architecture

The same Rust engine (highlighted boxes) runs both in the browser as WebAssembly and on the server in a runner with no network access. The result seen in the playground is therefore exactly the same as the match on the server.

*Diagram: The same engine runs in two places: trials in the browser, matches on the server (Bot Arena architecture · 2 sides, 6 components)*

**The life of a match:** The player uploads the ELF; the API checks and stores the file, and the bot joins the ladder. A match is added to the queue by the worker (ladder) or by a player (challenge). An idle worker picks it up and sends the two programs to the runner, which plays the match in a new process, each bot in its own VM. The worker checks the answer and writes the result and the replay record to the database. The browser fetches the replay and plays it back with its own engine, which is why the replay record is small (seed + actions + logs).

**Worker and runner:** The original design asked for a worker that writes to the database and also has no network access, which is a contradiction. The two tasks are therefore separate programs in separate containers:

```
browser ──> server ──> PostgreSQL <── worker ──(Unix socket)──> runner ──> one process per match
              │                          │
              └── writes bot files       └── reads bot files
```

- The **worker** talks to the database and reads the bot files, but never runs a bot. It is only connected to an internal network that has no way to the internet.
- The **runner** plays matches and has no network at all. It receives two programs and a seed through a Unix socket in a shared volume, and returns the replay. It has no secrets and cannot read the stored files.

The worker does not trust the runner, because the runner is where a successful attack would take place. It limits the size of the answer and the time it waits, and checks that the replay belongs to the requested seed and that the result follows from the recorded actions. A runner under an attacker's control could still invent valid matches between the bots it was given, and hide the programs of these bots in the public logs of a replay. Because the processes of all matches run as the same user as the runner, an attack in one match could also reach later ones; see [SECURITY.md](../SECURITY.md#known-risks).

## Bot ABI: how a bot talks to the outside world

A bot talks to the outside only through the `ecall` instruction; there is no other door. The call number goes in the `a7` register, the arguments in `a0–a2`, and the result is returned in `a0` (the same as the Linux RISC-V convention, so compilers already know it).

| No. | Call | What it does |
| --- | --- | --- |
| 1 | `yield(action)` | Submits the action for this turn; the bot pauses until the next turn |
| 2 | `get_state(ptr, len)` | Writes the turn state to a buffer in the bot's memory |
| 3 | `random()` | Returns a 32-bit number derived from the match seed |
| 4 | `log(ptr, len)` | Prints text to the debug panel in the replay, at most 256 bytes per turn |
| 5 | `fuel_left()` | Returns the remaining instruction budget for this turn |

An undefined call number, an invalid instruction or an out-of-bounds memory access produces a **trap**: the bot is considered crashed for that match and its tank stays where it is. The server is never affected.

Invalid arguments crash the bot in the same way: an undefined action, a buffer that is not entirely inside the bot's memory, a `get_state` buffer larger than 4096 bytes, or a single `log` message longer than 256 bytes. If several messages exceed 256 bytes in one turn, the rest is cut off, and `log` returns the number of bytes accepted. Control characters in logged text are replaced.

Every instruction costs 1 unit of the budget, including `ecall`. `get_state` and `log` cost 1 more unit per 4 bytes copied. Otherwise a bot could make the host copy far more data than its instruction budget suggests.

**Turn state:** `get_state` writes the `TurnState` structure, which has a fixed little-endian layout of 1044 bytes. It contains a version number, the turn, the bot's own tank, the enemy if it is in view, and a 32 × 32 map of the tiles in view. The layout is defined in `sdk/c/arena.h`, `sdk/rust/arena-sdk/src/state.rs` and `crates/arena-engine/src/turn_state.rs`. Later versions may only append fields, and a bot never receives more bytes than it asks for, so older bots keep working.

**Memory layout (1 MiB, fixed):**

- `0x00010000`: program code and data (the ELF is loaded here)
- `0x000FFFF0`: top of the stack, grows downward
- Outside this range: access = trap

**Lifecycle:** A bot starts from `main` like a normal program and stays in an infinite loop. On the first turn it gets a budget of 1,000,000 instructions for setup. A bot that runs out of budget is treated as having made no move that turn; it resumes where it left off on the next turn.

**Example bot using the SDK (C):**

```c
#include "arena.h"

int main(void) {
    TurnState s;
    for (;;) {
        arena_get_state(&s, sizeof s);
        if (s.enemy_visible) arena_yield(ACT_FIRE);
        else                 arena_yield(ACT_TURN_LEFT);
    }
}
```

The SDK comes as `arena.h` (C) and `arena-sdk` (Rust); both include call wrappers, the `TurnState` struct, startup code and a template. They share one linker script, and a test compares the layout and the constants of the two.

**Rust bots:** `arena-sdk` is a `no_std` library without dependencies. Its calls are safe functions; unsafe code is limited to the `ecall` and `ebreak` instructions and the entry point. A panic logs its file and line and then executes `ebreak`, so the bot counts as crashed. Bots are built with the stable toolchain for `riscv32im-unknown-none-elf`, outside the main workspace because the target differs.

## Security: threat model and mitigations

Core assumption: **every bot is treated as malicious.** The platform runs code written by strangers on the server; the emulator is the centre of its security, but not the only line of defence (defence in depth).

| Threat | Example | Mitigation |
| --- | --- | --- |
| Infinite loop | Locking up the match with `while(1);` | Instruction counter (fuel); the VM stops when the budget runs out. Second line: a wall-clock timeout in the runner |
| Memory bomb | Trying to allocate a huge array | Memory is fixed at 1 MiB and does not grow; every access is bounds-checked |
| Sandbox escape | Exploiting an emulator bug to reach the server | The emulator is safe Rust with `#![forbid(unsafe_code)]`; the only door to the outside is the `ecall` table; short fuzz runs in CI look for bugs (see below) |
| Forged pointer | Passing `get_state` an address that points outside memory | Every `ecall` argument is validated: whether address + length is inside the bot's memory, and whether the length exceeds the upper limit |
| Crashing the emulator | A strange instruction sequence that triggers a panic | No input produces a panic, every error becomes a trap; even so, each match runs in a separate process, and the end of that process does not affect the others |
| Malformed ELF | Uploading a file whose segments extend outside memory | Size limit (256 KiB), segments must fit the memory map, a strict parser that rejects everything it does not recognise |
| Cheating | Reading the opponent's memory, generating randomness from the clock | Each bot has its own VM and memory; there is no clock call, and the match seed is the only source of randomness |
| XSS | Putting `<script>` in a bot name or in `log` output | All user-supplied text is escaped in the interface; logs are 256 bytes and plain text |
| Resource exhaustion (DoS) | Uploading hundreds of bots per second | Per-user upload and match limits, a cap on queue depth |
| Account takeover | Password leak | No passwords are stored: login with GitHub OAuth, session cookie with `HttpOnly` + `Secure` + `SameSite`, CSRF protection |

**Infrastructure layer:** The runner runs as a non-root user, with a read-only file system and **without network access**. Even if a bot escapes the cage, it stays inside the container and cannot connect to the outside.

### Where the mitigations are

| Threat | Where | What is applied |
| --- | --- | --- |
| Infinite loop | `rv-core`, `arena-runner` | Fuel; the process of a match is killed after 20 seconds; a limit on its CPU time |
| Memory bomb | `rv-core`, `arena-runner`, Compose | 1 MiB per bot; 256 MiB of address space per match; 512 MiB for the runner |
| Sandbox escape | `rv-core`, `arena-runner`, Compose | Safe Rust; a process per match; a container with `network_mode: none`, a read-only file system, no capabilities, `no-new-privileges`, Docker's seccomp profile and no shell |
| Compromised runner | `worker`, `arena-runner` | Answers have a maximum size and a deadline, and replays are verified before they are stored; text from a match process is shortened and cleaned before it is logged |
| Malformed ELF | `server`, `arena-runner` | 256 KiB limit while the upload is read; the strict loader runs before a file is stored and again before a match |
| Harmful file names | `arena-store` | Files are named by their SHA-256; no name comes from a user. The hash is checked again when a file is loaded |
| XSS | `web`, `server` | Text is only shown through Angular's interpolation; a strict Content Security Policy without inline scripts or styles; `nosniff` |
| CSRF | `server` | Every request that changes something needs both our `Origin` and a token that belongs to the session; `SameSite=Lax`; no CORS |
| Account takeover | `server`, `arena-store` | OAuth with `state` and PKCE and without scopes; GitHub's token is used once and never stored; the database only has a hash of each session key; sessions last 7 days; the cookie has the prefix `__Host-` |
| Resource exhaustion | `server`, `arena-store`, Compose | 10 uploads and 20 challenges per hour, 3 active bots per user, at most 200 waiting matches when a challenge is requested, 1 GiB for all stored programs together (`MAX_STORED_MIB`); body sizes, request times and the number and age of connections are limited, and so is the time to send headers; CPU, memory and process limits for every container |
| SQL injection | `arena-store` | Values are always bound as parameters |
| Stolen database access | Compose | The server and the worker use a role that is not a superuser; the database has no published port |

The end-to-end tests check the configuration of the real containers, run a probe inside the runner that tries to connect and write, and play malicious bots uploaded through the API.

**Known limits:** The containers share the kernel of the host, so a bug in both the emulator and the kernel could still lead out. There is no limit per IP address, only per user. Before a public deployment, the server also needs HTTPS in front of it, backups and monitoring.

**Deliberately left out:** Server-side compilation. Compiling users' source code on the server turns the compiler itself into an attack surface. In the MVP, players compile their bots on their own computers and upload the ELF. If it is added later, compilation will run in a separate, ephemeral, resource-limited container with no network access.

**Evidence of correctness:** The emulator must pass the official `riscv-tests` suite. In addition, CI runs three cargo-fuzz targets for about 60 seconds each on every push: `run_words` (arbitrary instructions), `load_elf` (arbitrary files for the ELF loader) and `run_elf` (ELF files with a damaged header). They only cover `rv-core`, not the real `ecall` table in `arena-engine` or the replay reader. Fuzzing finds bugs, but it does not prove that there are none. The results are not compared with a reference emulator.

## Technology stack

The reasoning behind the choices: the engine needs memory safety, speed and a WebAssembly target, which points to Rust; the remaining layers use mature, widely adopted tools. There is no extra infrastructure (Redis, Kafka) in the MVP; complexity is not added before it is needed.

| Layer | Choice | Why |
| --- | --- | --- |
| Emulator + game engine | Rust | Memory safety (the foundation of the cage), speed, easy compilation to WebAssembly |
| Browser engine | WebAssembly (wasm-bindgen) | The same Rust code runs in the browser; the playground and replays need no server |
| Backend API | Rust + Axum | Same language as the engine, single workspace; types are shared |
| Database | PostgreSQL | Users, bots, matches and ratings are relational data that benefits from transactions and constraints; it can also serve as the match queue |
| Match queue | PostgreSQL (`FOR UPDATE SKIP LOCKED`) | Needs no separate queue service, sufficient for the MVP. A match whose worker disappears is tried again after a minute, at most three times |
| Bot files | On disk, named by SHA-256 | The same bot is not stored twice, contents are immutable; can be moved to S3 later |
| Frontend | TypeScript + Angular, matches drawn with Canvas | Angular gives the interface a clear component structure with strong typing; Canvas is sufficient and fast for drawing the arena |
| Login | GitHub OAuth | The target audience is already on GitHub; no need to store passwords |
| Bot compilation (player side) | clang or rustc, target `riscv32im` | Ready-made tools, a single command in the SDK |
| Testing | cargo test, riscv-tests, cargo-fuzz | Tests check known cases; fuzzing looks for unknown bugs, but cannot rule them out |
| Packaging and CI | Docker Compose, GitHub Actions | Tests, lint and about 60 seconds of fuzzing per target on every push |
| Deployment | MVP: GitHub Pages (playground only); full version: Docker Compose locally, later possibly a server | The playground is fully static, so it can be hosted for free |

**Instruction set:** RV32IM (32-bit base instructions + multiplication/division). There is no floating point (F); this both simplifies the emulator and makes it easier to get exactly the same result across platforms (determinism).

## Repository structure

A single Cargo workspace, with each layer in its own crate. The emulator depends on nothing, and the game engine depends only on the emulator. The crates that run bots know neither the database nor the network. This makes `rv-core` a library that can also be used on its own.

```
bot-arena/
├── crates/
│   ├── rv-core/        # RISC-V emulator: CPU, memory, fuel, trap
│   ├── arena-engine/   # Game rules, turn loop, ecall table, replay
│   ├── arena-cli/      # Running matches from the command line (for development)
│   ├── arena-wasm/     # Browser bindings for the engine
│   ├── arena-runner/   # Plays matches in separate processes, without a network
│   ├── arena-store/    # Database and bot files: users, queue, Elo, migrations
│   ├── server/         # Axum API: login, bot upload, ladder
│   └── worker/         # Takes matches from the queue and has the runner play them
├── sdk/
│   ├── c/              # arena.h, startup code, linker script, make rules, template
│   └── rust/           # arena-sdk crate, template
├── bots/               # Example and built-in bots
├── web/                # Angular frontend
├── tests/              # riscv-tests integration, end-to-end tests
├── fuzz/               # cargo-fuzz targets
├── Dockerfile          # Images of the server, the worker and the runner
├── compose.yaml        # The full version on one computer
└── README.md
```

The README will be in English so that it is accessible to an international audience, with an example match as a GIF, the playground link, the architecture diagram and test badges at the top.

## Ladder

Every bot starts with a rating of 1200, and ratings follow the Elo system with K = 32. A rating belongs to a bot, not to a user: a new upload is a new bot and starts again, because a changed program can be much better or worse.

The worker schedules ladder matches by itself. A new bot plays its first 30 matches as fast as possible, later ones every 10 minutes. Opponents with a similar rating are more likely, but every pair is possible, except two bots of the same user: otherwise a user could lose on purpose with one bot to raise another. Matches that a user requests do not change ratings for the same reason.

Replays are deleted after 30 days; results and ratings stay.

## Roadmap

The first four stages need no server and end with a shareable playground link; even if the project stops there, the result is a complete, usable product on its own. Each stage ends with a gate (diamond): the next stage does not start until the gate's condition is met.

*Diagram: The first 4 stages produce a serverless showcase; the server comes last (Roadmap · 6 stages, each ending with a gate)*

**First concrete step (done):** Install the Rust toolchain and write the first test in `rv-core` that decodes and executes a single instruction (`ADDI`).

## Changes from the original design

- **Extra cost of calls:** The original design charged 1 unit for every `ecall`. `get_state` and `log` now also cost fuel in proportion to the data copied.
- **No bot hashes in replays:** A replay stores the seed, the actions, the logs and the result. On the server, the database knows the SHA-256 hash of both bots of every match, so the file itself does not repeat them. A replay file can be checked in two ways: the recorded actions must lead to the recorded result, and, if both bot files are available, playing the match again must give identical turns. The first check alone does not prove which bots played.
- **The playground does not open replay files:** The web app plays the replays of matches on the server. A file saved from the playground can be checked with the command-line tool. Replays do not contain how much fuel was left, so the app cannot show it for them.
- **A separate runner:** The worker was split into a part with database access and a part that runs bots; see [Architecture](#architecture).
- **Time limit in the playground:** A match runs in a web worker that the page stops after 60 seconds. This only protects the page; the result of a match never depends on time.
- **Differential testing is not done yet:** The emulator passes the supported `riscv-tests`, and CI fuzzes it briefly, but the results are not compared with a reference emulator.
