//! File manager API under `/subscriptions/:id/files`. Thin: parse, call
//! [`crate::core::files`], stream bodies in and out without buffering whole files.

mod limits;
mod stream;

use axum::{
    Extension, Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core, CoreError,
    files::{self, Deleted, DiskUsage, Entry, Extracted, Listing, TextFile, UploadState, Usage},
};
use crate::error::ApiResult;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    let base = "/subscriptions/{id}/files";
    let route = |p: &str| format!("{base}{p}");
    Router::new()
        .route(base, get(list))
        .route(&route("/stat"), get(stat))
        .route(
            &route("/text"),
            // JSON-escaped 2 MiB text can be larger than the default 2 MB body limit.
            get(read_text)
                .put(write_text)
                .layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(&route("/file"), post(create_file))
        .route(&route("/dir"), post(create_dir))
        .route(&route("/move"), post(rename))
        .route(&route("/copy"), post(copy))
        .route(&route("/delete"), post(delete))
        .route(&route("/chmod"), post(chmod))
        .route(&route("/zip"), post(zip))
        .route(&route("/extract"), post(extract))
        .route(&route("/usage"), get(usage))
        .route(&route("/download"), get(download))
        .route(&route("/uploads"), post(begin_upload))
        .route(
            &route("/uploads/{upload}"),
            get(upload_status).put(upload_chunk).delete(cancel_upload),
        )
        .route(&route("/uploads/{upload}/finish"), post(finish_upload))
}

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
}

