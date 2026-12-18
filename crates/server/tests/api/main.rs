//! Tests of the HTTP API with a real PostgreSQL and a fake GitHub. They are ignored by
//! default, because they need `DATABASE_URL`; see the README.

mod arena;
mod auth;
mod common;
