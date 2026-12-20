//! "Open With": the applications that can open a file, and starting one of them with it.
//!
//! Linux only, from the freedesktop data every desktop shares: the file's type from
//! shared-mime-info (`mime/globs2`, by name), the applications that declare it in their
//! `.desktop` file (`MimeType=`), and the user's choices in `mimeapps.list` (the default first,
//! added and removed associations). Elsewhere the list is empty and the menu leaves it out.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Most applications the menu offers.
pub const MAX_APPS: usize = 10;

/// An application that can open the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWithApp {
    /// Desktop file id (`org.gnome.Evince.desktop`).
    pub id: String,
    pub name: String,
    /// The desktop's default for this type.
    pub default: bool,
    exec: String,
    icon: Option<String>,
    desktop_file: PathBuf,
}

/// The applications for `path`, the default first. Empty when nothing is known (or off Linux).
pub fn apps_for(path: &Path) -> Vec<OpenWithApp> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }

    let data_dirs = data_dirs();
    let Some(mime) = mime_type(path, &data_dirs) else {
        return Vec::new();
    };
    let types = related_types(&mime, &data_dirs);
    let entries = desktop_entries(&data_dirs);
    let lists: Vec<MimeApps> = mimeapps_files(&data_dirs)
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok())
        .map(|text| parse_mimeapps(&text))
        .collect();

    rank_apps(&types, &entries, &lists)
}

/// Start `app` with `file`. The child is reaped on a thread so no zombie is left behind.
pub fn launch(app: &OpenWithApp, file: &Path) -> Result<(), String> {
    let args = exec_args(
        &app.exec,
        file,
        &app.name,
        app.icon.as_deref(),
        &app.desktop_file,
    );
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| format!("{} has an empty Exec line", app.name))?;
    let mut command = Command::new(program);

    command
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("Couldn't start {}: {error}", app.name))?;

    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(())
}

// region:    --- Where the data lives

/// `$XDG_DATA_HOME` then `$XDG_DATA_DIRS`, highest priority first.
fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());

    data_home
        .into_iter()
        .chain(
            system
                .split(':')
                .map(PathBuf::from)
                .filter(|path| path.is_absolute()),
        )
        .collect()
}

/// The `mimeapps.list` files, highest priority first (MIME Applications Associations spec):
/// config dirs, then data dirs; desktop-specific ones (`gnome-mimeapps.list`) before plain.
fn mimeapps_files(data_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".config")));
    let config_dirs = std::env::var("XDG_CONFIG_DIRS")
        .ok()
        .filter(|dirs| !dirs.trim().is_empty())
        .unwrap_or_else(|| "/etc/xdg".to_owned());
    let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .map(|name| name.trim().to_lowercase())
        .filter(|name| !name.is_empty())
        .collect();

    let configs = config_home.into_iter().chain(
        config_dirs
            .split(':')
            .map(PathBuf::from)
            .filter(|path| path.is_absolute()),
    );
    let apps = data_dirs.iter().map(|dir| dir.join("applications"));
    let mut files = Vec::new();

    for dir in configs.chain(apps) {
        for desktop in &desktops {
            files.push(dir.join(format!("{desktop}-mimeapps.list")));
        }

        files.push(dir.join("mimeapps.list"));
    }

    // The old name some distributions still ship their defaults in.
    files.extend(
        data_dirs
            .iter()
            .map(|dir| dir.join("applications/defaults.list")),
    );
    files
}

// endregion: --- Where the data lives

// region:    --- The file's type

/// The MIME type of `path`: folders are `inode/directory`; files go by name, and a file no
/// pattern knows is `text/plain` when its start reads as text.
fn mime_type(path: &Path, data_dirs: &[PathBuf]) -> Option<String> {
    let meta = fs::metadata(path).ok()?;

    if meta.is_dir() {
        return Some("inode/directory".to_owned());
    }

    let name = path.file_name()?.to_string_lossy();
    let by_name = data_dirs
        .iter()
        .filter_map(|dir| fs::read_to_string(dir.join("mime/globs2")).ok())
        .filter_map(|globs| glob_match(&name, &globs))
        .max_by_key(|(weight, length, _)| (*weight, *length))
        .map(|(_, _, mime)| mime);

    by_name.or_else(|| looks_like_text(path).then(|| "text/plain".to_owned()))
}

