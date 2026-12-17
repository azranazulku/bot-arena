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

The server and web interface described in the design document do not exist yet, so they are out of scope.
