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

pub fn install() -> Result<()> {
    let dir = target_dir()?;

    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {}", dir.display()))?;

    for (name, contents) in FILES {
        let path = dir.join(name);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        std::fs::write(&path, contents)
            .with_context(|| format!("could not write {}", path.display()))?;
    }

    let program = std::env::current_exe().context("could not tell where aujar is")?;

    std::fs::write(dir.join(PROGRAM_FILE), program.to_string_lossy().as_bytes())
        .with_context(|| format!("could not write {}", dir.join(PROGRAM_FILE).display()))?;

    println!("Installed the extension to {}", dir.display());
    println!("It runs {}.", program.display());

    match gnome_extensions(&["enable", UUID]) {
        Some(output) if output.status.success() => {
            println!("Enabled {UUID}.");
        }
        _ => println!(
            "Could not enable it yet (GNOME has not seen it); this is normal before the next login."
        ),
    }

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
