// Nothing here may panic. A possible panic would put the path of this file, and with it the
// player's user name, into every bot that logs something.

use core::fmt::{self, Write};

use crate::call::log_bytes;

/// Bytes that can be logged per turn.
pub const MAX_LOG: usize = 256;

/// Logs text as it is. Anything beyond the limit of the turn, [`MAX_LOG`], is dropped.
///
/// Use [`log!`](crate::log!) to log values.
pub fn log(text: &str) {
    // A longer message would crash the bot.
    log_bytes(start_of(text, MAX_LOG).as_bytes());
}

/// Logs a line. Takes the same arguments as `format!`.
///
/// Anything beyond the limit of the turn, [`MAX_LOG`], is dropped.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::log_line(::core::format_args!($($arg)*))
    };
}

#[doc(hidden)]
pub fn log_line(message: fmt::Arguments) {
    let mut line = Line::new();
    // An error only means that the line is full.
    let _ = writeln!(line, "{message}");
    log_bytes(line.as_bytes());
}

/// Returns as many whole characters from the start of `text` as fit into `size` bytes.
fn start_of(text: &str, size: usize) -> &str {
    text.get(..text.floor_char_boundary(size)).unwrap_or(text)
}

/// A line of at most [`MAX_LOG`] bytes.
struct Line {
    bytes: [u8; MAX_LOG],
    len: usize,
}

impl Line {
    const fn new() -> Self {
        Self {
            bytes: [0; MAX_LOG],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }
}

impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let space = self.bytes.get_mut(self.len..).unwrap_or_default();
        let fitting = start_of(text, space.len());
        for (to, from) in space.iter_mut().zip(fitting.bytes()) {
            *to = from;
        }
        self.len += fitting.len();
        if fitting.len() == text.len() {
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_keeps_what_fits() {
        let mut line = Line::new();
        assert!(writeln!(line, "enemy at ({},{})", 28, 3).is_ok());
        assert_eq!(line.as_bytes(), b"enemy at (28,3)\n");
    }

    #[test]
    fn text_is_cut_between_characters() {
        assert_eq!(start_of("aé", 5), "aé");
        assert_eq!(start_of("aé", 2), "a");
        assert_eq!(start_of("aé", 0), "");
    }

    #[test]
    fn line_is_cut_between_characters() {
        let mut line = Line::new();
        assert!(line.write_str(&"x".repeat(MAX_LOG - 1)).is_ok());
        assert!(line.write_str("é").is_err());
        assert_eq!(line.as_bytes().len(), MAX_LOG - 1);
        assert!(line.write_str("y").is_ok());
        assert!(line.write_str("z").is_err());
        assert_eq!(line.as_bytes().len(), MAX_LOG);
    }
}
