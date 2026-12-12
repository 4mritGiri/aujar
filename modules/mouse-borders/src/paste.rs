//! Copy files on one machine, paste them on another: the files and folders on the clipboard
//! travel as one *batch* when control moves to another machine, and once they have all
//! arrived the receiving machine puts them on its own clipboard, so `Ctrl+V` in a file manager
//! pastes them.
//!
//! The sender walks what was copied ([`plan`]): regular files and folders, never following
//! symbolic links, within a file count, a total size and the per-file limit. The receiver
//! trusts none of it: every path is checked again ([`relative_path`]: no `..`, no absolute
//! paths, no control characters, bounded depth and length) and lands in a fresh folder of its
//! own under the receive folder, `Clipboard from <machine> <time>`, through the same safe
//! file receiver as `aujar mwb send` (no overwriting, checksums, `.part` files).

use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{
    error::{Error, Result},
    layout::MachineName,
};

/// Most files in one batch.
pub const MAX_BATCH_FILES: usize = 2_000;
/// Most bytes in one batch.
pub const MAX_BATCH_BYTES: u64 = 1024 * 1024 * 1024;
/// Most copied items (top-level files and folders) in one batch.
pub const MAX_ROOTS: usize = 64;
/// Most empty folders carried in one batch (folders with files are made as files arrive).
pub const MAX_EMPTY_DIRS: usize = 200;
/// Longest relative path, in bytes.
pub const MAX_PATH_BYTES: usize = 1024;
/// Deepest relative path, in components.
pub const MAX_DEPTH: usize = 32;
/// Longest single name, in bytes.
const MAX_NAME_BYTES: usize = 255;
/// A batch that has not finished after this long is given up.
pub const BATCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// A peer's relative path, checked: `photos/2024/a.jpg` becomes those three components.
/// Refuses anything that could leave the batch folder or confuse a file manager.
pub fn relative_path(text: &str) -> Result<PathBuf> {
    let bad = |why: &str| Error::Transfer(format!("refused the path `{text}`: {why}"));

    if text.is_empty() || text.len() > MAX_PATH_BYTES {
        return Err(bad("empty or too long"));
    }

    let parts: Vec<&str> = text.split('/').collect();

    if parts.len() > MAX_DEPTH {
        return Err(bad("too deep"));
    }

    let mut path = PathBuf::new();

    for part in parts {
        if part.is_empty() || part == "." || part == ".." {
            return Err(bad("empty, `.` or `..` component"));
        }

        if part.len() > MAX_NAME_BYTES
            || part.contains('\\')
            || part.contains(':')
            || part.chars().any(char::is_control)
        {
            return Err(bad("unusable name"));
        }

        path.push(part);
    }

    // Belt and braces: what was built must be plain names only.
    if path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        Ok(path)
    } else {
        Err(bad("not a plain relative path"))
    }
}

/// One file to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    pub source: PathBuf,
    /// Where it goes in the batch, `/`-separated.
    pub path: String,
    pub size: u64,
}

/// What a batch carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The copied items' names, as they will appear on the other clipboard.
    pub roots: Vec<String>,
    /// Folders with nothing in them, `/`-separated (others come with their files).
    pub empty_dirs: Vec<String>,
    pub files: Vec<PlannedFile>,
    pub bytes: u64,
    /// What was left out and why (links, special files, files over the limit).
    pub skipped: Vec<String>,
}

