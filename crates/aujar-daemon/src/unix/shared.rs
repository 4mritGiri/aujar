//! State shared by every client connection.

use aujar_core::{Capability, Health};
use aujar_ipc::Event;
use aujar_runtime::ModuleRegistry;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{collections::HashSet, sync::Arc};
use tokio::sync::broadcast;

use super::launcher_state::LauncherState;

/// Maximum simultaneous event subscribers (UIs, scripts).
const MAX_SUBSCRIBERS: usize = 16;

/// State shared by every client connection.
pub(crate) struct Shared {
    pub(crate) health: Health,
    pub(crate) registry: Arc<ModuleRegistry>,
    pub(crate) launcher: std::sync::Mutex<LauncherState>,
    pub(crate) mouse_borders: aujar_mouse_borders::service::MouseBordersModule,
    pub(crate) nexdesk: aujar_nexdesk::NexDeskModule,
    pub(crate) adb: aujar_adb::AdbModule,
    pub(crate) awake: Arc<aujar_awake::AwakeModule>,
    pub(crate) owner_uid: u32,
    pub(crate) denied: HashSet<Capability>,
    pub(crate) events: broadcast::Sender<Event>,
    pub(crate) subscribers: AtomicUsize,
    pub(crate) hotkey_status: std::sync::Mutex<String>,
}

pub(crate) fn set_hotkey_status(shared: &Shared, status: String) {
    *shared
        .hotkey_status
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = status;
}

/// Counts a subscriber for as long as it is alive.
pub(crate) struct SubscriberGuard<'a>(&'a AtomicUsize);

impl<'a> SubscriberGuard<'a> {
    pub(crate) fn acquire(counter: &'a AtomicUsize) -> Option<Self> {
        if counter.fetch_add(1, Ordering::SeqCst) >= MAX_SUBSCRIBERS {
            counter.fetch_sub(1, Ordering::SeqCst);
            None
        } else {
            Some(Self(counter))
        }
    }
}

impl Drop for SubscriberGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}
