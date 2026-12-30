//! Writing a file so that a failure midway leaves the old one whole.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;

/// Writes `contents` to `path`: to a new file beside it first, which then takes its place. Where that
/// cannot be done (no new files in the folder, the file held by another program), straight.
pub(crate) fn write(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    // Of a link, the file it leads to is replaced, not the link.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if replace(&path, contents.as_ref()).is_ok() {
        return Ok(());
    }
    std::fs::write(&path, contents)
}

fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    // A file that may not be written is not replaced either.
    let permissions = match std::fs::metadata(path) {
        Ok(known) if known.permissions().readonly() => {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        known => known.ok().map(|m| m.permissions()),
    };
    let new = path.with_file_name(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    let written = File::create_new(&new).and_then(|mut file| {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        if let Some(permissions) = permissions {
            std::fs::set_permissions(&new, permissions)?;
        }
        std::fs::rename(&new, path)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}
