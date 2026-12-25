//! Payment cards and addresses in the vault: their lines on the page, and in the form.

use super::{Notebook, passwords::ItemForm};
use crate::{support::vault_session, text_area::TextArea, theme::MONO};
use aujar_vault::{Address, Card, Item, Secret};
use gpui::{AnyElement, App, ClipboardItem, Context, Entity, div, prelude::*};

/// One field of the form.
pub(super) struct Line {
    pub label: &'static str,
    pub hint: &'static str,
    pub text: Secret,
    /// Shown only when asked for.
    pub secret: bool,
}

/// The fields a card or an address has beside its name, private text and tags.
pub(super) fn lines(item: &Item) -> Vec<Line> {
    let line = |label, hint, text: &str, secret| Line {
        label,
        hint,
        text: Secret::new(text),
        secret,
    };

    if let Some(card) = &item.card {
        return vec![
            line("Card number", "", card.number.reveal(), true),
            line("Valid until", "MM/YY", &card.until, false),
            line(
                "Security code",
                "The 3 or 4 digits on the back",
                card.code.reveal(),
                true,
            ),
            line("Name on the card", "", &card.holder, false),
        ];
    }

    item.address
        .iter()
        .flat_map(|address| Address::LABELS.into_iter().zip(address.fields()))
        .map(|(label, text)| line(label, "", text, false))
        .collect()
}

/// What is wrong with what was typed.
pub(super) fn check(item: &Item) -> Result<(), &'static str> {
    if let Some(card) = &item.card {
        if card.number.is_empty() {
            return Err("Type the number of the card");
        }

        if !card.is_valid() {
            return Err("That is no card number: a digit is wrong or missing");
        }

        if !card.until.is_empty() && card.ends().is_none() {
            return Err("Type the end as month and year: 08/29");
        }

        let code = card.code.reveal();

        if !code.is_empty() && !(3..=4).contains(&code.len())
            || !code.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("The security code has 3 or 4 digits");
        }
    }

    if item.address.as_ref().is_some_and(Address::is_empty) {
        return Err("Fill in at least one line of the address");
    }

    Ok(())
}

impl ItemForm {
    fn line(&self, index: usize, cx: &App) -> String {
        self.lines
            .get(index)
            .map(|line| line.read(cx).text().trim().to_owned())
            .unwrap_or_default()
    }

    /// The card typed in, its fields in the order of [`lines`].
    pub(super) fn card(&self, cx: &App) -> Card {
        Card {
            number: Secret::new(self.line(0, cx)),
            until: self.line(1, cx),
            code: Secret::new(self.line(2, cx)),
            holder: self.line(3, cx),
        }
    }

    pub(super) fn address(&self, cx: &App) -> Address {
        Address::from_fields(std::array::from_fn(|index| self.line(index, cx)))
    }

    /// The fields that are hidden until they are asked for.
    pub(super) fn secret_lines(&self) -> impl Iterator<Item = &Entity<TextArea>> {
        lines(&self.old)
            .into_iter()
            .zip(&self.lines)
            .filter(|(line, _)| line.secret)
            .map(|(_, area)| area)
    }
}

