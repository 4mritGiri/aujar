//! Settings › Vault & Privacy: browsers that fill in passwords. Setting up is `aujar browser
//! install`; a browser that wants in asks here, once.

use super::{Confirm, Notebook};
use crate::support::{time::now_secs, vault_session};
use aujar_vault::{
    Secret,
    browser::{Browser, Browsers, clean_name, code_of},
    browsers_path, data_dir,
};
use gpui::{AnyElement, Context, IntoElement, StatefulInteractiveElement, Styled, Window, div, px};
use std::path::PathBuf;

/// Where `aujar browser install` puts the extension.
fn extension() -> PathBuf {
    data_dir().join("browser-extension")
}

/// The title and the text of the question whether a browser may use the vault.
pub(super) fn let_in_question(name: &str, token: &Secret) -> (String, String) {
    (
        format!("Code {}", code_of(token)),
        format!(
            "\u{201c}{}\u{201d} wants to fill in from your vault. Allow it only if you just \
             chose Connect in that browser and it shows this same code. While the vault is \
             unlocked it gets the passwords, cards and addresses you choose there.",
            clean_name(name)
        ),
    )
}

impl Notebook {
    /// A browser wants in. An open question is not replaced under someone's pointer.
    pub(super) fn browser_asks(
        &mut self,
        name: String,
        token: Secret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirm.is_none() {
            self.ask(Confirm::LetIn(name, token), window, cx);
        }
    }

    pub(super) fn let_in(&mut self, name: &str, token: &Secret) {
        let path = browsers_path();
        let done = Browsers::open(&path)
            .and_then(|mut browsers| browsers.let_in(name, token, now_secs(), &path));

        match done {
            Ok(()) if vault_session::exists() => {
                self.say(format!("{} is connected", clean_name(name)));
            }
            Ok(()) => self.say("Connected. Set up the vault to use it"),
            Err(error) => self.fail(format!("Not connected: {error}")),
        }
    }

    pub(super) fn forget_browser(&mut self, browser: &Browser) {
        let path = browsers_path();
        let done = Browsers::open(&path).and_then(|mut browsers| browsers.remove(browser, &path));

        match done {
            Ok(()) => self.say(format!("{} is not let in any more", browser.name)),
            Err(error) => self.fail(format!("Not removed: {error}")),
        }
    }

    fn set_up_browsers(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = crate::bridge::aujar_cli() else {
            self.fail("The `aujar` command is missing beside the Aujar app; reinstall Aujar");
            return;
        };

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    std::process::Command::new(cli)
                        .args(["browser", "install"])
                        .stdin(std::process::Stdio::null())
                        .output()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(output) if output.status.success() => {
                        let said = String::from_utf8_lossy(&output.stdout);

                        this.say(said.lines().next().unwrap_or("Ready").to_owned());
                    }
                    Ok(output) => this.fail(
                        String::from_utf8_lossy(&output.stderr)
                            .lines()
                            .next()
                            .unwrap_or("It did not work")
                            .to_owned(),
                    ),
                    Err(error) => this.fail(format!("Could not run aujar: {error}")),
                }

                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn browser_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ready = extension().join("manifest.json").is_file();
        let mut rows = vec![self.pref_button(
            (
                "Fill in passwords in browsers",
                if ready {
                    "Ready. Add the extension to the browser as below"
                } else {
                    "Firefox, Chrome, Chromium, Brave, Edge and Vivaldi"
                },
            ),
            if ready { "Repair" } else { "Set Up" },
            |this, _, cx| this.set_up_browsers(cx),
            cx,
        )];

        if ready {
            rows.push(self.pref_button(
                ("The extension", extension().display().to_string()),
                "Open Folder",
                |_, _, _| crate::support::files::open_path(&data_dir()),
                cx,
            ));
        }

        match Browsers::open(&browsers_path()) {
            Ok(browsers) => rows.extend(browsers.all().iter().enumerate().map(|(at, browser)| {
                let gone = browser.clone();
                let button = self
                    .button(format!("browser-{at}"), "Remove\u{2026}", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.ask(Confirm::ForgetBrowser(gone.clone()), window, cx);
                    }));

                self.pref(
                    browser.name.clone(),
                    format!("Let in {}", super::when::text(browser.since, now_secs())),
                    button,
                )
            })),
            Err(error) => rows.push(self.pref(
                "The list of browsers cannot be read",
                error.to_string(),
                div(),
            )),
        }

        let mut groups = vec![self.pref_group("Browsers", rows)];

        if ready {
            groups.push(
                self.dim(
                    "Chrome, Chromium, Brave, Edge, Vivaldi: open chrome://extensions, turn on \
                     Developer mode, choose \u{201c}Load unpacked\u{201d} and the folder \
                     browser-extension. Firefox: open about:debugging, This Firefox, \u{201c}Load \
                     Temporary Add-on\u{201d} and choose aujar-passwords.xpi there, as opening the file itself is refused; it stays until Firefox is \
                     closed, as Firefox keeps only add-ons signed by Mozilla. Then click its button \
                     in the browser and choose Connect.",
                )
                .text_size(px(13.))
                .line_height(px(19.))
                .into_any_element(),
            );
        }

        groups
    }
}
