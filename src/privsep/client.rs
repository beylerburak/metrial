//! The one interface `core` uses for privileged hosting work, with two implementations:
//! in-process (development, tests, the root CLI on the shell) and the helper over its socket
//! (the panel service on a server, `METRIAL_HELPER_SOCKET`). Both run the same
//! `ops::dispatch`, including the boundary checks.

use std::{
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    sync::Arc,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{
    Fault, Kind,
    ops::{self, Ctx, Request},
    session::Session,
    wire,
};

/// Protocol version; the helper refuses other versions (both sides come from one binary).
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope {
    pub v: u32,
    pub req: Request,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reply {
    Ok {
        value: Value,
        /// The helper keeps a process for this request; the connection is now its session.
        #[serde(default)]
        session: bool,
    },
    Err(Fault),
}

#[derive(Clone)]
pub enum Host {
    Local(Arc<Ctx>),
    Helper(Arc<PathBuf>),
}

/// A result with descriptors and, for process-starting requests, the session.
pub struct Answer<T> {
    pub value: T,
    pub fds: Vec<OwnedFd>,
    pub session: Option<Session>,
}

impl Host {
    /// The helper when `METRIAL_HELPER_SOCKET` is set (the panel service on a server), else
    /// in-process with `ctx`.
    pub fn new(ctx: impl FnOnce() -> Ctx) -> Self {
        match std::env::var_os("METRIAL_HELPER_SOCKET").filter(|s| !s.is_empty()) {
            Some(path) => Host::Helper(Arc::new(PathBuf::from(path))),
            None => Host::Local(Arc::new(ctx())),
        }
    }

    pub fn is_helper(&self) -> bool {
        matches!(self, Host::Helper(_))
    }

    /// A request without descriptors whose answer is a value.
    pub fn call<T: DeserializeOwned>(&self, req: Request) -> Result<T, Fault> {
        let answer = self.call_with(req, &[])?;
        if !answer.fds.is_empty() || answer.session.is_some() {
            return Err(Fault::unavailable("unexpected descriptors from the helper"));
        }
        Ok(answer.value)
    }

    /// Like [`Host::call`] for operations that only report success; errors as `io::Error`.
    pub fn run(&self, req: Request) -> io::Result<()> {
        self.call::<()>(req).map_err(io::Error::from)
    }

    /// The general form: sends `fds` with the request and returns the answer's descriptors and
    /// session.
    pub fn call_with<T: DeserializeOwned>(
        &self,
        req: Request,
        fds: &[BorrowedFd<'_>],
    ) -> Result<Answer<T>, Fault> {
        match self {
            Host::Local(ctx) => {
                let owned = fds
                    .iter()
                    .map(|f| f.try_clone_to_owned())
                    .collect::<io::Result<Vec<_>>>()?;
                let done = ops::dispatch(ctx, req, owned)?;
                Ok(Answer {
                    value: decode(done.value)?,
                    fds: done.fds,
                    session: done.held.map(Session::Local),
                })
            }
            Host::Helper(path) => remote(path, req, fds),
        }
    }
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T, Fault> {
    serde_json::from_value(value)
        .map_err(|e| Fault::unavailable(format!("unexpected answer from the helper: {e}")))
}

fn remote<T: DeserializeOwned>(
    path: &std::path::Path,
    req: Request,
    fds: &[BorrowedFd<'_>],
) -> Result<Answer<T>, Fault> {
    let stream = UnixStream::connect(path).map_err(|e| {
        Fault::unavailable(format!(
            "cannot reach the metrial helper at {}: {e} (is metrial-helper.service running?)",
            path.display()
        ))
    })?;
    let body = serde_json::to_vec(&Envelope { v: VERSION, req })
        .map_err(|e| Fault::new(Kind::Other, e.to_string()))?;
    wire::send(&stream, &body, fds)
        .map_err(|e| Fault::unavailable(format!("helper: cannot send the request: {e}")))?;
    let (reply, got) = wire::recv(&stream)
        .map_err(|e| Fault::unavailable(format!("helper: no answer: {e}")))?
        .ok_or_else(|| Fault::unavailable("helper: closed the connection without an answer"))?;
    let reply: Reply = serde_json::from_slice(&reply)
        .map_err(|e| Fault::unavailable(format!("helper: bad answer: {e}")))?;
    match reply {
        Reply::Err(fault) => Err(fault),
        Reply::Ok { value, session } => Ok(Answer {
            value: decode(value)?,
            fds: got,
            session: session.then_some(Session::Remote(stream)),
        }),
    }
}

/// For callers that hold descriptors as owned values.
pub fn borrow(fds: &[OwnedFd]) -> Vec<BorrowedFd<'_>> {
    fds.iter().map(|f| f.as_fd()).collect()
}
