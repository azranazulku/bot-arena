#![forbid(unsafe_code)]
//! Plays and verifies Bot Arena matches on the command line.

mod args;
mod render;

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use arena_engine::{Action, Outcome, Player, Replay, play};
use rv_core::Vm;

use args::{Command, RunOptions, VerifyOptions};

fn main() -> ExitCode {
    let command = match args::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("error: {message}\n\n{}", args::USAGE);
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::Run(options) => run(&options),
        Command::Verify(options) => verify(&options),
        Command::Help => writeln!(io::stdout(), "{}", args::USAGE).map_err(Into::into),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, for example because of `| head`.
        Err(error) if is_broken_pipe(&*error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(error: &(dyn Error + 'static)) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
}

fn run(options: &RunOptions) -> Result<(), Box<dyn Error>> {
    let [first, second] = &options.bots;
    let replay = play(options.seed, [load_bot(first)?, load_bot(second)?]);

    // Save first, so the replay is not lost if displaying the match is interrupted.
    if let Some(path) = &options.replay {
        fs::write(path, replay.to_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }

    let names = options.bots.each_ref().map(|path| name_of(path));
    let mut out = io::stdout().lock();
    if options.render {
        render::show(&mut out, &replay, &names, options.delay)?;
    }
    print_summary(&mut out, &replay, &names)?;
    if let Some(path) = &options.replay {
        writeln!(out, "Replay saved to {}", path.display())?;
    }
    Ok(())
}

fn verify(options: &VerifyOptions) -> Result<(), Box<dyn Error>> {
    let path = options.replay.display();
    let file = fs::read(&options.replay).map_err(|error| format!("cannot read {path}: {error}"))?;
    let replay = Replay::from_bytes(&file).map_err(|error| format!("{path}: {error}"))?;
    let checked = match &options.bots {
        Some([first, second]) => {
            replay
                .verify_with_bots([load_bot(first)?, load_bot(second)?])
                .map_err(|error| format!("{path} is not a match between these bots: {error}"))?;
            "every turn matches the given bots"
        }
        None => {
            replay
                .verify()
                .map_err(|error| format!("{path} is not valid: {error}"))?;
            "the result follows from the recorded actions (bots not checked)"
        }
    };
    writeln!(io::stdout(), "OK: {checked}")?;
    Ok(())
}

fn load_bot(path: &Path) -> Result<Vm, String> {
    let shown = path.display();
    let file = fs::read(path).map_err(|error| format!("cannot read {shown}: {error}"))?;
    Vm::from_elf(&file).map_err(|error| format!("cannot load {shown}: {error:?}"))
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn print_summary(out: &mut impl Write, replay: &Replay, names: &[String; 2]) -> io::Result<()> {
    let [first, second] = names;
    let result = match replay.result.outcome {
        Outcome::Win(Player::One) => format!("{first} (A) wins"),
        Outcome::Win(Player::Two) => format!("{second} (B) wins"),
        Outcome::Draw => "Draw".to_owned(),
    };
    writeln!(
        out,
        "{result} after {} turns (seed {})",
        replay.turns.len(),
        replay.seed
    )?;

    let width = names.iter().map(|name| name.chars().count()).max();
    let width = width.unwrap_or(0);
    let shots = render::count_shots(replay);
    for (player, name) in names.iter().enumerate() {
        let count = |action| {
            let turns = replay.turns.iter();
            turns.filter(|turn| turn.actions[player] == action).count()
        };
        let (fired, hits) = shots[player];
        write!(
            out,
            "  {} {name:width$}  health {}, {hits}/{fired} shots hit, {} moves, {} scans, {} waits",
            ["A", "B"][player],
            replay.result.health[player],
            count(Action::Forward),
            count(Action::Scan),
            count(Action::Wait),
        )?;
        if let Some(crash) = replay.result.crashes[player] {
            write!(out, ", crashed in turn {}: {:?}", crash.turn, crash.reason)?;
        }
        writeln!(out)?;
    }
    Ok(())
}
