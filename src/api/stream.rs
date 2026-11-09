//! Streaming request and response bodies (database import/export) without buffering.

use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};

use axum::body::{Body, BodyDataStream, Bytes};
use futures_util::{Stream, stream};
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

use crate::hosting::database::Dump;

/// A request body as `AsyncRead`. Fails (instead of ending early) when the client aborts or
/// more than `limit` bytes arrive, so a consumer never mistakes a cut-off upload for a whole one.
pub struct BodyReader {
    stream: BodyDataStream,
    chunk: Bytes,
    remaining: u64,
}

impl BodyReader {
    pub fn new(body: Body, limit: u64) -> Self {
        Self {
            stream: body.into_data_stream(),
            chunk: Bytes::new(),
            remaining: limit,
        }
    }
}

impl AsyncRead for BodyReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        while self.chunk.is_empty() {
            match Pin::new(&mut self.stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(Ok(())),
                Poll::Ready(Some(Err(e))) => return Poll::Ready(Err(io::Error::other(e))),
                Poll::Ready(Some(Ok(chunk))) => {
                    let len = chunk.len() as u64;
                    if len > self.remaining {
                        return Poll::Ready(Err(io::Error::other("the file is too large")));
                    }
                    self.remaining -= len;
                    self.chunk = chunk;
                }
            }
        }
        let n = self.chunk.len().min(buf.remaining());
        let part = self.chunk.split_to(n);
        buf.put_slice(&part);
        Poll::Ready(Ok(()))
    }
}

/// A running dump as a response body. A client error after the last byte aborts the body,
/// so the download fails instead of looking complete.
pub fn dump_body(dump: Dump) -> Body {
    let chunks = stream::unfold(Some(dump), |state| async move {
        let mut dump = state?;
        let mut buf = vec![0u8; 64 * 1024];
        match dump.stdout.read(&mut buf).await {
            Ok(0) => match dump.finish().await {
                Ok(()) => None,
                Err(e) => {
                    eprintln!("database export: {e}");
                    Some((Err(io::Error::other(e.to_string())), None))
                }
            },
            Ok(n) => {
                buf.truncate(n);
                Some((Ok(Bytes::from(buf)), Some(dump)))
            }
            Err(e) => Some((Err(e), None)),
        }
    });
    Body::from_stream(chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_body_and_enforces_limit() {
        let mut s = String::new();
        BodyReader::new(Body::from("SELECT 1;"), 100)
            .read_to_string(&mut s)
            .await
            .unwrap();
        assert_eq!(s, "SELECT 1;");
        let mut s = String::new();
        let err = BodyReader::new(Body::from("SELECT 1;"), 4)
            .read_to_string(&mut s)
            .await;
        assert!(err.is_err());
    }
}
