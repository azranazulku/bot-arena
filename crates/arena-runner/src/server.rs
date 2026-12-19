//! Accepts matches on a Unix socket and plays each one in a process of its own.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::client::Deadline;
use crate::protocol::{MAX_REPLAY, Request, Response, single_line};

/// How long a match may take. The instruction budget normally ends it much sooner.
pub const MATCH_TIMEOUT: Duration = Duration::from_secs(20);
/// How long sending a match or its result may take.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(5);

/// How much of a match process's error output is logged. It normally writes nothing.
const MAX_ERROR_OUTPUT: u64 = 2048;

/// How to start the process for a match.
#[derive(Debug, Clone)]
pub struct Config {
    pub program: String,
    pub arguments: Vec<String>,
    pub timeout: Duration,
}

/// Opens the socket. Only its owner and group can use it.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

/// Plays up to `parallel` matches at the same time. Others wait for their turn.
pub fn serve(listener: &UnixListener, parallel: usize, config: &Config) {
    thread::scope(|scope| {
        for _ in 0..parallel {
            scope.spawn(|| {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if let Err(error) = handle(&stream, config) {
                                eprintln!("connection failed: {error}");
                            }
                        }
                        Err(error) => {
                            eprintln!("cannot accept a connection: {error}");
                            thread::sleep(Duration::from_secs(1));
                        }
                    }
                }
            });
        }
    });
}

fn handle(stream: &UnixStream, config: &Config) -> io::Result<()> {
    let mut connection = Deadline::new(stream, TRANSFER_TIMEOUT);
    let request = match Request::read(&mut connection) {
        // A health check connects and sends nothing.
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
        request => request?,
    };
    let response = play(request, config).unwrap_or_else(|error| {
        eprintln!("match failed: {error}");
        Response::Failed(error.to_string())
    });
    response.write(&mut Deadline::new(stream, TRANSFER_TIMEOUT))
}

/// Plays a match in a new process. Whatever happens there, the process is gone afterwards.
fn play(request: Request, config: &Config) -> io::Result<Response> {
    let mut process = Command::new(&config.program)
        .args(&config.arguments)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Not inherited, because a hacked process could flood the log or forge its lines.
        .stderr(Stdio::piped())
        .spawn()?;
    let errors = process
        .stderr
        .take()
        .map(|errors| read_in_thread(errors, MAX_ERROR_OUTPUT));
    let output = wait_for_output(&mut process, request, config.timeout);
    // It has nothing left to do, even if it is still running.
    let _ = process.kill();
    process.wait()?;
    // The output has ended with the process, unless that has left another one behind.
    let errors = errors.and_then(|errors| errors.recv_timeout(Duration::from_secs(1)).ok());
    if let Some(Ok(errors)) = errors
        && !errors.is_empty()
    {
        eprintln!("output of a match process: {}", single_line(&errors));
    }
    let output = output?;
    Response::read(&mut output.as_slice())
        .map_err(|_| io::Error::other("the match process stopped without a result"))
}

fn wait_for_output(
    process: &mut Child,
    request: Request,
    timeout: Duration,
) -> io::Result<Vec<u8>> {
    let (Some(mut input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
        return Err(io::Error::other("the match process has no pipes"));
    };
    // Reading and writing can block for ever, so they happen in threads. Both end at the
    // latest when the process is killed.
    thread::spawn(move || {
        // If this fails, there will be no result either.
        let _ = request.write(&mut input);
    });
    // The rest of the limit is for the header of the response.
    let receiver = read_in_thread(output, MAX_REPLAY as u64 + 16);
    receiver.recv_timeout(timeout).map_err(|_| {
        io::Error::new(
            io::ErrorKind::TimedOut,
            format!("the match took longer than {timeout:?}"),
        )
    })?
}

/// Reads up to `limit` bytes, and closes the pipe after that.
fn read_in_thread(
    pipe: impl Read + Send + 'static,
    limit: u64,
) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe.take(limit).read_to_end(&mut bytes);
        let _ = sender.send(result.map(|_| bytes));
    });
    receiver
}
