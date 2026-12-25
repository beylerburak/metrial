# Subscription file engine

Blocking, Linux-only engine; `src/core/files` wires it to HTTP, CLI, MCP and UI. No DB,
root subprocess helpers, migrations or daemon. The core adapter must authorize the
subscription, obtain its **trusted** `SiteSpec` and `HostingConfig`, enforce plan limits,
and write action-log entries. Never deserialize these two trusted objects from requests.
Use `HostingConfig::from_env()` so `METRIAL_SYSTEM=1` enables identity switching.

## Public API

All methods use `&self` except the constructor. `Result<T>` means
`std::result::Result<T, FilesError>`. Inputs `str`, `String`, integers, `Upload`,
`ArchiveFormat`, `Limits` and outputs `Entry`, `EntryKind`, `Usage`, `FilesError` are
Serde serializable. Streams and the trusted `Files` handle are intentionally not.

```rust
Files::new(cfg: &HostingConfig, site: &SiteSpec, limits: Limits) -> Result<Files>
list(path: &str) -> Result<Vec<Entry>>
stat(path: &str) -> Result<Entry>
read_text(path: &str) -> Result<String>
write_text(path: &str, text: &str) -> Result<()>
create_file(path: &str) -> Result<()>
create_dir(path: &str) -> Result<()>
rename(source: &str, destination: &str) -> Result<()>
copy(source: &str, destination: &str) -> Result<Usage>
delete(path: &str) -> Result<()>
chmod(path: &str, mode: u32) -> Result<()>
upload(path: &str, reader: &mut (impl Read + Send)) -> Result<()>
begin_upload(path: &str) -> Result<Upload>
upload_chunk(upload: &Upload, offset: u64, reader: &mut (impl Read + Send)) -> Result<u64>
finish_upload(upload: &Upload, expected_size: u64) -> Result<()>
cancel_upload(upload: &Upload) -> Result<()>
download(path: &str) -> Result<std::fs::File>
archive_zip(selected: &[String], destination: &str) -> Result<Usage>
extract(source: &str, destination: &str, format: ArchiveFormat) -> Result<Usage>
disk_usage() -> Result<Usage>
```

Call from a blocking executor, never a Tokio reactor thread. Each call creates and joins
one dedicated OS thread. Streaming uploads consume a caller-provided `Read + Send`
without whole-file buffering. Adapters must bridge async bodies with bounded backpressure,
limit concurrency, and impose read/body deadlines; the engine has no network timeout.
Downloads return a read-only descriptor opened under the subscription identity, whose
`Read + Seek` implementation can be streamed by the adapter without reopening a path.

## Identity and path boundary

The existing `guard::site_dir` validates the subscription home. Its directory handle is
pinned at construction; vhosts root and its parents must remain administrator-owned.
Every operation reopens this handle after dropping privileges, then uses **cap-std**
directory-relative access: path resolution remains inside this home even during symlink
swaps. No change to existing guard callers. Absolute paths, any `..`, backslashes, NUL,
special files and the `.metrial-files-*` namespace are rejected. Empty/`.` paths denote
home for listing/stat only; home cannot be mutated. Stat/list report symlinks and their
raw targets; other operations reject links (including internal/dangling links). Recursive
delete unlinks child links without following them. cap-std remains the confinement boundary
if a concurrent swap defeats an earlier explicit metadata check. Files are opened with
`O_NOFOLLOW|O_NONBLOCK` and checked as regular files, preventing FIFO blocking on swaps.

In system mode the constructor resolves the validated subscription account with `id`
(no shell, cleared environment); UID/GID zero are refused. Each worker uses Linux **raw
syscalls** to clear supplementary groups, set all GIDs and the **effective** (and so filesystem)
UID, empty every capability set and set `PR_SET_NO_NEW_PRIVS`. Failures abort that worker before
customer I/O. The **real and saved UID stay the helper's**: `kill(2)` allows a signal when the
sender's real or effective UID equals the target's real or saved UID, and a `SIGKILL`/`SIGSTOP`
aimed at one thread hits the whole process, so a worker with all three UIDs switched could be
signalled by the customer's own processes. File permission checks use the filesystem UID, GIDs
and groups only, so access is exactly the subscription user's. Because the real UID is still the
helper's, a worker starts no processes and uses no `access(2)`-style check. Raw syscalls are
essential: libc's NPTL credential wrappers would change **all** process threads. Worker
credentials are never restored or pooled; the thread exits. Caller credentials remain intact.
Root (or the equivalent credential-switching capabilities) is required in system mode. Dev mode uses the current user against the configured
`var/vhosts` tree. This is a filesystem/identity boundary, not a sandbox for executing
untrusted code; no external customer commands run in these workers.

