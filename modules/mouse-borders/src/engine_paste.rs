//! The engine's side of copying files and folders on one machine and pasting them on
//! another (see [`crate::paste`]).
//!
//! Sending: copied files on the clipboard become a batch when control moves to a peer. The
//! walk runs off the engine; then the batch is announced and its files offered a few at a
//! time, each streamed like any other file once the peer accepts it.
//!
//! Receiving: an announced batch gets its own folder; its files are accepted without asking
//! (the peer is paired and the paths are checked), and once all are in, the copied items go
//! on this machine's clipboard.

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use super::{Actor, Event, random_id};
use crate::{
    audit::AuditEvent,
    backend::ClipboardContent,
    clipboard,
    error::{Error, Result},
    layout::MachineName,
    paste::{self, Announcement, Finished, Plan, PlannedFile},
    protocol::{FileMessage, Message},
    transfer::{Outgoing, Progress},
};

/// Files of a paste offered to a peer at once; the rest wait their turn.
const IN_FLIGHT: usize = 4;

/// What is being sent to one peer.
#[derive(Debug, Default)]
pub(super) struct Sending {
    pub(super) queue: VecDeque<(u64, PlannedFile)>,
    pub(super) in_flight: BTreeMap<u64, InFlight>,
    /// Each batch's totals and what is finished, by batch id.
    pub(super) batches: BTreeMap<u64, SendBatch>,
}

/// A file offered and not yet finished with.
#[derive(Debug)]
pub(super) struct InFlight {
    pub(super) batch: u64,
    pub(super) size: u64,
    pub(super) progress: Arc<Progress>,
}

#[derive(Debug, Default)]
pub(super) struct SendBatch {
    pub(super) files: usize,
    pub(super) bytes: u64,
    pub(super) files_done: usize,
    pub(super) bytes_done: u64,
}

/// An incoming paste batch announcement.
pub(super) struct Announced {
    pub batch: u64,
    pub roots: Vec<String>,
    pub empty_dirs: Vec<String>,
    pub files: u32,
    pub bytes: u64,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// `3.4 MB`, for messages.
fn size_text(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;

    if bytes < 1024 * 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / MB)
    }
}

impl Actor {
    // ---- sending -----------------------------------------------------------------------

    /// Copied files are on the clipboard and `to` is about to be worked with: plan the batch
    /// off the engine (walking folders reads the disk).
    pub(super) fn start_paste(
        &mut self,
        to: &MachineName,
        paths: Vec<PathBuf>,
        fingerprint: [u8; 32],
    ) {
        if !self.cfg.transfer_files {
            return;
        }

        let Some(peer) = self.peers.get(to) else {
            return;
        };

        if !peer.features.files {
            self.sent_clip.insert(to.clone(), fingerprint);
            self.log(format!(
                "not sending the copied files: {to} has file transfer switched off"
            ));
            return;
        }

        // Once per clipboard value, even when the plan fails.
        self.sent_clip.insert(to.clone(), fingerprint);

        let events = self.events.clone();
        let max_file = self.cfg.max_file_bytes;
        let to = to.clone();

        tokio::spawn(async move {
            let plan = tokio::task::spawn_blocking(move || paste::plan(&paths, max_file))
                .await
                .map_err(|error| Error::Other(error.to_string()))
                .and_then(|plan| plan);

            let _ = events.send(Event::PastePlanned { to, plan }).await;
        });
    }

    pub(super) fn on_paste_planned(&mut self, to: MachineName, plan: Result<Plan>) {
        let plan = match plan {
            Ok(plan) => plan,
            Err(error) => {
                self.log(format!(
                    "not sending the copied files to {to}: {}",
                    error.reason()
                ));
                return;
            }
        };

        if !self.peers.contains_key(&to) {
            return;
        }

        let batch = random_id();
        let files = plan.files.len();

        self.send(
            &to,
            Message::File(FileMessage::BatchBegin {
                batch,
                roots: plan.roots.clone(),
                empty_dirs: plan.empty_dirs.clone(),
                files: u32::try_from(files).unwrap_or(u32::MAX),
                bytes: plan.bytes,
            }),
        );
        self.audit(AuditEvent::PasteSent {
            peer: to.to_string(),
            files: files as u64,
            bytes: plan.bytes,
        });

        let mut message = format!(
            "sending {} copied item(s) to {to}: {files} file(s), {}",
            plan.roots.len(),
            size_text(plan.bytes)
        );

        if !plan.skipped.is_empty() {
            let shown: Vec<_> = plan.skipped.iter().take(3).cloned().collect();
            let more = plan.skipped.len().saturating_sub(shown.len());

            message.push_str(&format!(" (left out: {}", shown.join("; ")));

            if more > 0 {
                message.push_str(&format!(" and {more} more"));
            }

            message.push(')');
        }

        if files > 0 {
            let sending = self.pasting.entry(to.clone()).or_default();

            sending.batches.insert(
                batch,
                SendBatch {
                    files,
                    bytes: plan.bytes,
                    ..SendBatch::default()
                },
            );
            sending
                .queue
                .extend(plan.files.into_iter().map(|file| (batch, file)));
        }

        // Logged last, so the status it publishes already shows the batch.
        self.log(message);
        self.pump_paste(&to);
    }

