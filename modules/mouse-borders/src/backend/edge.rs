//! Screen edges reported by the desktop itself.

use async_trait::async_trait;

/// The pointer ran into a screen edge that leads to another machine.
///
/// Desktops that cannot tell where the pointer is (Wayland) report this themselves. The desktop
/// holds all input until the capture it started is given back, so the watcher gives it back
/// before the engine hears about the hit: a hit is never kept waiting on the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeHit {
    pub edge: crate::layout::Edge,
    /// How far along the edge the pointer was: `0.0` at the top or left end, `1.0` at the
    /// bottom or right end.
    pub along: f64,
}

/// What an [`EdgeWatcher`] tells the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum EdgeEvent {
    /// Watching works: the pointer running into a watched edge is now reported.
    Ready,
    /// It does not work here (the reason is for the user).
    Unavailable(String),
    /// Something worth a line in the log.
    Note(String),
    Hit(EdgeHit),
}

/// What the engine tells an [`EdgeWatcher`].
#[derive(Debug, Clone, PartialEq)]
pub enum EdgeControl {
    /// These are the edges that lead to a connected machine: report only those.
    Watch(Vec<crate::layout::Edge>),
    /// Watching was unavailable (the desktop said no, or the question was dismissed): ask
    /// again. Sent when the user asks to reconnect.
    Retry,
}

/// Tells the engine when the pointer runs into a screen edge, for desktops where the engine
/// cannot read the pointer position itself.
#[async_trait]
pub trait EdgeWatcher: Send {
    /// Watch until `events` is closed. `control` carries the edges to watch and the hits that
    /// have been dealt with.
    async fn run(
        self: Box<Self>,
        events: tokio::sync::mpsc::Sender<EdgeEvent>,
        control: tokio::sync::mpsc::UnboundedReceiver<EdgeControl>,
    );
}