## Semantics and limits

- Defaults: text 2 MiB, uploads 10 GiB, copied/expanded/archive input bytes 1 GiB,
  entries 100,000, recursion depth 128. Tune `Limits` from trusted plan state.
- Text reads require UTF-8. Names in metadata use lossy UTF-8; archive creation refuses
  non-UTF-8 paths. UI adapters should treat metadata names as display strings.
- Text writes, single-stream uploads and ZIP creation use random same-parent staging,
  fsync and atomic rename. Existing rwx mode is preserved; special bits are cleared.
  New published files are 0644, staging starts at 0600. Ownership is the subscription user;
  ACLs/xattrs/old ownership are not copied. A parent-directory fsync failure can be
  reported after the new file was already published.
- Rename uses POSIX replacement semantics. Copy requires a new destination and is
  recursive; it preserves file rwx bits, refuses links, and can leave partial content
  on failure. Delete is recursive. Chmod permits only 0000–0777.
- Upload state is a serializable `{path,id}` token plus a hidden staging file; persist
  tokens per subscription in adapters. Resume offset must exactly equal staging length;
  the returned offset is durable after fsync. Failed chunks truncate back to the old
  offset. Nonblocking exclusive flock serializes chunks/finish/cancel; contention is an
  error to retry. Finish checks expected size. The engine does not expire abandoned
  uploads: adapters must retain tokens and cancel them, and serialize lifecycle actions
  such as subscription deletion. Limits are per operation, not total disk quota.
- Extraction supports ZIP and gzip-compressed tar into a **new** destination directory,
  staged and renamed only on success. Existing files stay untouched on validation
  failure. Paths are validated independently; links (including tar hardlinks), devices,
  sparse/special tar entries are refused. Archive modes/owners are ignored. Entry count,
  declared and actual expanded bytes and depth are bounded. The entire decoded tar stream
  is additionally bounded (expanded byte cap + 1024 bytes/entry + 1024).
- Before parsing a ZIP, central-directory allocations are bounded to 16 MiB and entry
  count is checked. ZIP64 and multidisk archives are explicitly unsupported. Duplicate
  normalized extracted names fail; zip's reader may collapse exact duplicate central
  names, without overwriting an extracted file. Encrypted/unsupported codecs fail.
- Usage reports logical lengths (not allocated blocks), counts symlinks without following,
  includes hidden staging files and charges hardlinks per path. It is a bounded traversal,
  not an OS quota or snapshot; concurrent customer changes can cause errors/inexact totals.
- Wired by `src/core/files` (API, CLI, MCP); `archive_zip` is kept for its tests, the panel
  zips through `core::files::zip` so entry names are relative to the selection.

## Verification

```sh
cargo test
cargo clippy -- -D warnings
src/hosting/files/docker-test.sh
```

The Docker script builds the Rust test binary, runs the ignored identity test in an
`mt-files-*` disposable `php:8.3-fpm` container, and removes it on exit. It needs Docker
and a compatible glibc image; it never changes host accounts/shared services. Tests cover
traversal, symlink escapes/swaps, FIFO refusal, atomic replacement/failure, modes, offsets,
rollback/locking, ZIP slip/bombs/central-directory limits, tar traversal/links and limits.

On the current baseline, the exact Clippy command reports an existing
`clippy::collapsible_if` in `src/ui.rs:22`. This task does not change UI files.
`cargo clippy --all-targets -- -D warnings -A clippy::collapsible_if` checks the engine
and tests while allowing that baseline lint.
