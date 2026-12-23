//! What a file manager does to files, for the launcher's actions menu: cut, copy and paste
//! (on the system clipboard too, so Files, Explorer and Finder can paste them), rename,
//! duplicate, a new folder, deleting for good, Properties, and ZIP archives.
//!
//! Nothing is overwritten: a name that is taken gets " (copy)", " (copy 2)", ... as in a file
//! manager. Blocking: the launcher runs these off the UI thread.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

// ---- Names ------------------------------------------------------------------------------

/// `report.pdf` → (`report`, `.pdf`); folders and dot-files keep the whole name.
fn split_name(name: &str, folder: bool) -> (&str, &str) {
    if folder {
        return (name, "");
    }

    // `archive.tar.gz` keeps `.tar.gz` together.
    for double in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
        if name.len() > double.len() && name.to_ascii_lowercase().ends_with(double) {
            return name.split_at(name.len() - double.len());
        }
    }

    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(dot) => name.split_at(dot),
    }
}

/// `name` in `dir`, or `name (copy)`, `name (copy 2)`, ... when that is taken. With `copy`
/// false the first try is the name itself.
pub fn free_name(dir: &Path, name: &str, folder: bool, copy: bool) -> PathBuf {
    let (stem, extension) = split_name(name, folder);
    let candidate = |n: usize| match n {
        0 => name.to_owned(),
        1 => format!("{stem} (copy){extension}"),
        n => format!("{stem} (copy {n}){extension}"),
    };

    (usize::from(copy)..)
        .map(|n| dir.join(candidate(n)))
        .find(|path| fs::symlink_metadata(path).is_err())
        .unwrap_or_else(|| dir.join(name))
}

/// A new folder's place in `dir`: `New Folder`, `New Folder 2`, ...
pub fn new_folder_path(dir: &Path) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => dir.join("New Folder"),
            n => dir.join(format!("New Folder {n}")),
        })
        .find(|path| fs::symlink_metadata(path).is_err())
        .unwrap_or_else(|| dir.join("New Folder"))
}

/// Whether `name` can be a file name here: not empty, not `.` or `..`, no separator.
pub fn check_name(name: &str) -> Result<(), String> {
    let name = name.trim();

    if name.is_empty() || name == "." || name == ".." {
        return Err("Type a name".to_owned());
    }

    if name.contains('/')
        || (cfg!(windows) && name.contains(['\\', ':', '*', '?', '"', '<', '>', '|']))
    {
        return Err(if cfg!(windows) {
            "A name can't contain \\ / : * ? \" < > |".to_owned()
        } else {
            "A name can't contain /".to_owned()
        });
    }

    if name.contains('\0') || name.len() > 255 {
        return Err("That name is too long".to_owned());
    }

    Ok(())
}

// ---- Copy, move, rename, delete ---------------------------------------------------------

fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn file_name(path: &Path) -> io::Result<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::other("it has no name"))
}

/// Copy a file, a link (as a link on Unix) or a whole folder.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;

    #[cfg(unix)]
    if meta.file_type().is_symlink() {
        return std::os::unix::fs::symlink(fs::read_link(from)?, to);
    }

    if meta.is_dir() {
        fs::create_dir(to)?;

        for entry in fs::read_dir(from)? {
            let entry = entry?;

            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }

        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

/// A folder may not go inside itself.
fn check_not_inside(source: &Path, dir: &Path) -> io::Result<()> {
    let source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());

    if dir.starts_with(&source) {
        Err(io::Error::other("a folder can't go inside itself"))
    } else {
        Ok(())
    }
}

/// Copy `source` into `dir` (a copy beside the original is named "… (copy)"). The new path.
pub fn copy_into(source: &Path, dir: &Path) -> io::Result<PathBuf> {
    check_not_inside(source, dir)?;

    let name = file_name(source)?;
    let target = free_name(dir, &name, is_folder(source), source.parent() == Some(dir));

    if let Err(error) = copy_tree(source, &target) {
        // Leave nothing half-copied behind.
        let _ = remove(&target);
        return Err(error);
    }

    Ok(target)
}

/// Move `source` into `dir` (renamed if the name is taken there). The new path.
pub fn move_into(source: &Path, dir: &Path) -> io::Result<PathBuf> {
    if source.parent() == Some(dir) {
        return Ok(source.to_path_buf());
    }

    check_not_inside(source, dir)?;

    let name = file_name(source)?;
    let target = free_name(dir, &name, is_folder(source), false);

    match fs::rename(source, &target) {
        Ok(()) => Ok(target),
        // Another disk: copy, then remove the original.
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(source, &target).inspect_err(|_| {
                let _ = remove(&target);
            })?;
            remove(source)?;
            Ok(target)
        }
        Err(error) => Err(error),
    }
}

/// A copy beside the original: "name (copy).ext".
pub fn duplicate(source: &Path) -> io::Result<PathBuf> {
    let dir = source
        .parent()
        .ok_or_else(|| io::Error::other("it has no folder"))?;

    copy_into(source, dir)
}

