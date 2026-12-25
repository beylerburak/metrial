//! Remote backup storage clients: S3-compatible (SigV4) and Google Drive (OAuth 2.0, drive.file).
//! Both stream files from and to disk in bounded chunks; errors never carry credentials, request
//! URLs or response bodies.
pub mod gdrive;
pub mod panel_state;
mod s3;
pub use s3::{S3, S3Config, Trust};

/// Most objects one folder of a destination is listed to. A repository there may be the
/// customer's; metrial's largest folder (`data`, one pack per ~16 MiB stored) reaches this at
/// 16 TiB.
pub const MAX_LISTED: usize = 1_000_000;

/// Pages of at most 1000 names a listing may take: [`MAX_LISTED`] in full pages, with room for
/// short ones, but not for a server that pages forever.
const MAX_LIST_PAGES: usize = 4 * MAX_LISTED / 1000;

/// `Err` once a listing is larger than any metrial writes.
fn within_listing(names: usize, pages: usize) -> std::io::Result<()> {
    if names > MAX_LISTED || pages > MAX_LIST_PAGES {
        return Err(std::io::Error::other(
            "the folder at the destination holds more objects than a backup repository has",
        ));
    }
    Ok(())
}

/// Streams a download into the new file `path`, at most `max` bytes. The far end may be a
/// customer's own bucket or drive, which can answer with anything, an endless stream too. A
/// partial file is removed.
pub(crate) async fn save_download(
    mut response: reqwest::Response,
    path: &std::path::Path,
    max: u64,
    store: &str,
) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let too_large = || {
        std::io::Error::other(format!(
            "the {store} object is larger than expected (at most {max} bytes): it was changed \
             at the destination, or the server has no room for it"
        ))
    };
    if response.content_length().is_some_and(|n| n > max) {
        return Err(too_large());
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .await?;
    let saved = async {
        let mut written = 0u64;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| std::io::Error::other(format!("{store} download interrupted")))?
        {
            written = written.saturating_add(chunk.len() as u64);
            if written > max {
                return Err(too_large());
            }
            file.write_all(&chunk).await?;
        }
        file.sync_all().await
    }
    .await;
    if saved.is_err() {
        drop(file);
        let _ = tokio::fs::remove_file(path).await;
    }
    saved
}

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
