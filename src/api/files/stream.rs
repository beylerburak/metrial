//! Bridges between async HTTP bodies and the host's descriptors, with backpressure and an idle
//! deadline so a stalled client cannot pin a helper thread forever. The body goes into the
//! write end of a pipe whose read end is handed to the host; a ZIP comes back through a pipe.

use std::{io, os::fd::OwnedFd, time::Duration};

use axum::body::{Body, Bytes};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::unix::pipe,
    sync::mpsc,
    task::JoinHandle,
};
use tokio_stream::{StreamExt, wrappers::ReceiverStream};

use crate::core::{Core, CoreError, CoreResult, files, files::pipe::pipe as os_pipe};

/// A request body that sends nothing for this long fails the chunk.
const IDLE: Duration = Duration::from_secs(60);

fn internal(e: io::Error) -> CoreError {
    CoreError::Internal(e.to_string())
}

/// Copies the request body into a pipe. Returns the read end (for the host) and the task that
/// fills it; its result tells whether the body arrived completely (a stalled or broken client
/// ends the pipe early, which the reader cannot tell from the end of the data).
pub fn feed(body: Body) -> CoreResult<(OwnedFd, JoinHandle<io::Result<()>>)> {
    let (read, write) = os_pipe().map_err(internal)?;
    let mut tx = pipe::Sender::from_owned_fd(write).map_err(internal)?;
    let task = tokio::spawn(async move {
        let mut frames = body.into_data_stream();
        loop {
            match tokio::time::timeout(IDLE, frames.next()).await {
                Ok(Some(Ok(bytes))) => tx.write_all(&bytes).await?,
                Ok(Some(Err(e))) => return Err(io::Error::other(e)),
                Ok(None) => return Ok(()),
                Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "upload stalled")),
            }
        }
    });
    Ok((read, task))
}

/// A response body that receives a ZIP while the host writes it. The outcome of the packing
/// arrives after the data: if it failed the body ends with an error (the connection is cut)
/// instead of a clean end, so the client never takes a truncated archive for a whole one.
pub fn zip_body(core: Core, subscription_id: i64, paths: Vec<String>) -> CoreResult<Body> {
    let (read, write) = os_pipe().map_err(internal)?;
    let mut rx = pipe::Receiver::from_owned_fd(read).map_err(internal)?;
    let packing =
        tokio::spawn(async move { files::zip_to(&core, subscription_id, paths, write).await });
    let (tx, out) = mpsc::channel::<io::Result<Bytes>>(4);
    tokio::spawn(async move {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match rx.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    if tx
                        .send(Ok(Bytes::copy_from_slice(&buf[..n])))
                        .await
                        .is_err()
                    {
                        // The client went away; dropping `rx` makes the host's writes fail.
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
        }
        let failure = match packing.await {
            Ok(Ok(_)) => return,
            Ok(Err(e)) => e.to_string(),
            Err(e) => e.to_string(),
        };
        eprintln!("zip download of subscription {subscription_id} failed: {failure}");
        let _ = tx.send(Err(io::Error::other(failure))).await;
    });
    Ok(Body::from_stream(ReceiverStream::new(out)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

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
}
