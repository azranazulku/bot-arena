#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;

use arena_runner::server::{Config, MATCH_TIMEOUT, bind, serve};
use arena_runner::{isolation, match_process};

const USAGE: &str = "\
Usage:
  arena-runner serve <socket> <parallel matches>
  arena-runner match                      plays one match, used by `serve`
  arena-runner ping <socket>              checks that `serve` is running
  arena-runner check-isolation [<host:port>...]";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["serve", socket, parallel] => run_server(socket, parallel),
        ["match"] => match_process::run(&mut io::stdin().lock(), &mut io::stdout().lock())
            .map_err(Into::into),
        ["ping", socket] => UnixStream::connect(socket).map(drop).map_err(Into::into),
        ["check-isolation", addresses @ ..] => check_isolation(addresses),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_server(socket: &str, parallel: &str) -> Result<(), Box<dyn Error>> {
    let parallel: usize = parallel.parse()?;
    if parallel == 0 {
        return Err("at least one match must be possible".into());
    }
    let config = Config {
        program: env::current_exe()?
            .into_os_string()
            .into_string()
            .map_err(|_| "the path of this program is not valid text")?,
        arguments: vec!["match".into()],
        timeout: MATCH_TIMEOUT,
    };
    let listener = bind(Path::new(socket))?;
    eprintln!("playing up to {parallel} matches at a time");
    serve(&listener, parallel, &config);
    Ok(())
}

fn check_isolation(addresses: &[&str]) -> Result<(), Box<dyn Error>> {
    let addresses: Vec<String> = addresses.iter().map(ToString::to_string).collect();
    let problems = isolation::problems(&addresses);
    if problems.is_empty() {
        println!("isolated");
        Ok(())
    } else {
        Err(problems.join("\n       ").into())
    }
}