async fn list(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Listing>> {
    Ok(Json(files::list(&core, id, &q.path).await?))
}

async fn stat(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Entry>> {
    Ok(Json(files::stat(&core, id, &q.path).await?))
}

async fn read_text(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<TextFile>> {
    Ok(Json(files::read_text(&core, id, &q.path).await?))
}

#[derive(Deserialize)]
pub struct WriteText {
    path: String,
    text: String,
}

async fn write_text(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<WriteText>,
) -> ApiResult<Json<Entry>> {
    Ok(Json(
        files::write_text(&core, &actor, id, &b.path, b.text).await?,
    ))
}

#[derive(Deserialize)]
pub struct PathBody {
    path: String,
}

async fn create_file(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<PathBody>,
) -> ApiResult<(StatusCode, Json<Entry>)> {
    let entry = files::create_file(&core, &actor, id, &b.path).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn create_dir(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<PathBody>,
) -> ApiResult<(StatusCode, Json<Entry>)> {
    let entry = files::create_dir(&core, &actor, id, &b.path).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

#[derive(Deserialize)]
pub struct FromTo {
    from: String,
    to: String,
}

async fn rename(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<FromTo>,
) -> ApiResult<Json<Entry>> {
    Ok(Json(
        files::rename(&core, &actor, id, &b.from, &b.to).await?,
    ))
}

async fn copy(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<FromTo>,
) -> ApiResult<Json<Usage>> {
    Ok(Json(files::copy(&core, &actor, id, &b.from, &b.to).await?))
}

#[derive(Deserialize)]
pub struct DeleteBody {
    paths: Vec<String>,
    /// Must be `true`: deletes are recursive and cannot be undone.
    #[serde(default)]
    confirm: bool,
}

async fn delete(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<DeleteBody>,
) -> ApiResult<Json<Deleted>> {
    if !b.confirm {
        return Err(CoreError::invalid("deleting files needs confirm: true").into());
    }
    Ok(Json(files::delete(&core, &actor, id, &b.paths).await?))
}

#[derive(Deserialize)]
pub struct ChmodBody {
    path: String,
    /// Octal, e.g. `"755"`.
    mode: String,
}

async fn chmod(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<ChmodBody>,
) -> ApiResult<Json<Entry>> {
    let mode = files::parse_mode(&b.mode)?;
    Ok(Json(files::chmod(&core, &actor, id, &b.path, mode).await?))
}

#[derive(Deserialize)]
pub struct ZipBody {
    paths: Vec<String>,
    destination: String,
}

async fn zip(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<ZipBody>,
) -> ApiResult<(StatusCode, Json<Usage>)> {
    let usage = files::zip(&core, &actor, id, &b.paths, &b.destination).await?;
    Ok((StatusCode::CREATED, Json(usage)))
}

#[derive(Deserialize)]
pub struct ExtractBody {
    path: String,
    destination: Option<String>,
}

async fn extract(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<ExtractBody>,
) -> ApiResult<(StatusCode, Json<Extracted>)> {
    let done = files::extract(&core, &actor, id, &b.path, b.destination.as_deref()).await?;
    Ok((StatusCode::CREATED, Json(done)))
}

async fn usage(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<DiskUsage>> {
    Ok(Json(files::usage(&core, id).await?))
}

#[derive(Deserialize)]
pub struct DownloadQuery {
    /// One file or folder.
    path: Option<String>,
    /// Several, as a JSON array of paths; always a ZIP.
    paths: Option<String>,
}

/// One file streams as is; a folder or several paths stream as a ZIP built on the fly.
async fn download(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<DownloadQuery>,
) -> ApiResult<Response> {
    let paths: Vec<String> = match (q.path, q.paths) {
        (Some(p), None) => vec![p],
        (None, Some(list)) => serde_json::from_str(&list)
            .map_err(|_| CoreError::invalid("paths must be a JSON array of strings"))?,
        _ => return Err(CoreError::invalid("give either path or paths").into()),
    };
    if let [one] = paths.as_slice() {
        let entry = files::stat(&core, id, one).await?;
        if matches!(entry.kind, files::EntryKind::File) {
            let d = files::open_download(&core, id, one).await?;
            let body = Body::from_stream(tokio_util::io::ReaderStream::new(
                tokio::fs::File::from_std(d.file),
            ));
            return Ok(attachment(body, &d.name, Some(d.size)));
        }
    }
    // Fail with a proper status before the stream starts when something is missing.
    for p in &paths {
        files::stat(&core, id, p).await?;
    }
    let name = match paths.as_slice() {
        [one] => format!(
            "{}.zip",
            files::normalize(one)?.rsplit('/').next().unwrap_or("files")
        ),
        _ => "files.zip".to_string(),
    };
    let slot = limits::CALLER_ZIPS
        .take(&limits::caller(&actor))
        .ok_or_else(|| {
            CoreError::conflict(format!(
                "you already have {} ZIP downloads running: wait for one to finish",
                limits::ZIPS_PER_CALLER
            ))
        })?;
    Ok(attachment(
        stream::zip_body(core, id, paths, slot)?,
        &name,
        None,
    ))
}

/// Forces a download (never rendered on the panel origin).
fn attachment(body: Body, name: &str, size: Option<u64>) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(v) = HeaderValue::from_str(&content_disposition(name)) {
        headers.insert(header::CONTENT_DISPOSITION, v);
    }
    if let Some(size) = size {
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    }
    response
}

/// `attachment; filename="ascii"; filename*=UTF-8''percent-encoded` (RFC 6266).
fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[derive(Deserialize)]
pub struct BeginUpload {
    path: String,
    size: u64,
}

async fn begin_upload(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(b): Json<BeginUpload>,
) -> ApiResult<(StatusCode, Json<UploadState>)> {
    let state = files::begin_upload(&core, &actor, id, &b.path, b.size).await?;
    Ok((StatusCode::CREATED, Json(state)))
}

async fn upload_status(
    State(core): State<Core>,
    Path((id, upload)): Path<(i64, String)>,
) -> ApiResult<Json<UploadState>> {
    Ok(Json(files::upload_status(&core, id, &upload).await?))
}

#[derive(Deserialize)]
pub struct ChunkQuery {
    offset: u64,
}

/// `PUT .../uploads/:upload?offset=N` with the raw bytes as body, streamed to disk.
async fn upload_chunk(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, upload)): Path<(i64, String)>,
    Query(q): Query<ChunkQuery>,
    body: Body,
) -> ApiResult<Json<UploadState>> {
    // The caller's own limit first, so their waiting chunks take none of the shared ones.
    let _own = limits::CALLER_UPLOADS
        .wait(&limits::caller(&actor))
        .await?;
    let _permit = limits::UPLOADS
        .acquire()
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let (source, fed) = stream::feed(body)?;
    let state = files::upload_chunk(&core, id, &upload, q.offset, source).await?;
    // The host saw the end of the pipe; whether that was the end of the body or a stalled or
    // broken client only the feeder knows.
    match fed.await {
        Ok(Ok(())) => Ok(Json(state)),
        Ok(Err(e)) => Err(CoreError::conflict(e.to_string()).into()),
        Err(e) => Err(CoreError::Internal(e.to_string()).into()),
    }
}

async fn finish_upload(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, upload)): Path<(i64, String)>,
) -> ApiResult<(StatusCode, Json<Entry>)> {
    let entry = files::finish_upload(&core, &actor, id, &upload).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn cancel_upload(
    State(core): State<Core>,
    Path((id, upload)): Path<(i64, String)>,
) -> ApiResult<StatusCode> {
    files::cancel_upload(&core, id, &upload).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::content_disposition;

    #[test]
    fn content_disposition_is_safe() {
        assert_eq!(
            content_disposition("a b.txt"),
            "attachment; filename=\"a b.txt\"; filename*=UTF-8''a%20b.txt"
        );
        let header = content_disposition("ş\"\r\n.zip");
        assert!(!header.contains('\r') && !header.contains('\n'));
        assert!(header.starts_with("attachment; filename=\"____.zip\""));
    }
}
