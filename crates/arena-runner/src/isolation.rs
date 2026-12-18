//! Checks from the inside that the runner is isolated. The end-to-end tests run this in the
//! real container, so a mistake in its configuration is noticed.

use std::fs::{self, File};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

/// Tries to do what must be impossible, and returns what was possible. `addresses` are
/// `host:port` pairs that must not be reachable.
pub fn problems(addresses: &[String]) -> Vec<String> {
    let mut problems = Vec::new();

    for address in addresses {
        if can_connect(address) {
            problems.push(format!("can connect to {address}"));
        }
    }
    match fs::read_dir("/sys/class/net") {
        Ok(entries) => {
            for name in entries.flatten().map(|entry| entry.file_name()) {
                if name != "lo" && is_up(&name.to_string_lossy()) {
                    problems.push(format!("has the network interface {name:?}"));
                }
            }
        }
        Err(error) => problems.push(format!("cannot list network interfaces: {error}")),
    }

    for dir in ["/", "/tmp", "/etc", "/usr", "/var", "/home"] {
        let path = Path::new(dir).join("isolation-test");
        if File::create(&path).is_ok() {
            let _ = fs::remove_file(&path);
            problems.push(format!("can write to {dir}"));
        }
    }

    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    for (field, expected, meaning) in [
        ("Uid", None, "runs as root"),
        ("CapEff", Some("0000000000000000"), "has capabilities"),
        ("CapBnd", Some("0000000000000000"), "can gain capabilities"),
        ("NoNewPrivs", Some("1"), "can gain privileges"),
        ("Seccomp", Some("2"), "can make every system call"),
    ] {
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))
            .and_then(|values| values.split_whitespace().next());
        let is_good = match expected {
            Some(expected) => value == Some(expected),
            None => value.is_some_and(|uid| uid != "0"),
        };
        if !is_good {
            problems.push(format!("{meaning} ({field} is {value:?})"));
        }
    }
    problems
}

fn can_connect(address: &str) -> bool {
    let Ok(resolved) = address.to_socket_addrs() else {
        return false;
    };
    resolved
        .into_iter()
        .any(|address| TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_ok())
}

/// The kernel creates some unused tunnel interfaces in every network namespace.
fn is_up(interface: &str) -> bool {
    fs::read_to_string(format!("/sys/class/net/{interface}/operstate"))
        .is_ok_and(|state| state.trim() != "down")
}
