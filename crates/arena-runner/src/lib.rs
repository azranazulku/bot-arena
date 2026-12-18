#![forbid(unsafe_code)]
//! Plays matches in a place without network, database or secrets.
//!
//! The worker sends a match over a Unix socket. The runner starts a new process for it,
//! stops that process if it takes too long, and sends back what it wrote. The worker must
//! not trust the answer, because untrusted bots ran on this side.

pub mod client;
pub mod isolation;
pub mod match_process;
pub mod protocol;
pub mod server;