/// Walk the copied `paths` (blocking: run it off the engine). Errors only when nothing at
/// all can be sent or a limit is exceeded; smaller problems are listed in `skipped`.
pub fn plan(paths: &[PathBuf], max_file_bytes: u64) -> Result<Plan> {
    if paths.len() > MAX_ROOTS {
        return Err(Error::Transfer(format!(
            "{} items copied; at most {MAX_ROOTS} are sent at once",
            paths.len()
        )));
    }

    let mut plan = Plan::default();

    for source in paths {
        let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
            plan.skipped
                .push(format!("{}: no usable name", source.display()));
            continue;
        };
        let root = unique_root(&plan.roots, name);

        walk(source, &root, max_file_bytes, &mut plan, 0)?;

        // A root that was skipped entirely (a link, an unreadable file) is not listed.
        let kept = plan
            .files
            .iter()
            .any(|file| file.path == root || file.path.starts_with(&format!("{root}/")))
            || plan
                .empty_dirs
                .iter()
                .any(|dir| dir == &root || dir.starts_with(&format!("{root}/")));

        if kept {
            plan.roots.push(root);
        }
    }

    // The announcement must fit one message: leave out empty folders past the budget.
    let mut listed: usize = plan.roots.iter().map(String::len).sum();
    let mut dropped = 0;

    plan.empty_dirs.retain(|dir| {
        let fits = listed + dir.len() <= crate::protocol::MAX_BATCH_LIST_BYTES;

        if fits {
            listed += dir.len();
        } else {
            dropped += 1;
        }

        fits
    });

    if dropped > 0 {
        plan.skipped
            .push(format!("{dropped} empty folders: too many to list"));
    }

    if plan.roots.is_empty() {
        return Err(Error::Transfer(if plan.skipped.is_empty() {
            "nothing to send".into()
        } else {
            format!("nothing to send ({})", plan.skipped.join("; "))
        }));
    }

    Ok(plan)
}

/// `name`, or `name (1)` when an earlier copied item has the same name.
fn unique_root(taken: &[String], name: &str) -> String {
    (0..)
        .map(|n| match n {
            0 => name.to_owned(),
            n => match name.rsplit_once('.') {
                Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
                _ => format!("{name} ({n})"),
            },
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| name.to_owned())
}

fn walk(
    source: &Path,
    path: &str,
    max_file_bytes: u64,
    plan: &mut Plan,
    depth: usize,
) -> Result<()> {
    if depth >= MAX_DEPTH || path.len() > MAX_PATH_BYTES {
        plan.skipped.push(format!("{path}: too deep"));
        return Ok(());
    }

    // `symlink_metadata`: a link is never followed (it could lead anywhere).
    let metadata = match std::fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) => {
            plan.skipped.push(format!("{path}: {error}"));
            return Ok(());
        }
    };

    if metadata.is_symlink() {
        plan.skipped.push(format!("{path}: a link, not sent"));
    } else if metadata.is_file() {
        if metadata.len() > max_file_bytes {
            plan.skipped.push(format!(
                "{path}: over the {} MB limit",
                max_file_bytes / (1024 * 1024)
            ));
            return Ok(());
        }

        plan.bytes += metadata.len();
        plan.files.push(PlannedFile {
            source: source.to_owned(),
            path: path.to_owned(),
            size: metadata.len(),
        });

        if plan.files.len() > MAX_BATCH_FILES {
            return Err(Error::Transfer(format!(
                "more than {MAX_BATCH_FILES} files copied; send fewer at once"
            )));
        }

        if plan.bytes > MAX_BATCH_BYTES {
            return Err(Error::Transfer(format!(
                "more than {} GB copied; send less at once",
                MAX_BATCH_BYTES / (1024 * 1024 * 1024)
            )));
        }
    } else if metadata.is_dir() {
        let mut entries: Vec<_> = match std::fs::read_dir(source) {
            Ok(entries) => entries.filter_map(std::result::Result::ok).collect(),
            Err(error) => {
                plan.skipped.push(format!("{path}: {error}"));
                return Ok(());
            }
        };

        entries.sort_by_key(std::fs::DirEntry::file_name);

        if entries.is_empty() {
            if plan.empty_dirs.len() < MAX_EMPTY_DIRS {
                plan.empty_dirs.push(path.to_owned());
            }

            return Ok(());
        }

        for entry in entries {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                plan.skipped
                    .push(format!("{path}/?: a name that is not UTF-8"));
                continue;
            };

            walk(
                &entry.path(),
                &format!("{path}/{name}"),
                max_file_bytes,
                plan,
                depth + 1,
            )?;
        }
    } else {
        plan.skipped.push(format!("{path}: not a regular file"));
    }

    Ok(())
}