/// Rename `source` to `name` in the same folder. The new path.
pub fn rename(source: &Path, name: &str) -> Result<PathBuf, String> {
    check_name(name)?;

    let name = name.trim();
    let target = source.with_file_name(name);

    if target == source {
        return Ok(target);
    }

    // Only the letter case changes (Windows and macOS see the same file): allowed.
    let same_file = source
        .file_name()
        .is_some_and(|old| old.to_string_lossy().to_lowercase() == name.to_lowercase());

    if fs::symlink_metadata(&target).is_ok() && !same_file {
        return Err(format!("\u{201c}{name}\u{201d} already exists"));
    }

    fs::rename(source, &target).map_err(|error| error.to_string())?;
    Ok(target)
}

/// Make a new empty folder in `dir`. Its path.
pub fn new_folder(dir: &Path) -> io::Result<PathBuf> {
    let path = new_folder_path(dir);

    fs::create_dir(&path)?;
    Ok(path)
}

/// Delete for good: a file, a link (not what it points to) or a folder with everything in it.
pub fn remove(path: &Path) -> io::Result<()> {
    if is_folder(path) {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

// ---- Archives ---------------------------------------------------------------------------

/// Whether the launcher offers "Extract Here" for a file name.
pub fn is_archive(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();

    [
        ".zip", ".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".tar.zst",
        ".7z", ".rar",
    ]
    .iter()
    .any(|extension| lower.ends_with(extension) && lower.len() > extension.len())
}

/// Run `program args` in `dir`; `Ok` when it worked, `Err(None)` when the program is missing.
fn run_in(dir: &Path, program: &str, args: &[OsString]) -> Result<(), Option<String>> {
    let mut command = Command::new(program);

    command
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    super::no_console(&mut command);

    let output = command.output().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => None,
        _ => Some(error.to_string()),
    })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(Some(
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("it failed")
                .to_owned(),
        ))
    }
}

/// Try each `(program, args)` in turn until one is installed.
fn first_tool(dir: &Path, tools: &[(&str, Vec<OsString>)], missing: &str) -> Result<(), String> {
    for (program, args) in tools {
        match run_in(dir, program, args) {
            Ok(()) => return Ok(()),
            Err(Some(error)) => return Err(error),
            Err(None) => continue,
        }
    }

    Err(missing.to_owned())
}

fn words(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// Compress `source` to `name.zip` beside it. The archive's path.
pub fn compress(source: &Path) -> Result<PathBuf, String> {
    let dir = source.parent().ok_or("It has no folder")?;
    let name = file_name(source).map_err(|error| error.to_string())?;
    let (stem, _) = split_name(&name, is_folder(source));
    let archive = free_name(dir, &format!("{stem}.zip"), false, false);
    let zip = archive.file_name().map(OsString::from).unwrap_or_default();
    let item = OsString::from(&name);
    let with = |front: &[&str], tail: &[&OsString]| {
        let mut args = words(front);

        args.extend(tail.iter().map(|word| (*word).clone()));
        args
    };

    // Windows 10 and later, and macOS, come with bsdtar (`tar -a` writes ZIP); Linux usually
    // with zip or Python.
    let tools = [
        ("zip", with(&["-r", "-q", "-y"], &[&zip, &item])),
        ("ditto", with(&["-c", "-k", "--keepParent"], &[&item, &zip])),
        ("bsdtar", with(&["-a", "-c", "-f"], &[&zip, &item])),
        ("tar", with(&["-a", "-c", "-f"], &[&zip, &item])),
        ("7z", with(&["a", "-tzip", "-bd"], &[&zip, &item])),
        ("python3", with(&["-m", "zipfile", "-c"], &[&zip, &item])),
    ];
    let tools: Vec<_> = tools
        .into_iter()
        .filter(|(program, _)| match *program {
            "ditto" => cfg!(target_os = "macos"),
            // GNU tar cannot write ZIP: only Windows' and macOS's tar.
            "tar" => !cfg!(target_os = "linux"),
            _ => true,
        })
        .collect();

    first_tool(
        dir,
        &tools,
        "Compressing needs zip, bsdtar, 7z or python3 (install the zip package)",
    )
    .map(|()| archive)
}

/// Extract `archive` into a new folder beside it, named after it. The folder's path.
pub fn extract(archive: &Path) -> Result<PathBuf, String> {
    let dir = archive.parent().ok_or("It has no folder")?;
    let name = file_name(archive).map_err(|error| error.to_string())?;
    let (stem, _) = split_name(&name, false);
    let stem = stem.strip_suffix(".tar").unwrap_or(stem);
    let target = free_name(dir, stem, true, false);

    fs::create_dir(&target).map_err(|error| error.to_string())?;

    let into = target.clone().into_os_string();
    let file = archive.as_os_str().to_owned();
    let zip = name.to_ascii_lowercase().ends_with(".zip");
    let with = |front: &[&str], tail: &[&OsString]| {
        let mut args = words(front);

        args.extend(tail.iter().map(|word| (*word).clone()));
        args
    };
    let mut seven_out = OsString::from("-o");

    seven_out.push(&into);

    let mut tools = vec![
        (
            "bsdtar",
            with(&["-x", "-f"], &[&file, &OsString::from("-C"), &into]),
        ),
        ("7z", with(&["x", "-y", "-bd"], &[&seven_out, &file])),
    ];

    if zip {
        tools.insert(
            0,
            (
                "unzip",
                with(&["-q"], &[&file, &OsString::from("-d"), &into]),
            ),
        );
        tools.push(("python3", with(&["-m", "zipfile", "-e"], &[&file, &into])));
    }

    // GNU tar reads every tar but not ZIP; Windows' and macOS's tar (bsdtar) read both.
    if !zip || !cfg!(target_os = "linux") {
        tools.push((
            "tar",
            with(&["-x", "-f"], &[&file, &OsString::from("-C"), &into]),
        ));
    }

    match first_tool(
        dir,
        &tools,
        "Extracting needs unzip, bsdtar, 7z or tar (install one of them)",
    ) {
        Ok(()) => Ok(target),
        Err(error) => {
            let _ = fs::remove_dir_all(&target);
            Err(error)
        }
    }
}

// ---- Properties -------------------------------------------------------------------------

/// The file manager's Properties window for `path`.
#[cfg(target_os = "linux")]
pub fn show_properties(path: &Path) -> Result<(), String> {
    // Files, Dolphin, Nemo and Caja answer the freedesktop FileManager1 interface. The URI is
    // percent-encoded, so it cannot end the quoted string.
    let uri = crate::thumbs::file_uri(path);
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItemProperties",
        ])
        .arg(format!("['{uri}']"))
        .arg("''")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Properties needs gdbus (GLib's tools)".to_owned())?;

    if output.status.success() {
        Ok(())
    } else {
        Err("The file manager did not show Properties".to_owned())
    }
}

