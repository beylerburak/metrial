//! Remote backup storage clients: S3-compatible (SigV4) and Google Drive (OAuth 2.0, drive.file).
//! Both stream files from and to disk in bounded chunks; errors never carry credentials, request
//! URLs or response bodies.
pub mod gdrive;
pub mod panel_state;
mod s3;
pub use s3::{S3, S3Config, Trust};

/// A destination whose credentials were revoked or expired (Google `invalid_grant`): the user
/// must connect it again.
#[derive(Debug)]
pub struct Revoked;
impl std::fmt::Display for Revoked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("access was revoked or expired: connect the destination again")
    }
}
impl std::error::Error for Revoked {}

/// Whether `e` means the destination needs a new connection.
pub fn is_revoked(e: &std::io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<Revoked>())
}