/// The folder a batch from `machine` lands in: `Clipboard from laptop 2026-12-12 183005`
/// (UTC). Only the machine name's safe characters are kept.
pub fn batch_folder_name(machine: &str, unix_secs: u64) -> String {
    let stamp = crate::audit::format_utc(unix_secs); // 2026-12-12T18:30:05Z
    let date = stamp.get(..10).unwrap_or("");
    let time: String = stamp
        .get(11..19)
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let machine: String = machine
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(40)
        .collect();

    format!("Clipboard from {machine} {date} {time}")
}

/// One batch being received.
#[derive(Debug)]
struct Batch {
    dir: PathBuf,
    roots: Vec<String>,
    expected: usize,
    arrived: usize,
    failed: usize,
    bytes: u64,
    received: u64,
    started: Instant,
}

/// How far a batch being received has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receiving {
    pub from: MachineName,
    pub batch: u64,
    pub dir: PathBuf,
    /// Files finished with (arrived or failed).
    pub files_done: usize,
    pub files: usize,
    pub bytes_done: u64,
    pub bytes: u64,
}

/// How a batch ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finished {
    /// Everything arrived: put `roots` on the clipboard.
    Complete {
        dir: PathBuf,
        roots: Vec<PathBuf>,
        files: usize,
    },
    /// Some files did not arrive; what did is in `dir`.
    Incomplete {
        dir: PathBuf,
        arrived: usize,
        failed: usize,
    },
}

/// A batch as announced by the sender, before any file arrives.
#[derive(Debug, Clone, Copy)]
pub struct Announcement<'a> {
    pub batch: u64,
    pub roots: &'a [String],
    pub empty_dirs: &'a [String],
    pub files: u32,
    pub bytes: u64,
}

/// The batches being received, from every peer.
#[derive(Debug, Default)]
pub struct Batches {
    batches: BTreeMap<(MachineName, u64), Batch>,
}

impl Batches {
    /// A batch was announced. Checks it, creates its folder (and its empty folders) under
    /// `receive_dir`, and returns the folder. Finished at once when it carries no files.
    pub fn begin(
        &mut self,
        from: &MachineName,
        announced: &Announcement<'_>,
        receive_dir: &Path,
        now: (Instant, u64),
    ) -> Result<PathBuf> {
        let Announcement {
            batch,
            roots,
            empty_dirs,
            files,
            bytes,
        } = *announced;

        if roots.is_empty() || roots.len() > MAX_ROOTS {
            return Err(Error::Transfer("a paste with no or too many items".into()));
        }

        if files as usize > MAX_BATCH_FILES || bytes > MAX_BATCH_BYTES {
            return Err(Error::Transfer("a paste over the size limits".into()));
        }

        if empty_dirs.len() > MAX_EMPTY_DIRS {
            return Err(Error::Transfer(
                "a paste with too many empty folders".into(),
            ));
        }

        // A root must be one plain name.
        for root in roots {
            if relative_path(root)?.components().count() != 1 {
                return Err(Error::Transfer(format!("refused the item name `{root}`")));
            }
        }

        let dirs: Vec<PathBuf> = empty_dirs
            .iter()
            .map(|dir| relative_path(dir))
            .collect::<Result<_>>()?;

        let mut dir = receive_dir.join(batch_folder_name(from.as_str(), now.1));

        // Two batches in the same second: number the second.
        for n in 1..100 {
            if !dir.exists() {
                break;
            }

            dir = receive_dir.join(format!("{} ({n})", batch_folder_name(from.as_str(), now.1)));
        }

        crate::fsutil::create_private_dir_all(&dir)?;

        for empty in &dirs {
            crate::fsutil::create_private_dir_all(&dir.join(empty))?;
        }

        self.batches.insert(
            (from.clone(), batch),
            Batch {
                dir: dir.clone(),
                roots: roots.to_vec(),
                expected: files as usize,
                arrived: 0,
                failed: 0,
                bytes,
                received: 0,
                started: now.0,
            },
        );

        Ok(dir)
    }

