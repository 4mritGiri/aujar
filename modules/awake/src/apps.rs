//! "Keep awake while these apps are open": which of the chosen applications is running.
//!
//! Only your own programs are looked at (on Linux, the `/proc` entries you own). A chosen app
//! matches a program by its name (`comm`), its executable's file name, the first word of its
//! command line, or, for Flatpak and desktop ids such as `org.videolan.VLC`, the id among its
//! arguments (Flatpak runs `bwrap ... org.videolan.VLC`) or the id's last part (`vlc`).

/// What a running program is called, every way it can be told apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// The kernel's short name (at most 15 characters).
    pub comm: String,
    /// The executable's file name.
    pub exe: String,
    /// Its command line, each argument.
    pub args: Vec<String>,
}

/// `org.videolan.VLC.desktop` → `org.videolan.vlc`; `  Zoom ` → `zoom`.
fn normal(text: &str) -> String {
    text.trim().trim_end_matches(".desktop").to_lowercase()
}

/// The file name of a path, lowercased.
fn base(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_lowercase()
}

/// Whether the chosen app `wanted` is this program.
pub fn matches(wanted: &str, program: &Program) -> bool {
    let wanted = normal(wanted);

    if wanted.is_empty() {
        return false;
    }

    // The kernel cuts names to 15 characters.
    let comm = program.comm.to_lowercase();
    let short: String = wanted.chars().take(15).collect();
    let names = [
        base(&program.exe),
        program
            .args
            .first()
            .map(|arg| base(arg))
            .unwrap_or_default(),
    ];

    if comm == short || names.iter().any(|name| !name.is_empty() && *name == wanted) {
        return true;
    }

    // A desktop or Flatpak id: the id among the arguments, or its last part as the name.
    if wanted.contains('.') {
        let last = wanted.rsplit('.').next().unwrap_or_default();

        return program.args.iter().any(|arg| normal(arg) == wanted)
            || (!last.is_empty() && (names.iter().any(|name| name == last) || comm == last));
    }

    false
}

/// The first chosen app that is running, as written in the settings.
pub fn running(wanted: &[String]) -> Option<String> {
    if wanted.iter().all(|app| app.trim().is_empty()) {
        return None;
    }

    let programs = programs();

    wanted
        .iter()
        .find(|app| programs.iter().any(|program| matches(app, program)))
        .map(|app| app.trim().to_owned())
}

/// Your running programs.
#[cfg(target_os = "linux")]
fn programs() -> Vec<Program> {
    use std::os::unix::fs::MetadataExt;

    let Ok(me) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter(|entry| entry.metadata().is_ok_and(|meta| meta.uid() == me))
        .filter_map(|entry| {
            let dir = entry.path();
            let comm = std::fs::read_to_string(dir.join("comm")).ok()?;
            let exe = std::fs::read_link(dir.join("exe"))
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let args = std::fs::read(dir.join("cmdline"))
                .map(|bytes| {
                    bytes
                        .split(|byte| *byte == 0)
                        .filter(|arg| !arg.is_empty())
                        .map(|arg| String::from_utf8_lossy(arg).into_owned())
                        .collect()
                })
                .unwrap_or_default();

            Some(Program {
                comm: comm.trim().to_owned(),
                exe,
                args,
            })
        })
        .collect()
}

/// Your running programs, from `tasklist` (Windows lists only your own session's).
#[cfg(windows)]
fn programs() -> Vec<Program> {
    use std::os::windows::process::CommandExt;

    /// No console window flashing up.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/fo", "csv", "/nh"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };

    parse_tasklist(&String::from_utf8_lossy(&output.stdout))
}

/// `"chrome.exe","1234",...` lines: the image name is the program (`chrome`, or `chrome.exe`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn parse_tasklist(csv: &str) -> Vec<Program> {
    csv.lines()
        .filter_map(|line| {
            let image = line.trim().strip_prefix('"')?.split('"').next()?.trim();

            if image.is_empty() {
                return None;
            }

            let name = image
                .strip_suffix(".exe")
                .or_else(|| image.strip_suffix(".EXE"))
                .unwrap_or(image);

            Some(Program {
                comm: name.chars().take(15).collect(),
                exe: image.to_owned(),
                args: vec![name.to_owned()],
            })
        })
        .collect()
}

/// Your running programs, from `ps` (their executables), each also known by its `.app`'s name.
#[cfg(target_os = "macos")]
fn programs() -> Vec<Program> {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-x", "-ww", "-o", "comm="])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };

    parse_ps(&String::from_utf8_lossy(&output.stdout))
}

/// One executable path per line: `/Applications/zoom.us.app/Contents/MacOS/zoom.us` is
/// `zoom.us`, and also the app `zoom.us` (`Visual Studio Code.app` is "Visual Studio Code").
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_ps(output: &str) -> Vec<Program> {
    output
        .lines()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);
            let bundle = path
                .split('/')
                .find_map(|part| part.strip_suffix(".app"))
                .map(str::to_owned);

            Program {
                comm: name.chars().take(15).collect(),
                exe: path.to_owned(),
                args: bundle.into_iter().collect(),
            }
        })
        .collect()
}

/// Not looked at on other systems.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn programs() -> Vec<Program> {
    Vec::new()
}

// region:    --- Tests

#[cfg(test)]
#[path = "apps_tests.rs"]
mod tests;

// endregion: --- Tests
