//! `Ctrl+Alt+O`: open the web link copied on one machine in the browser of another.
//!
//! Working on this machine: the link on its clipboard is sent to the machine last controlled
//! (or the first connected one), which opens it, and the keyboard and mouse follow it there.
//! Controlling another machine: that machine is asked for the link on *its* clipboard and
//! sends it back; it opens here and control comes home.
//!
//! Only `http` and `https` links are sent or opened, checked on both ends, and a machine can
//! refuse to open links from others (`open_links`).

use super::Actor;
use crate::{
    audit::AuditEvent,
    backend::ClipboardContent,
    error::{Error, Result},
    layout::MachineName,
    links,
    protocol::Message,
    router::Focus,
};

impl Actor {
    pub(super) async fn open_link_elsewhere(&mut self) -> Result<String> {
        if let Focus::Remote(machine) = self.router.focus().clone() {
            if !self.send(&machine, Message::SendCopiedLink) {
                return Err(Error::NotConnected(machine.to_string()));
            }

            return Ok(format!("asked {machine} for the link it has copied"));
        }

        let link = self
            .copied_link()
            .await
            .ok_or_else(|| Error::Other("no web link (http or https) is copied".into()))?;
        let target = self
            .link_target()
            .ok_or_else(|| Error::Other("no other machine is connected".into()))?;

        if !self.send(&target, Message::OpenLink { url: link.clone() }) {
            return Err(Error::NotConnected(target.to_string()));
        }

        let host = links::host(&link);

        Ok(match self.switch_to(Some(target.clone())).await {
            Ok(_) => format!("opening {host} on {target}"),
            Err(error) => format!("opening {host} on {target} (control stays here: {error})"),
        })
    }

    /// The web link on this machine's clipboard, read fresh.
    async fn copied_link(&mut self) -> Option<String> {
        let fresh = match self.clipboard.clone() {
            Some(clipboard) => clipboard.read().await.ok().flatten(),
            None => None,
        };

        match fresh.or_else(|| self.local_clip.clone()) {
            Some(ClipboardContent::Text(text)) => links::web_link(&text),
            _ => None,
        }
    }

    /// Where a link from here goes: the machine last controlled, else the first connected.
    fn link_target(&self) -> Option<MachineName> {
        self.last_remote
            .as_ref()
            .filter(|machine| self.peers.contains_key(*machine))
            .or_else(|| self.peers.keys().next())
            .cloned()
    }

    /// The controller pressed `Ctrl+Alt+O`: send back the link copied here.
    pub(super) async fn on_send_copied_link(&mut self, from: MachineName) {
        if self.controlled_by.as_ref() != Some(&from) {
            return;
        }

        match self.copied_link().await {
            Some(url) => {
                self.send(&from, Message::OpenLink { url });
            }
            None => self.log(format!(
                "{from} asked for the copied link; no web link (http or https) is copied here"
            )),
        }
    }

    pub(super) async fn on_open_link(&mut self, from: MachineName, url: String) {
        let Some(link) = links::web_link(&url) else {
            self.log(format!(
                "{from} sent something to open that is not a web link; ignored"
            ));
            return;
        };
        let host = links::host(&link);
        let allowed = self.cfg.open_links;

        self.audit(AuditEvent::LinkOpened {
            peer: from.to_string(),
            host: host.clone(),
            allowed,
        });

        if !allowed {
            self.log(format!(
                "{from} sent a link to open ({host}); refused by settings"
            ));
            return;
        }

        match self.desktop.open_link(&link) {
            Ok(()) => self.log(format!("opened a link from {from} ({host})")),
            Err(error) => self.log(format!(
                "cannot open the link from {from}: {}",
                error.reason()
            )),
        }

        // We are controlling the machine that sent it (it answered our Ctrl+Alt+O): come
        // back here, where the page is.
        if self.router.focus() == &Focus::Remote(from.clone())
            && let Err(error) = self.switch_to(None).await
        {
            self.log(format!("cannot bring control back: {error}"));
        }
    }
}
