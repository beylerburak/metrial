//! Bridges between async HTTP bodies and the host's descriptors, with backpressure and a
//! minimum pace ([`limits`](super::limits)) so a stalled client cannot pin a helper thread
//! forever. The body goes into the write end of a pipe whose read end is handed to the host; a
//! ZIP comes back through a pipe.

use std::{io, os::fd::OwnedFd};

use axum::body::{Body, Bytes};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::unix::pipe,
    sync::{OwnedSemaphorePermit, mpsc, oneshot},
    task::JoinHandle,
    time::Instant,
};
use tokio_stream::StreamExt;

use super::limits::{DOWNLOAD_PACE, Pace, UPLOAD_PACE};
use crate::core::{Core, CoreError, CoreResult, files, files::pipe::pipe as os_pipe};

fn internal(e: io::Error) -> CoreError {
    CoreError::Internal(e.to_string())
}

/// Copies the request body into a pipe. Returns the read end (for the host) and the task that
/// fills it; its result tells whether the body arrived completely (a stalled or broken client
/// ends the pipe early, which the reader cannot tell from the end of the data).
pub fn feed(body: Body) -> CoreResult<(OwnedFd, JoinHandle<io::Result<()>>)> {
    let (read, write) = os_pipe().map_err(internal)?;
    let mut tx = pipe::Sender::from_owned_fd(write).map_err(internal)?;
    let task = tokio::spawn(async move { copy(body, &mut tx, Pace::new(UPLOAD_PACE)).await });
    Ok((read, task))
}

async fn copy(
    body: Body,
    tx: &mut (impl AsyncWriteExt + Unpin),
    mut pace: Pace,
) -> io::Result<()> {
    let stalled = || io::Error::new(io::ErrorKind::TimedOut, "upload stalled");
    let mut frames = body.into_data_stream();
    loop {
        let waiting = Instant::now();
        match tokio::time::timeout(pace.left(), frames.next()).await {
            Ok(Some(Ok(bytes))) => {
                if !pace.record(waiting.elapsed(), bytes.len()) {
                    return Err(stalled());
                }
                tx.write_all(&bytes).await?;
            }
            Ok(Some(Err(e))) => return Err(io::Error::other(e)),
            Ok(None) => return Ok(()),
            Err(_) => {
                if !pace.record(pace.left(), 0) {
                    return Err(stalled());
                }
            }
        }
    }
}

/// How a download's bytes ended.
enum Sent {
    /// The source reached its end.
    All,
    /// The client went away.
    Gone,
}

/// Passes `source` to the response. Fails when the source does or the client is too slow.
async fn pump(
    mut source: impl AsyncRead + Unpin,
    tx: mpsc::Sender<Bytes>,
    mut pace: Pace,
) -> io::Result<Sent> {
    let stalled = || io::Error::new(io::ErrorKind::TimedOut, "download stalled");
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = source.read(&mut buf).await?;
        if n == 0 {
            return Ok(Sent::All);
        }
        let send = tx.send(Bytes::copy_from_slice(&buf[..n]));
        tokio::pin!(send);
        loop {
            let waiting = Instant::now();
            match tokio::time::timeout(pace.left(), &mut send).await {
                Ok(Ok(())) => {
                    if !pace.record(waiting.elapsed(), n) {
                        return Err(stalled());
                    }
                    break;
                }
                Ok(Err(_)) => return Ok(Sent::Gone),
                Err(_) => {
                    if !pace.record(pace.left(), 0) {
                        return Err(stalled());
                    }
                }
            }
        }
    }
}

