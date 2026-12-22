use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Mode for directories that hold credentials or per-session state.
pub const PRIVATE_DIR_MODE: u32 = 0o700;
/// Mode for files that only the user should read.
pub const PRIVATE_FILE_MODE: u32 = 0o600;

/// Replaces `path` with `bytes` so that readers see either the old or the new content, never a
/// partial write: writes a sibling temporary file, syncs it, applies `mode` and renames it over
/// `path`. `mode` is ignored on platforms without Unix permissions.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let tmp_path = temp_path_for(path)?;
    let result = write_and_rename(&tmp_path, path, bytes, mode);
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// Creates `path` (and its parents) and restricts it to the owner.
pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    set_mode(path, PRIVATE_DIR_MODE)
}

/// Whether `file_name` is a temporary file left behind by [`write_atomic`].
pub fn is_atomic_temp_file(file_name: &str) -> bool {
    file_name.contains(".tmp-")
}

fn temp_path_for(path: &Path) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(".tmp-{}", std::process::id()));
    Ok(path.with_file_name(tmp_name))
}

fn write_and_rename(tmp_path: &Path, path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut file = File::create(tmp_path)?;
    set_mode(tmp_path, mode)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp_path, path)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "fs_util_tests.rs"]
mod tests;
