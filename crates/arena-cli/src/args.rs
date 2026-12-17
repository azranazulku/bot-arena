use std::path::PathBuf;
use std::time::Duration;

pub const USAGE: &str = "\
Usage:
  arena-cli run <bot1.elf> <bot2.elf> [options]
  arena-cli verify <replay> [<bot1.elf> <bot2.elf>]

Commands:
  run     Play a match and print the result
  verify  Check that a replay's result follows from its actions. With the two bots, play
          the match again and check that every turn is identical

Options for run:
  --seed <n>       Match seed, a number from 0 to 2^64 - 1 (default: 1)
  --render         Draw every turn
  --delay <ms>     Pause between turns when drawing to a terminal (default: 100)
  --replay <file>  Save the replay";

#[derive(Debug, PartialEq)]
pub enum Command {
    Run(RunOptions),
    Verify(VerifyOptions),
    Help,
}

#[derive(Debug, PartialEq)]
pub struct RunOptions {
    pub bots: [PathBuf; 2],
    pub seed: u64,
    pub render: bool,
    pub delay: Duration,
    pub replay: Option<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub struct VerifyOptions {
    pub replay: PathBuf,
    pub bots: Option<[PathBuf; 2]>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    match args.next().as_deref() {
        Some("run") => parse_run(args),
        Some("verify") => parse_verify(args),
        Some("help" | "--help" | "-h") => Ok(Command::Help),
        Some(other) => Err(format!("unknown command '{other}'")),
        None => Err("missing command".to_owned()),
    }
}

fn parse_run(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut bots = Vec::new();
    let mut seed = 1;
    let mut render = false;
    let mut delay = 100;
    let mut replay = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--seed" => seed = number(&arg, &value()?)?,
            "--render" => render = true,
            "--delay" => delay = number(&arg, &value()?)?,
            "--replay" => replay = Some(PathBuf::from(value()?)),
            "--help" | "-h" => return Ok(Command::Help),
            _ if arg.starts_with('-') => return Err(format!("unknown option '{arg}'")),
            _ => bots.push(PathBuf::from(arg)),
        }
    }
    let bots = bots
        .try_into()
        .map_err(|_| "run needs exactly two bots".to_owned())?;
    Ok(Command::Run(RunOptions {
        bots,
        seed,
        render,
        delay: Duration::from_millis(delay),
        replay,
    }))
}

fn parse_verify(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut paths = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            _ if arg.starts_with('-') => return Err(format!("unknown option '{arg}'")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let mut paths = paths.into_iter();
    let (replay, bots) = match (paths.next(), paths.next(), paths.next(), paths.next()) {
        (Some(replay), None, None, None) => (replay, None),
        (Some(replay), Some(first), Some(second), None) => (replay, Some([first, second])),
        _ => return Err("verify needs a replay, and either no bots or both".to_owned()),
    };
    Ok(Command::Verify(VerifyOptions { replay, bots }))
}

fn number(option: &str, value: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|_| format!("{option} needs a number, not '{value}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Result<Command, String> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn run_has_defaults() {
        let expected = RunOptions {
            bots: ["a.elf".into(), "b.elf".into()],
            seed: 1,
            render: false,
            delay: Duration::from_millis(100),
            replay: None,
        };
        assert_eq!(parse_line("run a.elf b.elf"), Ok(Command::Run(expected)));
    }

    #[test]
    fn run_accepts_options_in_any_order() {
        let expected = RunOptions {
            bots: ["a.elf".into(), "b.elf".into()],
            seed: u64::MAX,
            render: true,
            delay: Duration::ZERO,
            replay: Some("out.replay".into()),
        };
        let line =
            "run --render a.elf --seed 18446744073709551615 --delay 0 b.elf --replay out.replay";
        assert_eq!(parse_line(line), Ok(Command::Run(expected)));
    }

    #[test]
    fn verify_takes_no_bots_or_both() {
        let verify = |bots| {
            Ok(Command::Verify(VerifyOptions {
                replay: "r".into(),
                bots,
            }))
        };
        assert_eq!(parse_line("verify r"), verify(None));
        let bots = ["a".into(), "b".into()];
        assert_eq!(parse_line("verify r a b"), verify(Some(bots)));
        assert!(parse_line("verify r a").is_err());
        assert!(parse_line("verify r a b c").is_err());
        assert!(parse_line("verify").is_err());
    }

    #[test]
    fn mistakes_are_reported() {
        for line in [
            "",
            "fight a b",
            "run a",
            "run a b c",
            "run a b --seed",
            "run a b --seed -1",
            "run a b --sed 1",
            "verify r --fast",
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }
}
