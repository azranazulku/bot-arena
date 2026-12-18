//! The worker's side of the connection.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::protocol::{Request, Response};

/// Asks the runner to play a match, and waits for the result at most for `timeout`.
pub fn play(socket: &Path, request: &Request, timeout: Duration) -> io::Result<Response> {
    let stream = UnixStream::connect(socket)?;
    let mut connection = Deadline::new(&stream, timeout);
    request.write(&mut connection)?;
    Response::read(&mut connection)
}

/// A connection that fails after a fixed time. The time limits of a socket alone apply to
/// every single read, so the other side could delay the end by sending byte after byte.
pub(crate) struct Deadline<'a> {
    stream: &'a UnixStream,
    end: Instant,
}

impl<'a> Deadline<'a> {
    pub(crate) fn new(stream: &'a UnixStream, timeout: Duration) -> Self {
        Self {
            stream,
            end: Instant::now() + timeout,
        }
    }

    fn time_left(&self) -> io::Result<Option<Duration>> {
        match self.end.saturating_duration_since(Instant::now()) {
            Duration::ZERO => Err(io::ErrorKind::TimedOut.into()),
            left => Ok(Some(left)),
        }
    }
}

impl Read for Deadline<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // macOS refuses this once the other side has closed the connection. Then reading
        // does not wait anyway.
        let _ = self.stream.set_read_timeout(self.time_left()?);
        self.stream.read(buffer)
    }
}

impl Write for Deadline<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let _ = self.stream.set_write_timeout(self.time_left()?);
        self.stream.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
