use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Mode for directories that hold credentials or per-session state.
pub const PRIVATE_DIR_MODE: u32 = 0o700;
/// Mode for files that only the user should read.
pub const PRIVATE_FILE_MODE: u32 = 0o600;

/// How many random temporary names [`write_atomic`] tries before giving up.
const TEMP_FILE_ATTEMPTS: usize = 8;

/// Replaces `path` with `bytes` so that readers see either the old or the new content, never a
/// partial write: creates a new sibling temporary file with a random name and `mode` (never
/// following a symlink or reusing an existing file), syncs it and renames it over `path`. Pass
/// [`PRIVATE_FILE_MODE`] for sensitive files so they are never readable by others, not even
/// while being written. `mode` is ignored on platforms without Unix permissions.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let (tmp_path, file) = create_temp_file(path, mode)?;
    let result = write_and_rename(file, &tmp_path, path, bytes);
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

/// Fails unless `path` stays inside `account_dir` without symlinks: every existing component
/// from `account_dir` down to `path` (the CLI folder, `agents/`, the file itself) must be a real
/// file or folder, and the canonical path must remain under the canonical account folder. Paths
/// that do not exist yet are fine as long as their existing prefix passes.
pub fn ensure_within_account(account_dir: &Path, path: &Path) -> io::Result<()> {
    let relative = path.strip_prefix(account_dir).map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the destination is outside the account folder",
        )
    })?;
    let mut current = account_dir.to_path_buf();
    let mut checked = vec![current.clone()];
    for component in relative.components() {
        current.push(component);
        checked.push(current.clone());
    }
    for candidate in &checked {
        match fs::symlink_metadata(candidate) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "{} is a symbolic link inside an account folder",
                        candidate
                            .strip_prefix(account_dir)
                            .ok()
                            .filter(|rel| !rel.as_os_str().is_empty())
                            .unwrap_or(candidate)
                            .display()
                    ),
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => break,
            Err(err) => return Err(err),
        }
    }
    let Ok(real_account) = account_dir.canonicalize() else {
        return Ok(());
    };
    let existing = checked
        .iter()
        .rev()
        .find(|candidate| fs::symlink_metadata(candidate).is_ok());
    if let Some(existing) = existing
        && !existing.canonicalize()?.starts_with(&real_account)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the destination resolves outside the account folder",
        ));
    }
    Ok(())
}

fn create_temp_file(path: &Path, mode: u32) -> io::Result<(PathBuf, File)> {
    let mut last_error = None;
    for _ in 0..TEMP_FILE_ATTEMPTS {
        let tmp_path = temp_path_for(path)?;
        match open_new(&tmp_path, mode) {
            Ok(file) => return Ok((tmp_path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => last_error = Some(err),
            Err(err) => return Err(err),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("no temporary file name available")))
}

fn temp_path_for(path: &Path) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(".tmp-{:016x}", rand::random::<u64>()));
    Ok(path.with_file_name(tmp_name))
}

#[cfg(unix)]
fn open_new(path: &Path, mode: u32) -> io::Result<File> {
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};

    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    Ok(file)
}

#[cfg(not(unix))]
fn open_new(path: &Path, _mode: u32) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

fn write_and_rename(mut file: File, tmp_path: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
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
