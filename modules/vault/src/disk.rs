//! Files only their owner can read, replaced in one step so a crash never leaves half a file.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Where the version before the last save is kept.
pub fn backup_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();

    name.push(".bak");
    PathBuf::from(name)
}

/// Write `bytes` to `file` (0600, in a 0700 folder on Unix): a new file, flushed to disk, then
/// renamed over the old one, which stays as [`backup_path`].
pub fn replace(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    make_folder(file)?;

    let part = write_part(file, bytes)?;

    if file.is_file() {
        // Copied, not renamed: `file` must exist at every moment.
        let old = fs::read(file)?;

        write_private(&backup_path(file), &old)?;
    }

    fs::rename(&part, file)
}

fn make_folder(file: &Path) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
    }

    Ok(())
}

/// Like [`replace`], without keeping the version before.
pub fn replace_only(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    make_folder(file)?;
    fs::rename(write_part(file, bytes)?, file)
}

fn write_part(file: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let mut part = file.as_os_str().to_owned();

    part.push(".part");

    let part = PathBuf::from(part);

    write_private(&part, bytes)?;
    Ok(part)
}

/// Write a file only its owner can read.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // A leftover with wider permissions would keep them.
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    let mut options = fs::OpenOptions::new();

    options.write(true).create_new(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    let mut file = options.open(path)?;

    file.write_all(bytes)?;
    file.sync_all()
}