/// The best `globs2` line (`weight:type:pattern[:flags]`) for `name`:
/// `(weight, pattern length, type)`. Handles `*.ext` and literal names, the patterns that
/// matter; case-insensitive unless the line says `cs`.
fn glob_match(name: &str, globs: &str) -> Option<(u32, usize, String)> {
    let lower = name.to_lowercase();

    globs
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split(':');
            let weight: u32 = fields.next()?.parse().ok()?;
            let mime = fields.next()?;
            let pattern = fields.next()?;
            let case_sensitive = fields.next().is_some_and(|flags| flags.contains("cs"));
            let (subject, pattern) = if case_sensitive {
                (name.to_owned(), pattern.to_owned())
            } else {
                (lower.clone(), pattern.to_lowercase())
            };

            let matched = match pattern.strip_prefix('*') {
                Some(suffix) if !suffix.contains(['*', '?', '[']) => {
                    subject.len() > suffix.len() && subject.ends_with(suffix)
                }
                Some(_) => false,
                None if !pattern.contains(['*', '?', '[']) => subject == pattern,
                None => false,
            };

            matched.then(|| (weight, pattern.len(), mime.to_owned()))
        })
        .max_by_key(|(weight, length, _)| (*weight, *length))
}

/// Whether the first bytes of `path` are text: no NUL, and UTF-8 (a character cut at the end
/// of the sample is fine).
fn looks_like_text(path: &Path) -> bool {
    use std::io::Read;

    let mut sample = [0u8; 1024];
    let Ok(read) = fs::File::open(path).and_then(|mut file| file.read(&mut sample)) else {
        return false;
    };
    let sample = &sample[..read];

    !sample.is_empty()
        && !sample.contains(&0)
        && match std::str::from_utf8(sample) {
            Ok(_) => true,
            Err(error) => error.error_len().is_none(),
        }
}

/// `mime`, what it is an alias of, and what it is a kind of (`text/x-rust` → `text/plain`),
/// most specific first.
fn related_types(mime: &str, data_dirs: &[PathBuf]) -> Vec<String> {
    let read = |name: &str| -> String {
        data_dirs
            .iter()
            .filter_map(|dir| fs::read_to_string(dir.join("mime").join(name)).ok())
            .collect::<Vec<_>>()
            .join("\n")
    };

    related_types_from(mime, &read("aliases"), &read("subclasses"))
}

fn related_types_from(mime: &str, aliases: &str, subclasses: &str) -> Vec<String> {
    let pairs = |text: &str| -> Vec<(String, String)> {
        text.lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned()))
            .collect()
    };
    let aliases = pairs(aliases);
    let subclasses = pairs(subclasses);

    let canonical = aliases
        .iter()
        .find(|(alias, _)| alias == mime)
        .map_or(mime.to_owned(), |(_, target)| target.clone());
    let mut types = vec![canonical.clone()];

    if canonical != mime {
        types.push(mime.to_owned());
    }

    // Breadth first, a few levels: enough for `application/x-shellscript` → `text/plain`.
    let mut next = 0;

    while next < types.len() && types.len() < 12 {
        let current = types[next].clone();

        for (child, parent) in &subclasses {
            if *child == current && !types.contains(parent) {
                types.push(parent.clone());
            }
        }

        next += 1;
    }

    // Every text type can be shown as plain text.
    if canonical.starts_with("text/") && !types.iter().any(|t| t == "text/plain") {
        types.push("text/plain".to_owned());
    }

    types
}

// endregion: --- The file's type

// region:    --- Applications

/// What "Open With" needs from a `.desktop` file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    id: String,
    name: String,
    exec: String,
    icon: Option<String>,
    mime_types: Vec<String>,
    no_display: bool,
    file: PathBuf,
}