/// The body of what [`pump`] sends: its chunks, then a clean end only if `outcome` says so.
/// Nothing here waits for the client, so the pump never blocks to report a failure.
fn checked_body(
    chunks: mpsc::Receiver<Bytes>,
    outcome: oneshot::Receiver<Result<(), String>>,
) -> Body {
    let state = Some((chunks, outcome));
    Body::from_stream(futures_util::stream::unfold(state, |state| async move {
        let (mut chunks, outcome) = state?;
        if let Some(chunk) = chunks.recv().await {
            return Some((Ok(chunk), Some((chunks, outcome))));
        }
        match outcome.await {
            Ok(Ok(())) => None,
            Ok(Err(why)) => Some((Err(io::Error::other(why)), None)),
            Err(_) => Some((Err(io::Error::other("the download was cut off")), None)),
        }
    }))
}

/// A response body that receives a ZIP while the host writes it. The outcome of the packing
/// arrives after the data: if it failed the body ends with an error (the connection is cut)
/// instead of a clean end, so the client never takes a truncated archive for a whole one.
/// `slot` is held as long as the host packs.
pub fn zip_body(
    core: Core,
    subscription_id: i64,
    paths: Vec<String>,
    slot: OwnedSemaphorePermit,
) -> CoreResult<Body> {
    let (read, write) = os_pipe().map_err(internal)?;
    let rx = pipe::Receiver::from_owned_fd(read).map_err(internal)?;
    let packing = tokio::spawn(async move {
        let _slot = slot;
        files::zip_to(&core, subscription_id, paths, write).await
    });
    let (tx, chunks) = mpsc::channel(4);
    let (report, outcome) = oneshot::channel();
    tokio::spawn(async move {
        // A stalled or vanished client drops the read end here: the host's writes then fail.
        let result = match pump(rx, tx, Pace::new(DOWNLOAD_PACE)).await {
            Ok(Sent::Gone) => return,
            Ok(Sent::All) => match packing.await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            },
            Err(e) => Err(e.to_string()),
        };
        if let Err(why) = &result {
            eprintln!("zip download of subscription {subscription_id} failed: {why}");
        }
        let _ = report.send(result);
    });
    Ok(checked_body(chunks, outcome))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, time::Duration};

    async fn drain(fd: OwnedFd) -> String {
        tokio::task::spawn_blocking(move || {
            let mut text = String::new();
            std::fs::File::from(fd).read_to_string(&mut text).unwrap();
            text
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn the_body_streams_into_the_pipe() {
        let body = Body::from(vec![b'x'; 300_000]);
        let (fd, task) = feed(body).unwrap();
        assert_eq!(drain(fd).await.len(), 300_000);
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_broken_body_is_reported_by_the_feeder() {
        let chunks: Vec<io::Result<Bytes>> =
            vec![Ok(Bytes::from("ab")), Err(io::Error::other("cut"))];
        let body = Body::from_stream(tokio_stream::iter(chunks));
        let (fd, task) = feed(body).unwrap();
        // The reader just sees the end; the task tells why.
        assert_eq!(drain(fd).await, "ab");
        assert!(task.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn a_client_that_takes_nothing_is_cut_off() {
        let (tx, chunks) = mpsc::channel(1);
        let pace = Pace::new((Duration::from_millis(100), 1024));
        // Endless source; nothing reads the channel.
        let result = pump(tokio::io::repeat(0), tx, pace).await;
        assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
        drop(chunks);
    }

    #[tokio::test]
    async fn a_cut_off_download_never_ends_cleanly() {
        let (tx, chunks) = mpsc::channel(4);
        let (report, outcome) = oneshot::channel();
        tx.send(Bytes::from("half")).await.unwrap();
        drop(tx);
        report.send(Err("download stalled".into())).unwrap();
        let body = checked_body(chunks, outcome);
        assert!(axum::body::to_bytes(body, 1024).await.is_err());
    }

    #[tokio::test]
    async fn a_silent_upload_is_cut_off() {
        let body = Body::from_stream(tokio_stream::pending::<io::Result<Bytes>>());
        let pace = Pace::new((Duration::from_millis(100), 1024));
        let result = copy(body, &mut tokio::io::sink(), pace).await;
        assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
    }
}
