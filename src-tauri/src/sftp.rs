//! File operations over SFTP.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error;
use russh_sftp::protocol::{OpenFlags, StatusCode};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const CANCELLED: &str = "Transfer cancelled";

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub link: bool,
    pub size: u64,
    /// Seconds since 1970, if the server said.
    pub modified: Option<u64>,
    pub permissions: String,
}

#[derive(Serialize, Debug)]
pub struct Listing {
    pub path: String,
    pub entries: Vec<Entry>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

pub fn explain(e: Error) -> String {
    match &e {
        Error::Status(s) => match s.status_code {
            StatusCode::NoSuchFile => "File or folder not found".into(),
            StatusCode::PermissionDenied => "Permission denied".into(),
            StatusCode::NoConnection | StatusCode::ConnectionLost => "Connection lost".into(),
            StatusCode::Failure => "The server refused the operation".into(),
            _ => format!("Server error: {e}"),
        },
        Error::Timeout => "The server is not responding".into(),
        _ => format!("SFTP error: {e}"),
    }
}

pub fn join(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

/// A name typed by the user must stay inside the folder it is typed for.
pub fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err("Invalid name".into());
    }
    Ok(name)
}

pub async fn list(sftp: &SftpSession, path: &str) -> Result<Listing, String> {
    let path = sftp.canonicalize(path).await.map_err(explain)?.to_string();
    let mut entries = vec![];
    for item in sftp.read_dir(path.as_str()).await.map_err(explain)? {
        let name = item.file_name().to_string();
        if name == "." || name == ".." {
            continue;
        }
        let mut meta = item.metadata();
        let link = meta.is_symlink();
        if link {
            // A broken link keeps its own attributes.
            if let Ok(target) = sftp.metadata(join(&path, &name)).await {
                meta = target;
            }
        }
        entries.push(Entry {
            dir: meta.is_dir(),
            link,
            size: meta.len(),
            modified: meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()),
            permissions: meta.permissions().to_string(),
            name,
        });
    }
    Ok(Listing { path, entries })
}

/// Deletes a file, a link, or a folder with everything in it. Links inside
/// are removed, never followed.
pub async fn remove(sftp: &SftpSession, path: &str) -> Result<(), String> {
    let at = |e, path: &str| format!("{path}: {}", explain(e));
    let meta = sftp.symlink_metadata(path).await.map_err(|e| at(e, path))?;
    if !meta.is_dir() {
        return sftp.remove_file(path).await.map_err(|e| at(e, path));
    }
    let mut stack = vec![path.to_string()];
    let mut dirs = vec![];
    while let Some(dir) = stack.pop() {
        for item in sftp.read_dir(dir.as_str()).await.map_err(|e| at(e, &dir))? {
            let name = item.file_name().to_string();
            if name == "." || name == ".." {
                continue;
            }
            let child = join(&dir, &name);
            if item.metadata().is_dir() {
                stack.push(child);
            } else {
                sftp.remove_file(child.as_str()).await.map_err(|e| at(e, &child))?;
            }
        }
        dirs.push(dir);
    }
    // Parents were found before their children.
    for dir in dirs.iter().rev() {
        sftp.remove_dir(dir.as_str()).await.map_err(|e| at(e, dir))?;
    }
    Ok(())
}

pub async fn rename(sftp: &SftpSession, from: &str, to: &str) -> Result<(), String> {
    if sftp.symlink_metadata(to).await.is_ok() {
        return Err("That name is already taken".into());
    }
    sftp.rename(from, to).await.map_err(explain)
}

pub async fn download(
    sftp: &SftpSession,
    path: &str,
    local: impl AsyncWrite + Unpin,
    cancel: &AtomicBool,
    progress: impl Fn(Progress),
) -> Result<(), String> {
    let remote = sftp.open(path).await.map_err(explain)?;
    let total = remote.metadata().await.ok().map(|m| m.len());
    copy(remote, local, total, cancel, progress).await
}

/// Writes `local` to `path`. If that fails, a file that did not exist before
/// is removed; one being replaced is left as far as it got, like scp does.
pub async fn upload(
    sftp: &Arc<SftpSession>,
    path: &str,
    local: impl AsyncRead + Unpin,
    total: Option<u64>,
    overwrite: bool,
    cancel: &AtomicBool,
    progress: impl Fn(Progress),
) -> Result<(), String> {
    let existed = sftp.symlink_metadata(path).await.is_ok();
    if existed && !overwrite {
        return Err("A file with that name already exists".into());
    }
    let mut flags = OpenFlags::CREATE | OpenFlags::WRITE | OpenFlags::TRUNCATE;
    if !existed {
        flags |= OpenFlags::EXCLUDE;
    }
    let remote = sftp.open_with_flags(path, flags).await.map_err(explain)?;
    let result = copy(local, remote, total, cancel, progress).await;
    if result.is_err() && !existed {
        let _ = sftp.remove_file(path).await;
    }
    result
}

async fn copy(
    mut from: impl AsyncRead + Unpin,
    mut to: impl AsyncWrite + Unpin,
    total: Option<u64>,
    cancel: &AtomicBool,
    progress: impl Fn(Progress),
) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Transfer failed: {e}");
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0;
    let mut reported = Instant::now();
    progress(Progress { done, total });
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let n = from.read(&mut buffer).await.map_err(fail)?;
        if n == 0 {
            break;
        }
        to.write_all(&buffer[..n]).await.map_err(fail)?;
        done += n as u64;
        if reported.elapsed() > Duration::from_millis(100) {
            reported = Instant::now();
            progress(Progress { done, total });
        }
    }
    // Waits for the server to confirm every write.
    to.shutdown().await.map_err(fail)?;
    progress(Progress { done, total });
    Ok(())
}