    /// Offer queued files to `to` while fewer than [`IN_FLIGHT`] are on their way.
    pub(super) fn pump_paste(&mut self, to: &MachineName) {
        loop {
            let Some(sending) = self.pasting.get_mut(to) else {
                return;
            };

            if sending.in_flight.len() >= IN_FLIGHT {
                return;
            }

            let Some((batch, file)) = sending.queue.pop_front() else {
                if sending.in_flight.is_empty() {
                    self.pasting.remove(to);
                }

                return;
            };

            let id = random_id();

            sending.in_flight.insert(
                id,
                InFlight {
                    batch,
                    size: file.size,
                    progress: Arc::default(),
                },
            );

            let name = file
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&file.path)
                .to_owned();

            self.outgoing.insert(
                (to.clone(), id),
                Outgoing {
                    path: file.source,
                    name,
                    size: file.size,
                },
            );

            if !self.send(
                to,
                Message::File(FileMessage::OfferPath {
                    id,
                    batch,
                    path: file.path,
                    size: file.size,
                }),
            ) {
                return;
            }
        }
    }

    /// A file we offered is finished with (sent, refused or failed). Returns whether it was
    /// part of a paste (then the next one is offered).
    pub(super) fn paste_file_settled(&mut self, to: &MachineName, id: u64) -> bool {
        let Some(sending) = self.pasting.get_mut(to) else {
            return false;
        };
        let Some(file) = sending.in_flight.remove(&id) else {
            return false;
        };

        // A file that failed counts as finished with too: the batch moves on.
        let done = sending.batches.get_mut(&file.batch).is_some_and(|batch| {
            batch.files_done += 1;
            batch.bytes_done += file.size;
            batch.files_done >= batch.files
        });

        if done {
            sending.batches.remove(&file.batch);
        }

        self.pump_paste(to);

        true
    }

    /// A file finished streaming to `to`.
    pub(super) fn on_file_sent(
        &mut self,
        to: MachineName,
        id: u64,
        outcome: std::result::Result<(), String>,
    ) {
        let file = self.outgoing.remove(&(to.clone(), id));
        let pasted = self.paste_file_settled(&to, id);

        // Already finished with (the peer cancelled it, or went away).
        let Some(Outgoing { name, .. }) = file else {
            return;
        };

        match outcome {
            Ok(()) if pasted => {}
            Ok(()) => self.log(format!("sent `{name}` to {to}")),
            Err(error) => self.log(format!("could not send `{name}` to {to}: {error}")),
        }
    }

    // ---- receiving ---------------------------------------------------------------------

    pub(super) async fn on_batch_begin(&mut self, from: MachineName, announced: Announced) {
        if !(self.cfg.transfer_files && self.cfg.share_clipboard) {
            // Its files are refused one by one as they are offered.
            self.log(format!(
                "{from} sent copied files; refused because file transfer or clipboard sharing is off"
            ));
            return;
        }

        let receive_dir = self.files.dir().to_owned();
        let announcement = Announcement {
            batch: announced.batch,
            roots: &announced.roots,
            empty_dirs: &announced.empty_dirs,
            files: announced.files,
            bytes: announced.bytes,
        };

        match self.batches.begin(
            &from,
            &announcement,
            &receive_dir,
            (Instant::now(), unix_now()),
        ) {
            Ok(dir) => {
                self.log(format!(
                    "receiving {} copied item(s) from {from}: {} file(s), {}, into {}",
                    announced.roots.len(),
                    announced.files,
                    size_text(announced.bytes),
                    dir.display()
                ));

                if let Some(finished) = self.batches.finish_if_empty(&from, announced.batch) {
                    self.on_paste_finished(&from, finished).await;
                }
            }
            Err(error) => self.log(format!("refused copied files from {from}: {error}")),
        }
    }

    pub(super) async fn on_offer_path(
        &mut self,
        from: MachineName,
        id: u64,
        batch: u64,
        path: String,
        size: u64,
    ) {
        // Already on the wire when this machine cancelled the paste.
        if self.batch_was_cancelled(&from, batch) {
            self.send(
                &from,
                Message::File(FileMessage::Reject {
                    id,
                    reason: "the paste was cancelled".into(),
                }),
            );
            return;
        }

        let verdict = if self.cfg.transfer_files && self.cfg.share_clipboard {
            match self.batches.place(&from, batch, &path) {
                Ok((folder, name)) => {
                    self.files
                        .offer_into(&from, id, &folder, &name, size, Instant::now())
                        .await
                }
                Err(error) => Err(error),
            }
        } else {
            Err(Error::Transfer(
                "file transfer or clipboard sharing is off".into(),
            ))
        };

        match verdict {
            Ok(()) => {
                self.paste_files.insert((from.clone(), id), batch);
                self.send(&from, Message::File(FileMessage::Accept { id }));
            }
            Err(error) => {
                let reason = error.to_string();

                self.send(
                    &from,
                    Message::File(FileMessage::Reject {
                        id,
                        reason: reason.clone(),
                    }),
                );
                self.audit(AuditEvent::FileRefused {
                    peer: from.to_string(),
                    name: path.clone(),
                    reason: reason.clone(),
                });
                self.log(format!("refused `{path}` from {from}: {reason}"));

                if let Some(finished) = self.batches.file_done(&from, batch, false) {
                    self.on_paste_finished(&from, finished).await;
                }
            }
        }
    }

    /// A file from `from` arrived (`ok`) or failed. Returns whether it belonged to a paste.
    pub(super) async fn paste_file_done(&mut self, from: &MachineName, id: u64, ok: bool) -> bool {
        let Some(batch) = self.paste_files.remove(&(from.clone(), id)) else {
            return false;
        };

        if let Some(finished) = self.batches.file_done(from, batch, ok) {
            self.on_paste_finished(from, finished).await;
        }

        true
    }

    async fn on_paste_finished(&mut self, from: &MachineName, finished: Finished) {
        match finished {
            Finished::Complete { dir, roots, files } => {
                self.audit(AuditEvent::PasteReceived {
                    peer: from.to_string(),
                    folder: dir.display().to_string(),
                    files: files as u64,
                    complete: true,
                });

                let content = ClipboardContent::Files(roots);
                let fingerprint = clipboard::fingerprint(&content);

                // Remember it first so it is not sent straight back.
                self.applied_clip = Some(fingerprint);
                self.sent_clip.insert(from.clone(), fingerprint);
                self.local_clip = Some(content.clone());

                let written = match self.clipboard.clone() {
                    Some(clipboard) => clipboard
                        .write(&content)
                        .await
                        .map_err(|error| error.reason()),
                    None => Err("clipboard sharing is unavailable".to_owned()),
                };

                match written {
                    Ok(()) => self.log(format!(
                        "copied files from {from} are here: paste them with Ctrl+V in a file manager \
                         (also in {})",
                        dir.display()
                    )),
                    Err(error) => self.log(format!(
                        "copied files from {from} are in {} (not on the clipboard: {error})",
                        dir.display()
                    )),
                }
            }
            Finished::Incomplete {
                dir,
                arrived,
                failed,
            } => {
                self.audit(AuditEvent::PasteReceived {
                    peer: from.to_string(),
                    folder: dir.display().to_string(),
                    files: arrived as u64,
                    complete: false,
                });
                self.log(format!(
                    "{failed} of {} copied files from {from} did not arrive; the rest are in {}",
                    arrived + failed,
                    dir.display()
                ));
            }
        }
    }

    // ---- housekeeping ------------------------------------------------------------------

    /// `peer` went away: forget what was being sent to it or received from it.
    pub(super) fn forget_paste_peer(&mut self, peer: &MachineName) {
        self.pasting.remove(peer);
        self.paste_files.retain(|(from, _), _| from != peer);
        self.paste_dropped.retain(|(from, _)| from != peer);
        self.cancelled_batches.retain(|(from, _)| from != peer);

        if self.batches.drop_peer(peer) > 0 {
            self.log(format!(
                "copied files from {peer} did not all arrive (it disconnected)"
            ));
        }
    }

    /// Give up pastes that have taken far too long.
    pub(super) fn expire_pastes(&mut self, now: Instant) {
        for (peer, batch) in self.batches.expire(now) {
            self.paste_files
                .retain(|(from, _), known| !(from == &peer && *known == batch));
            self.log(format!(
                "copied files from {peer} took too long; gave up waiting"
            ));
        }
    }
}
