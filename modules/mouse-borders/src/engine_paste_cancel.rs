//! How far copied files on their way have got, and stopping them (`aujar mwb cancel`, the
//! Cancel button in Settings), from either end.
//!
//! Cancelling tells the other machine (`BatchCancel`), stops the files being streamed at their
//! next chunk, and on the receiving end removes the half-received files; what arrived whole
//! stays in the batch folder. Traffic for a cancelled batch that was already on the wire is
//! dropped quietly instead of being reported as failures.

use std::path::PathBuf;

use super::Actor;
use crate::{
    layout::MachineName,
    protocol::{FileMessage, Message},
    status::PasteProgress,
};

/// At most this many cancelled transfers and batches are remembered per kind (late traffic for
/// them is dropped quietly); older ones are forgotten.
const REMEMBERED: usize = 256;

impl Actor {
    /// Copied files on their way, both directions, for the status.
    pub(super) fn paste_progress(&self) -> Vec<PasteProgress> {
        let mut pastes: Vec<PasteProgress> = self
            .pasting
            .iter()
            .flat_map(|(peer, sending)| {
                sending.batches.iter().map(move |(id, batch)| {
                    let streaming: u64 = sending
                        .in_flight
                        .values()
                        .filter(|file| file.batch == *id)
                        .map(|file| file.progress.sent().min(file.size))
                        .sum();

                    PasteProgress {
                        peer: peer.to_string(),
                        sending: true,
                        files_done: batch.files_done as u64,
                        files: batch.files as u64,
                        bytes_done: (batch.bytes_done + streaming).min(batch.bytes),
                        bytes: batch.bytes,
                        folder: None,
                    }
                })
            })
            .collect();

        pastes.extend(
            self.batches
                .progress()
                .into_iter()
                .map(|batch| PasteProgress {
                    peer: batch.from.to_string(),
                    sending: false,
                    files_done: batch.files_done as u64,
                    files: batch.files as u64,
                    bytes_done: batch.bytes_done,
                    bytes: batch.bytes,
                    folder: Some(batch.dir.display().to_string()),
                }),
        );

        pastes
    }

    /// Stop every paste, both directions. Returns how many there were.
    pub(super) async fn cancel_pastes(&mut self) -> usize {
        let mut cancelled = 0;

        let sending: Vec<(MachineName, Vec<u64>)> = self
            .pasting
            .iter()
            .map(|(peer, sending)| (peer.clone(), sending.batches.keys().copied().collect()))
            .collect();

        for (peer, batches) in sending {
            for batch in batches {
                if self.cancel_sending_batch(&peer, batch) {
                    self.send(&peer, Message::File(FileMessage::BatchCancel { batch }));
                    cancelled += 1;
                }
            }
        }

        for (peer, batch) in self.batches.keys() {
            if self.drop_received_batch(&peer, batch).await.is_some() {
                self.send(&peer, Message::File(FileMessage::BatchCancel { batch }));
                cancelled += 1;
            }
        }

        cancelled
    }

    /// The other end stopped `batch`, whichever way it was going.
    pub(super) async fn on_batch_cancel(&mut self, from: MachineName, batch: u64) {
        if let Some(dir) = self.drop_received_batch(&from, batch).await {
            self.log(format!(
                "{from} stopped sending the copied files; what arrived is in {}",
                dir.display()
            ));
        } else if self.cancel_sending_batch(&from, batch) {
            self.log(format!(
                "{from} cancelled the copied files you were sending"
            ));
        }
    }

    /// Stop sending `batch` to `peer`: nothing more is offered, files being streamed stop at
    /// their next chunk, offers not yet accepted are forgotten. Returns whether it was going.
    fn cancel_sending_batch(&mut self, peer: &MachineName, batch: u64) -> bool {
        let Some(sending) = self.pasting.get_mut(peer) else {
            return false;
        };

        if sending.batches.remove(&batch).is_none() {
            return false;
        }

        sending.queue.retain(|(queued, _)| *queued != batch);

        let ids: Vec<u64> = sending
            .in_flight
            .iter()
            .filter(|(_, file)| file.batch == batch)
            .map(|(id, _)| *id)
            .collect();

        for id in ids {
            if let Some(file) = sending.in_flight.remove(&id) {
                file.progress.cancel();
            }

            // Its stream (if any) then ends quietly, and a late `Accept` finds nothing.
            self.outgoing.remove(&(peer.clone(), id));
        }

        self.pump_paste(peer);

        true
    }

    /// Stop receiving `batch` from `peer`: half-received files are removed, late chunks for
    /// them dropped. Returns the batch folder if it was being received.
    async fn drop_received_batch(&mut self, peer: &MachineName, batch: u64) -> Option<PathBuf> {
        if !self.batches.contains(peer, batch) {
            return None;
        }

        let ids: Vec<u64> = self
            .paste_files
            .iter()
            .filter(|((from, _), known)| from == peer && **known == batch)
            .map(|((_, id), _)| *id)
            .collect();

        for id in ids {
            self.paste_files.remove(&(peer.clone(), id));
            self.files.abort(peer, id).await;
            remember(&mut self.paste_dropped, (peer.clone(), id));
        }

        remember(&mut self.cancelled_batches, (peer.clone(), batch));

        self.batches.cancel(peer, batch)
    }

    /// Whether traffic for transfer `id` from `peer` belongs to a cancelled paste. `last`: it
    /// is the transfer's final message (`Done` or `Abort`), so it is forgotten afterwards.
    pub(super) fn dropped_transfer(&mut self, peer: &MachineName, id: u64, last: bool) -> bool {
        let key = (peer.clone(), id);

        if last {
            self.paste_dropped.remove(&key)
        } else {
            self.paste_dropped.contains(&key)
        }
    }

    /// Whether `batch` from `peer` was cancelled here (its late offers are refused quietly).
    pub(super) fn batch_was_cancelled(&self, peer: &MachineName, batch: u64) -> bool {
        self.cancelled_batches.contains(&(peer.clone(), batch))
    }
}

/// Add `key`, forgetting an arbitrary old entry when full (ids are random, so which one goes
/// does not matter much: the set only quietens late traffic).
fn remember(set: &mut std::collections::BTreeSet<(MachineName, u64)>, key: (MachineName, u64)) {
    if set.len() >= REMEMBERED
        && let Some(first) = set.iter().next().cloned()
    {
        set.remove(&first);
    }

    set.insert(key);
}
