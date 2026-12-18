//! The process that plays a single match.

use std::io::{self, Read, Write};

use arena_engine::play;
use rv_core::Vm;

use crate::protocol::{Request, Response};

/// Reads a request, plays the match and writes the response.
pub fn run(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    limit_resources()?;
    let request = Request::read(input)?;
    play_match(&request).write(output)
}

/// Plays a match in this process.
pub fn play_match(request: &Request) -> Response {
    let [first, second] = request.bots.each_ref().map(|bot| Vm::from_elf(bot));
    match (first, second) {
        (Ok(first), Ok(second)) => Response::Played(play(request.seed, [first, second]).to_bytes()),
        (Err(error), _) | (_, Err(error)) => Response::Failed(format!("invalid bot: {error}")),
    }
}

/// Limits what this process can use, in addition to the limits of the container. A match
/// needs a few megabytes and writes no files.
#[cfg(target_os = "linux")]
fn limit_resources() -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};

    for (resource, limit) in [
        (Resource::As, 256 * 1024 * 1024),
        (Resource::Cpu, 30),
        (Resource::Fsize, 0),
        (Resource::Core, 0),
        (Resource::Nofile, 16),
    ] {
        let limit = Rlimit {
            current: Some(limit),
            maximum: Some(limit),
        };
        setrlimit(resource, limit)?;
    }
    Ok(())
}

/// Other systems are only used for development.
#[cfg(not(target_os = "linux"))]
fn limit_resources() -> io::Result<()> {
    Ok(())
}
