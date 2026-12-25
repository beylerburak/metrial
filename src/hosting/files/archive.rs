use super::*;
use super::{
    ops::charge,
    transfer::{open_new, publish, temp_name},
};
use std::io::{Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

impl Files {
    /// Creates a ZIP atomically. Selected paths retain their relative home paths.
    /// The panel uses `core::files::zip` (names relative to the selection's folder).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn archive_zip(&self, selected: &[String], destination: &str) -> Result<Usage> {
        let dest = path(destination, false)?;
        let sources: Vec<_> = selected
            .iter()
            .map(|p| path(p, false))
            .collect::<Result<_>>()?;
        if sources.is_empty() || sources.iter().any(|p| dest.starts_with(p)) {
            return Err(FilesError::InvalidInput(
                "empty selection or archive inside selection".into(),
            ));
        }
        self.run(|d| {
            checked(d, &dest)?;
            let tmp = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .join(temp_name()?);
            let result = (|| {
                let mut z = ZipWriter::new(open_new(d, &tmp)?);
                let mut u = Usage::default();
                for p in sources {
                    zip_tree(d, &p, &mut z, &self.limits, &mut u, 0)?;
                }
                z.finish()?.sync_all()?;
                publish(d, &tmp, &dest)?;
                Ok(u)
            })();
            let _ = d.remove_file(tmp);
            result
        })
    }
    /// Extract into a NEW directory. Failure removes staging; existing content is untouched.
    /// All links, special files and archive permissions are refused/ignored.
    pub fn extract(&self, source: &str, destination: &str, format: ArchiveFormat) -> Result<Usage> {
        let src = path(source, false)?;
        let dest = path(destination, false)?;
        self.run(|d| {
            checked(d, &src)?;
            checked(d, &dest)?;
            match d.symlink_metadata(&dest) {
                Ok(_) => {
                    return Err(FilesError::InvalidInput(
                        "extraction destination exists".into(),
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
            let tmp = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .join(temp_name()?);
            d.create_dir(&tmp)?;
            let result = (|| {
                let out = d.open_dir(&tmp)?;
                let input = super::transfer::regular(d, &src, false)?;
                if !input.metadata()?.is_file() {
                    return Err(FilesError::InvalidPath("archive is not a file".into()));
                }
                let mut u = Usage::default();
                match format {
                    ArchiveFormat::Zip => {
                        let mut input = input;
                        zip_preflight(&mut input, &self.limits)?;
                        let mut zip = ZipArchive::new(input)?;
                        if zip.len() as u64 > self.limits.entries {
                            return Err(FilesError::Limit("archive entries".into()));
                        }
                        for i in 0..zip.len() {
                            let mut e = zip.by_index(i)?;
                            let p = path(&e.name()?, false)?;
                            let mode = e.unix_mode().unwrap_or(0) & 0o170000;
                            if mode != 0 && mode != 0o100000 && mode != 0o040000 {
                                return Err(FilesError::Archive(
                                    "links/special entries refused".into(),
                                ));
                            }
                            let size = e.size();
                            let is_dir = e.is_dir();
                            extract_entry(&out, &p, is_dir, size, &mut e, &self.limits, &mut u)?;
                        }
                    }
                    ArchiveFormat::TarGz => {
                        // Bound the entire decoded tar stream too: metadata and padding
                        // cannot turn a tiny compressed input into unbounded work.
                        let cap = self
                            .limits
                            .archive_bytes
                            .saturating_add(self.limits.entries.saturating_mul(1024))
                            .saturating_add(1024);
                        let decoded =
                            flate2::read::GzDecoder::new(input).take(cap.saturating_add(1));
                        let mut tar = crate::hosting::tarbound::Archive::new(decoded);
                        for e in tar.entries()? {
                            let mut e = e?;
                            let kind = e.header().entry_type();
                            if !kind.is_file() && !kind.is_dir() {
                                return Err(FilesError::Archive(
                                    "links/special entries refused".into(),
                                ));
                            }
                            let raw = e.path()?;
                            let name = raw
                                .to_str()
                                .ok_or_else(|| FilesError::InvalidPath("non UTF-8 entry".into()))?;
                            let p = path(name, false)?;
                            let size = e.size();
                            extract_entry(
                                &out,
                                &p,
                                kind.is_dir(),
                                size,
                                &mut e,
                                &self.limits,
                                &mut u,
                            )?;
                        }
                        let mut rest = tar.into_inner();
                        std::io::copy(&mut rest, &mut std::io::sink())?;
                        if rest.limit() == 0 {
                            return Err(FilesError::Limit("decoded tar size".into()));
                        }
                    }
                }
                checked(d, &dest)?;
                d.rename(&tmp, d, &dest)?;
                Ok(u)
            })();
            let _ = d.remove_dir_all(&tmp);
            result
        })
    }
}
fn extract_entry(
    d: &Dir,
    p: &Path,
    is_dir: bool,
    size: u64,
    r: &mut impl Read,
    l: &Limits,
    u: &mut Usage,
) -> Result<()> {
    charge(u, size, l, p.components().count())?;
    if u.bytes > l.archive_bytes {
        return Err(FilesError::Limit("expanded archive size".into()));
    }
    checked(d, p)?;
    if is_dir {
        if size != 0 {
            return Err(FilesError::Archive("directory with data".into()));
        }
        d.create_dir_all(p)?;
    } else {
        if let Some(parent) = p.parent().filter(|p| !p.as_os_str().is_empty()) {
            d.create_dir_all(parent)?;
        }
        let mut f = open_new(d, p)?;
        let n = std::io::copy(&mut r.take(size.saturating_add(1)), &mut f)?;
        if n != size {
            return Err(FilesError::Archive("entry size mismatch".into()));
        }
        f.flush()?;
        f.set_permissions(cap_std::fs::Permissions::from_std({
            use std::os::unix::fs::PermissionsExt;
            std::fs::Permissions::from_mode(0o644)
        }))?;
    }
    Ok(())
}
/// The modification time of an entry as a ZIP timestamp (UTC; ZIP cannot express anything
/// before 1980 or after 2107, those entries get no timestamp).
pub fn zip_time(modified_unix: Option<u64>) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let t = chrono::DateTime::from_timestamp(i64::try_from(modified_unix?).ok()?, 0)?;
    zip::DateTime::from_date_and_time(
        u16::try_from(t.year()).ok()?,
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second() as u8,
    )
    .ok()
}

#[cfg_attr(not(test), allow(dead_code))]
fn zip_tree(
    d: &Dir,
    p: &Path,
    z: &mut ZipWriter<cap_std::fs::File>,
    l: &Limits,
    u: &mut Usage,
    depth: usize,
) -> Result<()> {
    checked(d, p)?;
    let m = d.symlink_metadata(p)?;
    charge(u, if m.is_file() { m.len() } else { 0 }, l, depth)?;
    if u.bytes > l.archive_bytes {
        return Err(FilesError::Limit("archive input size".into()));
    }
    let name = p
        .to_str()
        .ok_or_else(|| FilesError::InvalidPath("non UTF-8 name".into()))?;
    let mut options =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let modified = m
        .modified()
        .ok()
        .and_then(|t| t.into_std().duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    if let Some(time) = zip_time(modified) {
        options = options.last_modified_time(time);
    }
    if m.is_dir() {
        z.add_directory(format!("{name}/"), options)?;
        for e in d.read_dir(p)? {
            zip_tree(d, &p.join(e?.file_name()), z, l, u, depth + 1)?;
        }
    } else {
        z.start_file(name, options)?;
        let mut f = super::transfer::regular(d, p, false)?;
        let n = std::io::copy(&mut Read::by_ref(&mut f).take(m.len().saturating_add(1)), z)?;
        if n != m.len() {
            return Err(FilesError::Limit("source changed during archive".into()));
        }
    }
    Ok(())
}

// Bound central-directory allocations BEFORE ZipArchive parses them. ZIP64 is
// deliberately unsupported: extraction's default expanded-size cap is only 1 GiB.
fn zip_preflight(input: &mut cap_std::fs::File, limits: &Limits) -> Result<()> {
    use std::io::{Seek, SeekFrom};
    let length = input.metadata()?.len();
    let tail_len = length.min(65_557);
    input.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0u8; tail_len as usize];
    input.read_exact(&mut tail)?;
    let pos = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| {
            tail[i..].starts_with(b"PK\x05\x06")
                && i + 22 + u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize == tail.len()
        })
        .ok_or_else(|| FilesError::Archive("missing ZIP end record".into()))?;
    let e = &tail[pos..];
    let n = u16::from_le_bytes([e[10], e[11]]);
    let size = u32::from_le_bytes(e[12..16].try_into().unwrap());
    let offset = u32::from_le_bytes(e[16..20].try_into().unwrap());
    if e[4..8] != [0, 0, 0, 0]
        || e[8..10] != e[10..12]
        || n == u16::MAX
        || size == u32::MAX
        || offset == u32::MAX
        || (pos >= 20 && tail[pos - 20..].starts_with(b"PK\x06\x07"))
    {
        return Err(FilesError::Archive(
            "ZIP64/multidisk ZIP unsupported".into(),
        ));
    }
    if n as u64 > limits.entries || size > 16 * 1024 * 1024 {
        return Err(FilesError::Limit("ZIP central directory".into()));
    }
    input.seek(SeekFrom::Start(0))?;
    Ok(())
}
