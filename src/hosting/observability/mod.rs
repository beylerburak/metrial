//! Subscription-scoped logging, access parsing and resource counters.
mod access;
mod config;
mod logs;
mod resources;
pub mod sitelogs;
pub use access::{Access, parse_access};
pub use config::{ensure_php_logs, remove_rotation, rotation};
pub use logs::{
    BATCH_BYTES, Batch, Chunk, LogQuery, as_log_user, batch_limited, chunk_back, journal, log_file,
    tail,
};
pub use resources::resources;
pub use sitelogs::{ensure_log_format, prepare_logs, remove_site_logs, vhost_stale};
#[cfg(test)]
mod chunk_tests;
#[cfg(test)]
mod tests;