/// Finder's Info window for `path`.
#[cfg(target_os = "macos")]
pub fn show_properties(path: &Path) -> Result<(), String> {
    // The path travels in the environment, never inside the script.
    let script = r#"set p to POSIX file (system attribute "AUJAR_PATH") as alias
tell application "Finder"
    open information window of p
    activate
end tell"#;
    let output = Command::new("osascript")
        .args(["-e", script])
        .env("AUJAR_PATH", path)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        Err("Finder did not show the Info window".to_owned())
    }
}

/// Explorer's Properties dialog for `path`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn show_properties(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call; no window or page is
    // named. The dialog belongs to this process and stays open on its own.
    let shown = unsafe {
        SHObjectProperties(
            std::ptr::null_mut(),
            u32::try_from(SHOP_FILEPATH).unwrap_or(2),
            wide.as_ptr(),
            std::ptr::null(),
        )
    };

    if shown != 0 {
        Ok(())
    } else {
        Err("Windows did not show Properties".to_owned())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn show_properties(_path: &Path) -> Result<(), String> {
    Err("Properties isn't available here".to_owned())
}

// ---- The system clipboard ---------------------------------------------------------------

thread_local! {
    /// Kept for the life of the UI: on X11 the copied files are served from this process.
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> =
        const { std::cell::RefCell::new(None) };
}

fn with_clipboard<T>(
    work: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    CLIPBOARD.with(|cell| {
        let mut slot = cell.borrow_mut();

        let clipboard = match slot.as_mut() {
            Some(clipboard) => clipboard,
            None => slot.insert(arboard::Clipboard::new().map_err(|error| error.to_string())?),
        };

        work(clipboard).map_err(|error| error.to_string())
    })
}

/// Put `paths` on the system clipboard as files (what a file manager pastes).
pub fn set_clipboard_files(paths: &[PathBuf]) -> Result<(), String> {
    with_clipboard(|clipboard| clipboard.set().file_list(paths))
}

/// Put a password on the clipboard, marked so clipboard histories (Windows' own and its cloud
/// sync, macOS and Linux managers) leave it alone.
pub fn set_clipboard_secret(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    use arboard::SetExtApple as _;
    #[cfg(target_os = "linux")]
    use arboard::SetExtLinux as _;
    #[cfg(windows)]
    use arboard::SetExtWindows as _;

    with_clipboard(|clipboard| {
        let set = clipboard.set();
        #[cfg(windows)]
        let set = set.exclude_from_monitoring();
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let set = set.exclude_from_history();

        set.text(text)
    })
}

/// Empty the clipboard if it still holds `text`.
pub fn clear_clipboard_secret(text: &str) {
    let _ = with_clipboard(|clipboard| {
        if clipboard.get_text().is_ok_and(|current| current == text) {
            clipboard.clear()?;
        }

        Ok(())
    });
}

/// The files on the system clipboard, if it holds files.
pub fn clipboard_files() -> Vec<PathBuf> {
    with_clipboard(|clipboard| clipboard.get().file_list()).unwrap_or_default()
}

// region:    --- Tests

#[cfg(test)]
#[path = "file_ops_tests.rs"]
mod tests;

// endregion: --- Tests
