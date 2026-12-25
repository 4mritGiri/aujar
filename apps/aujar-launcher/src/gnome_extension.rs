//! Install the Aujar GNOME Shell extension (see `packaging/gnome-extension`): the window
//! service, clipboard copies, Awake in Quick Settings and the Nepali date.
//!
//! The files are embedded in the binary, so this works from a packaged install. GNOME on
//! Wayland only loads newly installed extensions at login, which the output says.

use anyhow::{Context, Result, bail};
use std::{path::PathBuf, process::Command};

const UUID: &str = "aujar-windows@aujar.dev";
/// The file in the extension's folder naming the `aujar` that installed it. GNOME Shell's PATH
/// usually lacks ~/.local/bin, so without it the shell can run an older packaged
/// /usr/bin/aujar that lacks the commands the extension uses.
const PROGRAM_FILE: &str = "aujar-path";
/// The extension's files, by their path inside its folder.
macro_rules! extension_files {
    ($($name:literal),+ $(,)?) => {
        &[$((
            $name,
            include_str!(concat!("../../../packaging/gnome-extension/aujar-windows@aujar.dev/", $name)),
        )),+]
    };
}

const FILES: &[(&str, &str)] = extension_files![
    "metadata.json",
    "extension.js",
    "aujar.js",
    "windows.js",
    "clipboard.js",
    "stickies.js",
    "awake.js",
    "nepaliDate.js",
    "stylesheet.css",
    "icons/aujar-awake-symbolic.svg",
    "icons/aujar-clipboard-symbolic.svg",
];

fn target_dir() -> Result<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .context("neither XDG_DATA_HOME nor HOME is set")?;

    Ok(data.join("gnome-shell/extensions").join(UUID))
}

/// Run `gnome-extensions <args>`; `None` when the tool is missing.
fn gnome_extensions(args: &[&str]) -> Option<std::process::Output> {
    Command::new("gnome-extensions").args(args).output().ok()
}

/// What [`ensure`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ensured {
    /// Already installed, current and enabled.
    Current,
    /// Files written (new or updated); GNOME on Wayland loads them at the next login.
    Written,
}

/// Install or update the extension's files and enable it, quietly. Files already as this
/// version ships them are left alone.
pub fn ensure() -> Result<Ensured> {
    let dir = target_dir()?;
    let program = std::env::current_exe().context("could not tell where aujar is")?;
    let program = program.to_string_lossy().into_owned();
    let wanted = FILES
        .iter()
        .copied()
        .chain(std::iter::once((PROGRAM_FILE, program.as_str())));
    let mut written = false;

    for (name, contents) in wanted {
        let path = dir.join(name);

        if std::fs::read_to_string(&path).is_ok_and(|current| current == contents) {
            continue;
        }

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }

        std::fs::write(&path, contents)
            .with_context(|| format!("could not write {}", path.display()))?;
        written = true;
    }

    enable();

    Ok(if written {
        Ensured::Written
    } else {
        Ensured::Current
    })
}

/// Enable the extension. `gnome-extensions enable` refuses one the shell has not loaded yet
/// (always the case right after installing on Wayland), so then add it to the list GNOME Shell
/// reads at login.
fn enable() {
    if gnome_extensions(&["enable", UUID]).is_some_and(|output| output.status.success()) {
        return;
    }

    let Ok(output) = Command::new("gsettings")
        .args(["get", "org.gnome.shell", "enabled-extensions"])
        .output()
    else {
        return;
    };

    if !output.status.success() {
        return;
    }

    let mut enabled = crate::shortcut::parse_list(&String::from_utf8_lossy(&output.stdout));

    if !enabled.iter().any(|uuid| uuid == UUID) {
        enabled.push(UUID.to_owned());

        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.shell",
                "enabled-extensions",
                &crate::shortcut::format_list(&enabled),
            ])
            .status();
    }
}

pub fn install() -> Result<()> {
    let dir = target_dir()?;

    ensure()?;

    let program = std::env::current_exe().context("could not tell where aujar is")?;

    println!("Installed the extension to {}", dir.display());
    println!("It runs {}.", program.display());

    println!(
        "Log out and back in, then run `aujar gnome-extension status`.\n\
         (X11 sessions can instead press Alt+F2, type `r`, and press Enter.)"
    );

    Ok(())
}

pub fn remove() -> Result<()> {
    let _ = gnome_extensions(&["disable", UUID]);

    let dir = target_dir()?;

    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .with_context(|| format!("could not remove {}", dir.display()))?;
        println!("Removed {}", dir.display());
    } else {
        println!("The extension is not installed.");
    }

    Ok(())
}

pub fn status() -> Result<()> {
    let dir = target_dir()?;

    println!(
        "installed: {}",
        if dir.join("extension.js").exists() {
            "yes"
        } else {
            "no"
        }
    );

    match gnome_extensions(&["info", UUID]) {
        Some(output) if output.status.success() => {
            let info = String::from_utf8_lossy(&output.stdout);
            let state = info
                .lines()
                .find_map(|line| line.trim().strip_prefix("State:"))
                .map_or("unknown", str::trim);

            println!("shell state: {state}");
        }
        Some(_) => println!("shell state: not loaded (log out and back in after installing)"),
        None => println!("shell state: `gnome-extensions` is not installed"),
    }

    let reply = Command::new("busctl")
        .args([
            "--user",
            "--timeout=2",
            "call",
            aujar_launcher::GNOME_BUS_NAME,
            aujar_launcher::GNOME_OBJECT_PATH,
            aujar_launcher::GNOME_BUS_NAME,
            "List",
        ])
        .output();

    match reply {
        Ok(output) if output.status.success() => println!("window service: answering"),
        Ok(_) => bail!(
            "window service: not answering (is the extension enabled and the session restarted?)"
        ),
        Err(error) => bail!("window service: could not run busctl: {error}"),
    }

    Ok(())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file in the extension's folder is installed (a new part not added to `FILES`
    /// would be missing on users' machines).
    #[test]
    fn every_extension_file_is_installed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packaging/gnome-extension")
            .join(UUID);
        let mut on_disk = Vec::new();
        let mut folders = vec![root.clone()];

        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).expect("folder").flatten() {
                let path = entry.path();

                if path.is_dir() {
                    folders.push(path);
                } else {
                    on_disk.push(
                        path.strip_prefix(&root)
                            .expect("inside")
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }

        let mut installed: Vec<String> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();

        on_disk.sort();
        installed.sort();
        assert_eq!(installed, on_disk);
        assert!(FILES.iter().all(|(_, contents)| !contents.is_empty()));
    }
}

// endregion: --- Tests