/// Parse a `.desktop` file; `None` for anything that cannot open files in a window (not an
/// Application, `Hidden`, a terminal program, no `Name`/`Exec`, a missing `TryExec`).
fn parse_entry(id: &str, file: &Path, content: &str) -> Option<Entry> {
    let mut in_entry = false;
    let (mut name, mut exec, mut icon, mut kind, mut try_exec) = (None, None, None, None, None);
    let mut mime_types = Vec::new();
    let (mut no_display, mut hidden, mut terminal) = (false, false, false);

    for line in content.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }

        let Some((key, value)) = line.split_once('=').filter(|_| in_entry) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let yes = value.eq_ignore_ascii_case("true");

        match key {
            "Name" => name = Some(value.to_owned()),
            "Exec" => exec = Some(value.to_owned()),
            "Icon" if !value.is_empty() => icon = Some(value.to_owned()),
            "Type" => kind = Some(value.to_owned()),
            "TryExec" => try_exec = Some(value.to_owned()),
            "MimeType" => {
                mime_types = value
                    .split(';')
                    .map(str::trim)
                    .filter(|mime| !mime.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "NoDisplay" => no_display = yes,
            "Hidden" => hidden = yes,
            "Terminal" => terminal = yes,
            _ => {}
        }
    }

    let installed = try_exec.is_none_or(|program| {
        if program.starts_with('/') {
            Path::new(&program).exists()
        } else {
            super::files::on_path(&program)
        }
    });

    if hidden || terminal || !installed || kind.as_deref() != Some("Application") {
        return None;
    }

    Some(Entry {
        id: id.to_owned(),
        name: name?,
        exec: exec?,
        icon,
        mime_types,
        no_display,
        file: file.to_path_buf(),
    })
}

/// Every application, by desktop file id; the first directory that has an id wins.
fn desktop_entries(data_dirs: &[PathBuf]) -> HashMap<String, Entry> {
    let mut entries = HashMap::new();
    let mut seen = HashSet::new();

    for root in data_dirs.iter().map(|dir| dir.join("applications")) {
        let mut stack = vec![(root.clone(), 0usize)];

        while let Some((dir, depth)) = stack.pop() {
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };

            for item in read_dir.flatten() {
                let path = item.path();

                if path.is_dir() {
                    if depth < 3 {
                        stack.push((path, depth + 1));
                    }
                    continue;
                }

                if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                    continue;
                }

                // `kde4/okular.desktop` has the id `kde4-okular.desktop`.
                let Ok(relative) = path.strip_prefix(&root) else {
                    continue;
                };
                let id = relative.to_string_lossy().replace('/', "-");

                // A higher-priority directory's file hides the others, even a hidden one.
                if !seen.insert(id.clone()) {
                    continue;
                }

                if let Some(entry) = fs::read_to_string(&path)
                    .ok()
                    .and_then(|content| parse_entry(&id, &path, &content))
                {
                    entries.insert(id, entry);
                }
            }
        }
    }

    entries
}

/// One `mimeapps.list`: type → desktop ids, per section.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct MimeApps {
    defaults: HashMap<String, Vec<String>>,
    added: HashMap<String, Vec<String>>,
    removed: HashMap<String, Vec<String>>,
}

fn parse_mimeapps(text: &str) -> MimeApps {
    let mut apps = MimeApps::default();
    let mut section = "";

    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
            continue;
        }

        let Some((mime, ids)) = line.split_once('=') else {
            continue;
        };
        let target = match section {
            "[Default Applications]" => &mut apps.defaults,
            "[Added Associations]" => &mut apps.added,
            "[Removed Associations]" => &mut apps.removed,
            _ => continue,
        };
        let ids = ids
            .split(';')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned);

        target
            .entry(mime.trim().to_owned())
            .or_default()
            .extend(ids);
    }

    apps
}