    /// Where file `path` of a batch goes: its folder (created) and its name.
    pub fn place(&self, from: &MachineName, batch: u64, path: &str) -> Result<(PathBuf, String)> {
        let entry = self
            .batches
            .get(&(from.clone(), batch))
            .ok_or_else(|| Error::Transfer("a file for an unknown paste".into()))?;
        let relative = relative_path(path)?;
        let root = relative
            .components()
            .next()
            .and_then(|part| part.as_os_str().to_str())
            .unwrap_or_default();

        if !entry.roots.iter().any(|known| known == root) {
            return Err(Error::Transfer(format!(
                "`{path}` is not part of the paste"
            )));
        }

        let name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::Transfer("a file without a name".into()))?
            .to_owned();
        let folder = match relative.parent() {
            Some(parent) => entry.dir.join(parent),
            None => entry.dir.clone(),
        };

        crate::fsutil::create_private_dir_all(&folder)?;

        Ok((folder, name))
    }

    /// Settles a batch at once when it carries no files (only empty folders).
    pub fn finish_if_empty(&mut self, from: &MachineName, batch: u64) -> Option<Finished> {
        let empty = self
            .batches
            .get(&(from.clone(), batch))
            .is_some_and(|entry| entry.expected == 0);

        empty.then(|| self.settle(from, batch)).flatten()
    }

    /// A file of the batch arrived (`ok`) or failed. Returns how the batch ended once every
    /// file is accounted for.
    pub fn file_done(&mut self, from: &MachineName, batch: u64, ok: bool) -> Option<Finished> {
        let entry = self.batches.get_mut(&(from.clone(), batch))?;

        if ok {
            entry.arrived += 1;
        } else {
            entry.failed += 1;
        }

        if entry.arrived + entry.failed >= entry.expected {
            self.settle(from, batch)
        } else {
            None
        }
    }

    fn settle(&mut self, from: &MachineName, batch: u64) -> Option<Finished> {
        let entry = self.batches.remove(&(from.clone(), batch))?;

        Some(if entry.failed == 0 {
            Finished::Complete {
                roots: entry
                    .roots
                    .iter()
                    .map(|root| entry.dir.join(root))
                    .collect(),
                dir: entry.dir,
                files: entry.arrived,
            }
        } else {
            Finished::Incomplete {
                dir: entry.dir,
                arrived: entry.arrived,
                failed: entry.failed,
            }
        })
    }

    /// `bytes` more of the batch's data arrived.
    pub fn add_bytes(&mut self, from: &MachineName, batch: u64, bytes: u64) {
        if let Some(entry) = self.batches.get_mut(&(from.clone(), batch)) {
            entry.received = entry.received.saturating_add(bytes);
        }
    }

    pub fn contains(&self, from: &MachineName, batch: u64) -> bool {
        self.batches.contains_key(&(from.clone(), batch))
    }

    /// Every batch being received, as `(peer, batch)`.
    pub fn keys(&self) -> Vec<(MachineName, u64)> {
        self.batches.keys().cloned().collect()
    }

    /// Stop receiving a batch; returns its folder (what arrived stays there).
    pub fn cancel(&mut self, from: &MachineName, batch: u64) -> Option<PathBuf> {
        self.batches
            .remove(&(from.clone(), batch))
            .map(|entry| entry.dir)
    }

    /// How far each batch has got.
    pub fn progress(&self) -> Vec<Receiving> {
        self.batches
            .iter()
            .map(|((from, batch), entry)| Receiving {
                from: from.clone(),
                batch: *batch,
                dir: entry.dir.clone(),
                files_done: entry.arrived + entry.failed,
                files: entry.expected,
                bytes_done: entry.received.min(entry.bytes),
                bytes: entry.bytes,
            })
            .collect()
    }

    /// Forget every batch from `peer` (it went away); returns how many there were.
    pub fn drop_peer(&mut self, peer: &MachineName) -> usize {
        let before = self.batches.len();

        self.batches.retain(|(from, _), _| from != peer);

        before - self.batches.len()
    }

    /// Give up batches older than [`BATCH_TIMEOUT`]; returns them.
    pub fn expire(&mut self, now: Instant) -> Vec<(MachineName, u64)> {
        let stale: Vec<_> = self
            .batches
            .iter()
            .filter(|(_, entry)| now.saturating_duration_since(entry.started) > BATCH_TIMEOUT)
            .map(|(key, _)| key.clone())
            .collect();

        for key in &stale {
            self.batches.remove(key);
        }

        stale
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "paste_tests.rs"]
mod tests;

// endregion: --- Tests
