//! In-memory backends: deterministic stand-ins for tests, demos and `--dry-run` style use.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use aujar_core::{Position, Size};
use tokio::sync::mpsc;

use super::{
    CapturedInput, Clipboard, ClipboardContent, Desktop, EdgeControl, EdgeEvent, EdgeWatcher,
    InputSink, InputSource, ScreenLocker,
};
use crate::{
    error::{Error, Result},
    input::Button,
};

/// Input fed from a channel; reports whether it is currently grabbed.
pub struct MemorySource {
    events: mpsc::UnboundedReceiver<CapturedInput>,
    grabbed: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct MemorySourceHandle {
    events: mpsc::UnboundedSender<CapturedInput>,
    grabbed: Arc<AtomicBool>,
}

impl MemorySource {
    pub fn new() -> (Self, MemorySourceHandle) {
        let (events_tx, events) = mpsc::unbounded_channel();
        let grabbed = Arc::new(AtomicBool::new(false));

        (
            Self {
                events,
                grabbed: Arc::clone(&grabbed),
            },
            MemorySourceHandle {
                events: events_tx,
                grabbed,
            },
        )
    }
}

impl MemorySourceHandle {
    pub fn send(&self, input: CapturedInput) {
        let _ = self.events.send(input);
    }

    pub fn is_grabbed(&self) -> bool {
        self.grabbed.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl InputSource for MemorySource {
    async fn next(&mut self) -> Result<Option<CapturedInput>> {
        Ok(self.events.recv().await)
    }

    fn set_grab(&mut self, grabbed: bool) -> Result<()> {
        self.grabbed.store(grabbed, Ordering::SeqCst);

        Ok(())
    }
}

/// One injected action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SinkEvent {
    PointerAbs(Position),
    PointerRel(i32, i32),
    Button(Button, bool),
    Wheel(i32, i32),
    Key(u16, bool),
    Nudge,
}

/// Shared log of everything a [`MemorySink`] injected.
#[derive(Clone, Default)]
pub struct SinkLog(Arc<Mutex<Vec<SinkEvent>>>);

impl SinkLog {
    pub fn snapshot(&self) -> Vec<SinkEvent> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Take and clear the recorded events.
    pub fn take(&self) -> Vec<SinkEvent> {
        std::mem::take(
            &mut *self
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    pub fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

pub struct MemorySink {
    log: SinkLog,
}

impl MemorySink {
    pub fn new() -> (Self, SinkLog) {
        let log = SinkLog::default();

        (Self { log: log.clone() }, log)
    }

    fn record(&self, event: SinkEvent) -> Result<()> {
        self.log
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event);

        Ok(())
    }
}

impl InputSink for MemorySink {
    fn pointer_abs(&mut self, position: Position) -> Result<()> {
        self.record(SinkEvent::PointerAbs(position))
    }

    fn pointer_rel(&mut self, dx: i32, dy: i32) -> Result<()> {
        self.record(SinkEvent::PointerRel(dx, dy))
    }

    fn button(&mut self, button: Button, pressed: bool) -> Result<()> {
        self.record(SinkEvent::Button(button, pressed))
    }

    fn wheel(&mut self, horizontal: i32, vertical: i32) -> Result<()> {
        self.record(SinkEvent::Wheel(horizontal, vertical))
    }

    fn key(&mut self, key: u16, pressed: bool) -> Result<()> {
        self.record(SinkEvent::Key(key, pressed))
    }

    fn nudge(&mut self) -> Result<()> {
        self.record(SinkEvent::Nudge)
    }
}

/// A desktop of fixed size whose pointer the test moves.
#[derive(Clone)]
pub struct MemoryDesktop {
    size: Size,
    pointer: Arc<Mutex<Option<Position>>>,
    links: Arc<Mutex<Vec<String>>>,
}

impl MemoryDesktop {
    /// `tracks_pointer: false` mimics a Wayland session that cannot report the pointer.
    pub fn new(size: Size, tracks_pointer: bool) -> Self {
        Self {
            size,
            pointer: Arc::new(Mutex::new(
                tracks_pointer.then_some(Position { x: 0, y: 0 }),
            )),
            links: Arc::default(),
        }
    }

    /// The links "opened" so far (none really is).
    pub fn opened_links(&self) -> Vec<String> {
        self.links
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn set_pointer(&self, position: Position) {
        let mut pointer = self
            .pointer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if pointer.is_some() {
            *pointer = Some(position);
        }
    }
}

impl Desktop for MemoryDesktop {
    fn screen_size(&self) -> Result<Size> {
        Ok(self.size)
    }

    fn pointer(&self) -> Result<Position> {
        self.pointer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .ok_or_else(|| Error::unsupported("pointer tracking", "memory desktop"))
    }

    fn open_link(&self, link: &str) -> Result<()> {
        self.links
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(link.to_owned());

        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct MemoryClipboard {
    content: Arc<Mutex<Option<ClipboardContent>>>,
    /// Behaves like GNOME on Wayland: the engine may only read it when control moves.
    quiet: bool,
}

impl MemoryClipboard {
    /// A clipboard that must not be polled from the background.
    pub fn without_polling() -> Self {
        Self {
            quiet: true,
            ..Self::default()
        }
    }

    pub fn set(&self, content: ClipboardContent) {
        *self
            .content
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(content);
    }

    pub fn get(&self) -> Option<ClipboardContent> {
        self.content
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl Clipboard for MemoryClipboard {
    fn polls_in_background(&self) -> bool {
        !self.quiet
    }

    async fn read(&self) -> Result<Option<ClipboardContent>> {
        Ok(self.get())
    }

    async fn write(&self, content: &ClipboardContent) -> Result<()> {
        self.set(content.clone());

        Ok(())
    }
}

/// Counts how often the screen was locked.
#[derive(Clone, Default)]
pub struct MemoryLocker(Arc<Mutex<u32>>);

impl MemoryLocker {
    pub fn count(&self) -> u32 {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[async_trait]
impl ScreenLocker for MemoryLocker {
    async fn lock(&self) -> Result<()> {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;

        Ok(())
    }
}

/// An [`EdgeWatcher`] driven by hand, for tests: what the desktop would report goes in through
/// the [`EdgeHandle`], and what the engine asked of it can be read back.
pub struct MemoryEdges {
    inbound: mpsc::UnboundedReceiver<EdgeEvent>,
    controls: Arc<Mutex<Vec<EdgeControl>>>,
}

#[derive(Clone)]
pub struct EdgeHandle {
    inbound: mpsc::UnboundedSender<EdgeEvent>,
    controls: Arc<Mutex<Vec<EdgeControl>>>,
}

impl MemoryEdges {
    pub fn new() -> (Self, EdgeHandle) {
        let (inbound_tx, inbound) = mpsc::unbounded_channel();
        let controls = Arc::new(Mutex::new(Vec::new()));

        (
            Self {
                inbound,
                controls: Arc::clone(&controls),
            },
            EdgeHandle {
                inbound: inbound_tx,
                controls,
            },
        )
    }
}

impl EdgeHandle {
    /// The desktop reports something.
    pub fn send(&self, event: EdgeEvent) {
        let _ = self.inbound.send(event);
    }

    /// Everything the engine told the watcher so far.
    pub fn controls(&self) -> Vec<EdgeControl> {
        self.controls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl EdgeWatcher for MemoryEdges {
    async fn run(
        mut self: Box<Self>,
        events: mpsc::Sender<EdgeEvent>,
        mut control: mpsc::UnboundedReceiver<EdgeControl>,
    ) {
        loop {
            tokio::select! {
                event = self.inbound.recv() => match event {
                    Some(event) => {
                        if events.send(event).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                },
                message = control.recv() => match message {
                    Some(message) => self.controls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(message),
                    None => break,
                },
            }
        }
    }
}