/// The menu's list: the default, then added associations, then applications that declare the
/// type itself, then a broader type; A to Z within each. Removed associations are left out.
fn rank_apps(
    types: &[String],
    entries: &HashMap<String, Entry>,
    lists: &[MimeApps],
) -> Vec<OpenWithApp> {
    let removed: HashSet<&str> = lists
        .iter()
        .flat_map(|list| types.iter().filter_map(|mime| list.removed.get(mime)))
        .flatten()
        .map(String::as_str)
        .collect();

    // The first list (highest priority) naming an installed default for the most specific
    // type decides it.
    let default = types.iter().find_map(|mime| {
        lists.iter().find_map(|list| {
            list.defaults
                .get(mime)?
                .iter()
                .find(|id| entries.contains_key(id.as_str()))
                .cloned()
        })
    });

    let mut ordered: Vec<String> = Vec::new();
    let mut push = |id: &str| {
        if entries.contains_key(id) && !ordered.iter().any(|known| known == id) {
            ordered.push(id.to_owned());
        }
    };

    if let Some(id) = &default {
        push(id);
    }

    for mime in types {
        for list in lists {
            for id in list.added.get(mime).into_iter().flatten() {
                if !removed.contains(id.as_str()) {
                    push(id);
                }
            }
        }
    }

    for mime in types {
        let mut declared: Vec<&Entry> = entries
            .values()
            .filter(|entry| !entry.no_display && entry.mime_types.contains(mime))
            .filter(|entry| !removed.contains(entry.id.as_str()))
            .collect();

        declared.sort_by_key(|entry| entry.name.to_lowercase());

        for entry in declared {
            push(&entry.id);
        }
    }

    ordered
        .into_iter()
        .take(MAX_APPS)
        .filter_map(|id| entries.get(&id))
        .map(|entry| OpenWithApp {
            id: entry.id.clone(),
            name: entry.name.clone(),
            default: default.as_deref() == Some(entry.id.as_str()),
            exec: entry.exec.clone(),
            icon: entry.icon.clone(),
            desktop_file: entry.file.clone(),
        })
        .collect()
}

// endregion: --- Applications

// region:    --- Exec lines

/// The command line for `exec` with `file` (Desktop Entry spec, "The Exec key"), split without
/// a shell: `%f`/`%F` become the path, `%u`/`%U` its `file://` URI, `%i` the icon, `%c` the
/// name, `%k` the desktop file; other codes are dropped. With no file code the path is added
/// at the end, as GLib does.
fn exec_args(
    exec: &str,
    file: &Path,
    name: &str,
    icon: Option<&str>,
    desktop_file: &Path,
) -> Vec<String> {
    let path = file.to_string_lossy().into_owned();
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut has_token = false;
    let mut in_quotes = false;
    let mut used_file = false;
    let mut chars = exec.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            '\\' if in_quotes => {
                match chars.peek().copied() {
                    Some(next @ ('"' | '`' | '$' | '\\')) => {
                        current.push(next);
                        chars.next();
                    }
                    _ => current.push('\\'),
                }

                has_token = true;
            }
            '%' => {
                let Some(code) = chars.next() else {
                    current.push('%');
                    has_token = true;
                    continue;
                };

                match code {
                    '%' => {
                        current.push('%');
                        has_token = true;
                    }
                    'f' | 'F' => {
                        current.push_str(&path);
                        has_token = true;
                        used_file = true;
                    }
                    'u' | 'U' => {
                        current.push_str(&file_uri(file));
                        has_token = true;
                        used_file = true;
                    }
                    'c' => {
                        current.push_str(name);
                        has_token = true;
                    }
                    'k' => {
                        current.push_str(&desktop_file.to_string_lossy());
                        has_token = true;
                    }
                    // `%i` is two arguments, and only when there is an icon.
                    'i' => {
                        if let Some(icon) = icon {
                            args.push("--icon".to_owned());
                            args.push(icon.to_owned());
                        }
                    }
                    _ => {}
                }
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    args.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }

    if has_token {
        args.push(current);
    }

    if !used_file && !args.is_empty() {
        args.push(path);
    }

    args
}

/// `file:///home/u/My%20File.pdf`: the absolute path with everything but unreserved
/// characters and `/` percent-encoded.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");

    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }

    uri
}

// endregion: --- Exec lines

// region:    --- Tests

#[cfg(test)]
#[path = "open_with_tests.rs"]
mod tests;

// endregion: --- Tests
