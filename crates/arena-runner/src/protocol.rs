//! The messages between worker, runner and match process. All numbers are little-endian.

use std::io::{self, Read, Write};

/// Largest ELF file of a bot, the same limit as in the ELF loader.
pub const MAX_PROGRAM: usize = 256 * 1024;
/// More than the longest possible replay: 500 turns, in which both bots log 256 characters
/// that take 3 bytes each.
pub const MAX_REPLAY: usize = 1024 * 1024;
const MAX_REASON: usize = 1024;

/// A match to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub seed: u64,
    /// ELF files of both bots.
    pub bots: [Vec<u8>; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    /// The bytes of a replay.
    Played(Vec<u8>),
    /// Why there is no result.
    Failed(String),
}

impl Request {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(&self.seed.to_le_bytes())?;
        for bot in &self.bots {
            write_block(out, bot)?;
        }
        out.flush()
    }

    pub fn read(input: &mut impl Read) -> io::Result<Self> {
        let mut seed = [0; 8];
        input.read_exact(&mut seed)?;
        Ok(Self {
            seed: u64::from_le_bytes(seed),
            bots: [
                read_block(input, MAX_PROGRAM)?,
                read_block(input, MAX_PROGRAM)?,
            ],
        })
    }
}

impl Response {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let (kind, block) = match self {
            Self::Played(replay) => (0, replay.as_slice()),
            Self::Failed(reason) => {
                let reason = reason.as_bytes();
                (1, reason.get(..MAX_REASON).unwrap_or(reason))
            }
        };
        out.write_all(&[kind])?;
        write_block(out, block)?;
        out.flush()
    }

    pub fn read(input: &mut impl Read) -> io::Result<Self> {
        let mut kind = [0];
        input.read_exact(&mut kind)?;
        match kind {
            [0] => Ok(Self::Played(read_block(input, MAX_REPLAY)?)),
            [1] => {
                let reason = read_block(input, MAX_REASON)?;
                Ok(Self::Failed(single_line(&reason)))
            }
            _ => Err(invalid("unknown kind of response")),
        }
    }
}

/// Turns untrusted bytes into text for a log. Characters that could start a new line, control
/// a terminal or disguise other text are replaced.
pub(crate) fn single_line(text: &[u8]) -> String {
    let is_unsafe = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    String::from_utf8_lossy(text).replace(is_unsafe, "\u{FFFD}")
}

fn write_block(out: &mut impl Write, data: &[u8]) -> io::Result<()> {
    let size = u32::try_from(data.len()).map_err(|_| invalid("block is too large"))?;
    out.write_all(&size.to_le_bytes())?;
    out.write_all(data)
}

/// Reads a block and rejects a size above `limit` before reserving any memory for it.
fn read_block(input: &mut impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size > limit {
        return Err(invalid("block is too large"));
    }
    let mut data = vec![0; size];
    input.read_exact(&mut data)?;
    Ok(data)
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_a_round_trip() {
        let request = Request {
            seed: u64::MAX,
            bots: [vec![1, 2, 3], Vec::new()],
        };
        let mut bytes = Vec::new();
        request.write(&mut bytes).unwrap();
        assert_eq!(Request::read(&mut bytes.as_slice()).unwrap(), request);
        assert!(Request::read(&mut &bytes[..bytes.len() - 1]).is_err());

        for response in [Response::Played(vec![7; 5]), Response::Failed("no".into())] {
            let mut bytes = Vec::new();
            response.write(&mut bytes).unwrap();
            assert_eq!(Response::read(&mut bytes.as_slice()).unwrap(), response);
        }
    }

    #[test]
    fn reasons_are_short_and_harmless() {
        let mut bytes = Vec::new();
        let reason = format!("a\n\x1B[2J\r\u{202E}ö{}", "x".repeat(5000));
        Response::Failed(reason).write(&mut bytes).unwrap();
        let Response::Failed(reason) = Response::read(&mut bytes.as_slice()).unwrap() else {
            panic!("the kind of the response has changed");
        };
        assert!(reason.starts_with("a\u{FFFD}\u{FFFD}[2J\u{FFFD}\u{FFFD}öxxx"));
        assert!(reason.chars().count() <= MAX_REASON);
        // Text that is cut in the middle of a character is still text.
        assert_eq!(single_line("xö".as_bytes().get(..2).unwrap()), "x\u{FFFD}");
    }

    #[test]
    fn large_blocks_and_unknown_kinds_are_rejected() {
        let mut request = vec![0; 8];
        request.extend((MAX_PROGRAM as u32 + 1).to_le_bytes());
        let error = Request::read(&mut request.as_slice()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        let response = [0, 0xFF, 0xFF, 0xFF, 0xFF];
        let error = Response::read(&mut response.as_slice()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(Response::read(&mut [2, 0, 0, 0, 0].as_slice()).is_err());
    }
}