impl Notebook {
    /// The rows of a card or an address. `active`: the window is the one in use.
    pub(super) fn wallet_rows(
        &self,
        item: &Item,
        shown: bool,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();

        if let Some(card) = &item.card {
            let eye = if shown {
                "icons/eye-off.svg"
            } else {
                "icons/eye.svg"
            };
            let eye = self
                .icon_button("reveal", eye, "Show or hide", shown)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.vault.revealed = !this.vault.revealed;
                    cx.notify();
                }))
                .into_any_element();
            let hidden = |text: String, dots: usize| {
                div()
                    .font_family(MONO)
                    .child(if shown { text } else { "\u{2022}".repeat(dots) })
            };
            let copy = |id: &'static str, secret: Secret, cx: &mut Context<Self>| {
                self.icon_button(id, "icons/copy.svg", "Copy", false)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_secret(&secret, cx)))
                    .into_any_element()
            };

            rows.push(
                self.value_row(
                    "Card number",
                    hidden(card.grouped(), 16),
                    vec![eye, copy("copy-number", card.digits(), cx)],
                    true,
                )
                .into_any_element(),
            );

            if !card.until.is_empty() {
                rows.push(
                    self.value_row("Valid until", card.until.clone(), Vec::new(), false)
                        .into_any_element(),
                );
            }

            if !card.code.is_empty() {
                rows.push(
                    self.value_row(
                        "Security code",
                        hidden(card.code.reveal().to_owned(), 3),
                        vec![copy("copy-card-code", card.code.clone(), cx)],
                        false,
                    )
                    .into_any_element(),
                );
            }

            if !card.holder.is_empty() {
                let copy = self.copy_line("copy-holder", "Name on the card", &card.holder, cx);

                rows.push(
                    self.value_row("Name on the card", card.holder.clone(), vec![copy], false)
                        .into_any_element(),
                );
            }
        }

        if let Some(address) = &item.address {
            for (label, text) in Address::LABELS.into_iter().zip(address.fields()) {
                if text.is_empty() {
                    continue;
                }

                let copy = self.copy_line(label, label, text, cx);
                let text = if active {
                    text.to_owned()
                } else {
                    "\u{2022}".repeat(12)
                };

                rows.push(
                    self.value_row(label, text, vec![copy], rows.is_empty())
                        .into_any_element(),
                );
            }
        }

        rows
    }

    /// Copies something that is no secret.
    fn copy_line(
        &self,
        id: &'static str,
        what: &'static str,
        text: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = text.to_owned();

        self.icon_button(id, "icons/copy.svg", "Copy", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                vault_session::touch();
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                this.say(format!("{what} copied"));
                cx.notify();
            }))
            .into_any_element()
    }

    /// The form's fields for a card or an address.
    pub(super) fn line_editors(&self, form: &ItemForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        lines(&form.old)
            .into_iter()
            .zip(&form.lines)
            .enumerate()
            .map(|(index, (line, area))| {
                // One button shows and hides them all.
                let eye = (line.secret && index == 0).then(|| {
                    let icon = if form.revealed {
                        "icons/eye-off.svg"
                    } else {
                        "icons/eye.svg"
                    };

                    self.icon_button("form-reveal", icon, "Show or hide", form.revealed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(form) = this.vault.form.as_mut() {
                                form.revealed = !form.revealed;

                                for area in form.secret_lines() {
                                    area.update(cx, |area, cx| {
                                        area.set_masked(!form.revealed, cx);
                                    });
                                }
                            }

                            cx.notify();
                        }))
                });

                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_shrink_0()
                    .child(self.dim(line.label))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.boxed(area.clone()))
                            .children(eye),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_vault::Kind;

    fn card(number: &str, until: &str, code: &str) -> Item {
        Item {
            kind: Kind::Card,
            card: Some(Card {
                number: Secret::new(number),
                until: until.to_owned(),
                code: Secret::new(code),
                ..Card::default()
            }),
            ..Item::default()
        }
    }

    #[test]
    fn a_mistyped_card_is_not_kept() {
        for (item, fine) in [
            (card("4242 4242 4242 4242", "08/29", "123"), true),
            (card("4242424242424242", "", ""), true),
            (card("4242 4242 4242 4241", "08/29", "123"), false),
            (card("", "08/29", "123"), false),
            (card("4242424242424242", "soon", ""), false),
            (card("4242424242424242", "08/29", "12"), false),
            (card("4242424242424242", "08/29", "abc"), false),
        ] {
            assert_eq!(check(&item).is_ok(), fine, "{item:?}");
        }
    }

    #[test]
    fn each_kind_has_its_lines() {
        let address = Item {
            kind: Kind::Address,
            address: Some(Address {
                city: "Pokhara".to_owned(),
                ..Address::default()
            }),
            ..Item::default()
        };

        assert_eq!(lines(&card("4242", "", "")).len(), 4);
        assert_eq!(lines(&address).len(), Address::LABELS.len());
        assert!(check(&address).is_ok());
        assert!(lines(&Item::default()).is_empty());
    }
}

// endregion: --- Tests
