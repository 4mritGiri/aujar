//! Enter on the launcher's note and vault results (see `support::keep`).

use super::{
    launcher_view::LauncherView,
    secrets::{Part, Then},
};
use crate::{
    bridge::UiMessage,
    color_picker::send_to_ui,
    notebook::Target,
    support::{keep, text::first_chars, time::now_secs, vault_session},
};
use aujar_ipc::SearchHit;
use aujar_vault::notes::{Note, Notes};
use gpui::{ClipboardItem, Context, Window};

impl LauncherView {
    /// The query as one about notes or the vault (not inside a folder or a scope, where it
    /// filters what is listed).
    pub(super) fn keep_query<'a>(&self, query: &'a str) -> Option<keep::Query<'a>> {
        if self.folder.is_some() || self.scope.is_some() {
            return None;
        }

        keep::query(query, &self.settings.plugins)
    }

    /// Enter (or Ctrl+C) on a `keep:` or `vault:` result.
    pub(super) fn keep_enter(
        &mut self,
        hit: &SearchHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut parts = hit.id.splitn(3, ':');
        let what = (parts.next(), parts.next());
        let id = parts.next().unwrap_or_default();
        let done = match what {
            (Some("keep"), Some("new")) => {
                self.save_new_note(hit.detail.as_deref().unwrap_or_default(), cx);
                return;
            }
            (Some("keep"), Some("note")) => {
                send_to_ui(UiMessage::Notebook(Target::Note(id.to_owned())));
                Ok(())
            }
            (Some("keep"), Some("open")) => {
                send_to_ui(UiMessage::Notebook(Target::Notes));
                Ok(())
            }
            (Some("vault"), Some("open")) => {
                send_to_ui(UiMessage::Notebook(Target::Vault));
                Ok(())
            }
            (Some("vault"), Some("show")) => {
                send_to_ui(UiMessage::Notebook(Target::VaultItem(id.to_owned())));
                Ok(())
            }
            (Some("vault"), Some("lock")) => {
                vault_session::lock();
                self.request_search();
                self.notice = Some("The vault is locked".to_owned());
                cx.notify();
                return;
            }
            (Some("vault"), Some("generate")) => {
                self.copy_new_password(true, window, cx);
                return;
            }
            (Some("vault"), Some("unlock")) => {
                self.with_secret(Then::List, window, cx);
                return;
            }
            (Some("vault"), Some("reveal")) => {
                self.with_secret(Then::Show(id.to_owned()), window, cx);
                return;
            }
            (Some("vault"), Some(what @ ("password" | "code" | "number"))) => {
                let part = match what {
                    "code" => Part::Code,
                    "number" => Part::Number,
                    _ => Part::Password,
                };

                self.with_secret(
                    Then::Copy {
                        id: id.to_owned(),
                        part,
                        close: true,
                    },
                    window,
                    cx,
                );
                return;
            }
            (Some("vault"), Some(what)) => {
                let item = vault_session::read(|vault| vault.get(id).cloned()).flatten();

                match (item, what) {
                    (Some(item), "user") => {
                        vault_session::touch();
                        cx.write_to_clipboard(ClipboardItem::new_string(item.username.clone()));
                        Ok(())
                    }
                    (Some(item), "web") => {
                        if let Some(address) = item.web_address() {
                            cx.open_url(&address);
                        }

                        Ok(())
                    }
                    _ => Err("The vault locked itself; unlock it again".to_owned()),
                }
            }
            _ => Ok(()),
        };

        match done {
            Ok(()) => self.close(window, cx),
            Err(error) => {
                self.status = Some(error);
                cx.notify();
            }
        }
    }

    fn save_new_note(&mut self, text: &str, cx: &mut Context<Self>) {
        let saved = Notes::open(&aujar_vault::notes_path())
            .and_then(|mut notes| notes.add(Note::from_text(text), now_secs()));

        match saved {
            Ok(_) => {
                self.set_query("notes ", cx);
                self.notice = Some(format!("Saved \u{201c}{}\u{201d}", first_chars(text, 40)));
            }
            Err(error) => self.status = Some(format!("The note was not saved: {error}")),
        }

        cx.notify();
    }
}
