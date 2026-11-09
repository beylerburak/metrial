//! Privilege separation. The panel's web process (`metrial serve`: HTTP UI/API, MCP over HTTP,
//! webhooks, schedulers) runs as the unprivileged `metrial` user without capabilities and keeps
//! the database, business logic, authentication and the action log. Every privileged hosting
//! effect is one typed request to the root helper (`metrial helper`) over a Unix socket; the
//! helper re-validates each argument and acts with its own configuration.
//! See `docs/privilege-separation.md`.

pub mod account;
pub mod check;
pub mod client;
pub mod fault;
pub mod ops;
mod peer;
pub mod server;
pub mod session;
mod wire;

pub use client::{Answer, Host};
pub use fault::{Fault, Kind};
pub use ops::{Ctx, Request};
