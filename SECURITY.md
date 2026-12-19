# Security Policy

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting instead: open the [Security tab](https://github.com/azranazulku/bot-arena/security) of this repository and choose **Report a vulnerability**.

Include what is needed to reproduce the problem, ideally the ELF file or instruction words that trigger it.

## Supported versions

There are no releases yet. Only the latest commit on `main` is supported.

## Scope

Bot Arena runs untrusted programs, so these are the most important problems to report in the `rv-core` crate:

- **Sandbox escape:** a guest program reads or changes anything outside its own registers and memory.
- **Panic or crash:** a guest program or input file makes the emulator panic instead of returning a trap or an error.
- **ELF loader bugs:** a malformed file is accepted when it should be rejected, or is loaded incorrectly.
- **Budget bypass:** a guest program runs more instructions than its fuel allows.

In the full version (`server`, `worker`, `arena-runner` and the web app), the most important problems are:

- **Missing isolation:** a bot reaches the network, a secret or a stored file, or disturbs other matches or the server.
- **Login and sessions:** somebody acts as another user, or another website makes changes in a user's name.
- **Injection:** a bot name, log output or uploaded file runs code in a browser, or changes a database query.
- **Bypassed limits:** a user uploads or requests more than allowed.

The full version is meant to run on your own computer. There is no public server, and it has not been tested as one.

## Known risks

**Matches are not isolated from each other by the operating system's users.** Each match runs in its own process, but all of these processes run as the same user as the runner that starts them. This only matters if a bot escapes the emulator, which would itself be a serious bug. Code that got that far could probably:

- interfere with the runner and with other matches that run at the same time,
- take over the runner's socket, and so receive the programs of both bots in later matches and invent their results,
- publish these programs, for example hidden in the logs of a replay, because replays are public. The worker checks that a replay follows the rules, but it cannot tell whether the bots really played it.

This could last until the runner's container is restarted. The code would still have no network, no access to the database or the stored files, no secrets, and no way to write to the container's file system except for the directory of the socket.

Starting each match as another user would need the capabilities `SETUID` and `SETGID`. The container has no capabilities at all, and Docker's seccomp profile also blocks the alternative, user namespaces. Giving the runner these capabilities would make it more powerful for an attacker, so they are left out on purpose. If the runner may have been attacked, restart it and do not trust the results since then; `arena-cli verify` with both bots plays a match again and shows whether its replay is genuine.
