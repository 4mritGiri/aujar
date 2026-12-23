//! Keyboard handling for the launcher's search mode.

use super::launcher_view::LauncherView;
use gpui::{ClipboardItem, Context, KeyDownEvent, Window};

impl LauncherView {
    pub fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The launcher handles every key itself. Without this, GPUI would also hand the key's
        // character to the input handler (`ime.rs`): typed twice, Enter and Tab as text, and
        // letters typed while the actions menu is open.
        cx.stop_propagation();

        // The master password is asked: the keys are for its field.
        if self.on_question_key(event.keystroke.key.as_str(), window, cx) {
            return;
        }

        // Already fading out: ignore what is typed in the meantime.
        if self.closing {
            return;
        }

        // Settings mode routes its own keys; the rest edit the search field (the filter).
        if self.settings_key_down(event, cx) {
            return;
        }

        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        let key = keystroke.key.as_str();
        let (ctrl, shift, alt) = (modifiers.control, modifiers.shift, modifiers.alt);

        if self.menu.is_some() {
            self.on_menu_key(key, window, cx);
            return;
        }

        // Rename (F2): the field holds the new name; Enter renames, Esc cancels.
        if self.renaming.is_some() {
            self.on_rename_key(event, cx);
            return;
        }

        // The red "Delete …?" bar: Enter deletes, Esc keeps; any other key cancels it.
        if self.on_delete_key(key, cx) {
            return;
        }

        // "Allow Clipboard History?": Enter allows, Esc is Not Now.
        if !ctrl && !alt && !shift && self.on_consent_key(key, cx) {
            return;
        }

        // The clipboard view's marked rows: Shift+Up/Down marks more, Delete removes them
        // (after asking), Esc unmarks them first.
        if !self.clip_marks.is_empty() || (shift && self.clip_filter().is_some()) {
            match key {
                "escape" if !ctrl && !alt && self.clear_clip_marks(cx) => return,
                "delete" if !ctrl && !alt && !self.clip_marks.is_empty() => {
                    self.ask_remove_marked(cx);
                    return;
                }
                "up" | "down" if shift && !ctrl && !alt && self.clip_filter().is_some() => {
                    self.extend_clip_marks(if key == "up" { -1 } else { 1 }, cx);
                    return;
                }
                _ => {}
            }
        }

        // A news detail screen: Esc, or Backspace in an empty field, goes back to the card.
        if self.news_detail.is_some()
            && !ctrl
            && !alt
            && (key == "escape" || (key == "backspace" && self.query.is_empty()))
            && self.close_news(cx)
        {
            return;
        }

        // Ctrl+F: find in the preview's text (a PDF's or picture's too).
        if ctrl && !alt && key == "f" && self.open_find(window, cx) {
            return;
        }

        // The keyboard route to the right-click menu.
        if key == "menu" || (key == "f10" && shift) {
            self.open_menu(self.selected, None, cx);
            return;
        }

        // A file manager's keys on a file or folder: Ctrl+. (terminal), F2, Ctrl+X/C/V, Ctrl+D,
        // Ctrl+Shift+N, Alt+Enter, Shift+Delete.
        if self.on_file_key(key, (ctrl, shift, alt), window, cx) {
            return;
        }

        // Backspace on an empty field turns a keyword token back into its word.
        if self.keyword.is_some()
            && self.query.is_empty()
            && !ctrl
            && !alt
            && key == "backspace"
            && self.drop_keyword(cx)
        {
            return;
        }

        // Delete on a file or folder, with nothing after the caret to delete: Move to Trash
        // (the red bar asks first), as in a file manager.
        if key == "delete"
            && !ctrl
            && !alt
            && !shift
            && !self.has_selection()
            && self.cursor >= self.query.len()
            && let Some(hit) = self.results.get(self.selected).cloned()
            && self.ask_trash(&hit, cx)
        {
            return;
        }

        // Folders: Alt+Up goes up a level, Alt+Down into the selected folder (a file manager's
        // keys; Backspace in the empty field goes up too).
        if alt && !ctrl && !shift && matches!(key, "up" | "down") {
            if key == "up" && self.folder_up(cx) {
                return;
            }

            if key == "down"
                && let Some(hit) = self.results.get(self.selected).cloned()
                && self.open_folder_hit(&hit, cx)
            {
                return;
            }
        }

        // Backspace on an empty field takes the scope off (Spotlight's behaviour). With text in
        // the field, typing and deleting edit the text and search inside the scope.
        if self.scope.is_some()
            && self.query.is_empty()
            && !ctrl
            && !alt
            && matches!(key, "backspace" | "delete")
        {
            if !self.remove_token(cx) {
                self.clear_scope(cx);
            }

            return;
        }

        // The Applications grid: arrows move across and down the tiles.
        if self.grid_active() && !ctrl && !alt && !shift {
            match key {
                "left" => return self.move_grid_selection(-1, cx),
                "right" => return self.move_grid_selection(1, cx),
                "up" | "down" => return self.move_grid_row(key == "down", cx),
                _ => {}
            }
        }

        // Alt+1..9 launches that row directly (Spotlight's Cmd+1..9).
        if alt && !ctrl {
            if let Some(number) = key.parse::<usize>().ok().filter(|n| (1..=9).contains(n)) {
                if number <= self.results.len() {
                    self.selected = number - 1;
                    self.launch_selected(false, window, cx);
                }
                return;
            }
        }

        // Alt+Left/Right switch the chips under the bar (All, Applications, Files, ...).
        if alt && !ctrl && matches!(key, "left" | "right") {
            let delta = if key == "left" { -1 } else { 1 };

            if self.cycle_chip(delta, cx) {
                return;
            }
        }

        // Caret movement and deletion. Shift extends the selection, Ctrl works on words, and
        // the two combine (Ctrl+Shift+Left selects the previous word).
        match key {
            "left" => {
                let target = if ctrl {
                    self.word_left(self.cursor)
                } else if !shift && self.has_selection() {
                    self.selection().0
                } else {
                    self.prev_boundary(self.cursor)
                };

                self.move_cursor(target, shift, cx);
                return;
            }
            "right" => {
                let target = if ctrl {
                    self.word_right(self.cursor)
                } else if !shift && self.has_selection() {
                    self.selection().1
                } else {
                    self.next_boundary(self.cursor)
                };

                self.move_cursor(target, shift, cx);
                return;
            }
            "home" => {
                self.move_cursor(0, shift, cx);
                return;
            }
            "end" => {
                self.move_cursor(self.query.len(), shift, cx);
                return;
            }
            "backspace" => {
                if self.has_selection() {
                    let (start, end) = self.selection();
                    self.delete_range(start, end);
                } else if ctrl {
                    let start = self.word_left(self.cursor);
                    self.delete_range(start, self.cursor);
                } else if self.cursor > 0 {
                    let start = self.prev_boundary(self.cursor);
                    self.delete_range(start, self.cursor);
                } else {
                    return;
                }

                self.edited(cx);
                return;
            }
            "delete" => {
                if self.has_selection() {
                    let (start, end) = self.selection();
                    self.delete_range(start, end);
                } else if ctrl {
                    let end = self.word_right(self.cursor);
                    self.delete_range(self.cursor, end);
                } else if self.cursor < self.query.len() {
                    let end = self.next_boundary(self.cursor);
                    self.delete_range(self.cursor, end);
                } else {
                    return;
                }

                self.edited(cx);
                return;
            }
            _ => {}
        }

        if ctrl && !alt && !shift && self.on_new_password_key(key, window, cx) {
            return;
        }

        // Ctrl chords (with or without Shift: Ctrl+Shift+C/V behave like Ctrl+C/V).
        if ctrl {
            match key {
                "n" | "j" => self.move_selection(1, cx),
                "p" => self.move_selection(-1, cx),
                "k" => self.open_menu(self.selected, None, cx),
                "l" => self.look_up(cx),
                "enter" => self.launch_selected(true, window, cx),
                "a" => {
                    self.anchor = 0;
                    self.cursor = self.query.len();
                    cx.notify();
                }
                "e" => self.move_cursor(self.query.len(), shift, cx),
                "c" => {
                    if self.has_selection() {
                        // Copy the selected text and keep the launcher open.
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.selected_text().to_owned(),
                        ));
                    } else if let Some(hit) = self
                        .results
                        .get(self.selected)
                        .filter(|hit| hit.kind == "secret")
                        .cloned()
                    {
                        // Copied as a secret, or whatever else the row does.
                        self.keep_enter(&hit, window, cx);
                    } else if let Some(hit) = self.results.get(self.selected) {
                        cx.write_to_clipboard(self.clipboard_item_for(hit));
                        self.close(window, cx);
                    }
                }
                "x" => {
                    if self.has_selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.selected_text().to_owned(),
                        ));

                        let (start, end) = self.selection();
                        self.delete_range(start, end);
                        self.edited(cx);
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line: String = text
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .filter(|c| !c.is_control())
                            .collect();

                        self.replace_selection(&line);
                        self.edited(cx);
                    }
                }
                "z" if shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" => self.redo(cx),
                "u" => {
                    // Clear the whole query (readline's kill-line).
                    if !self.query.is_empty() {
                        self.delete_range(0, self.query.len());
                        self.edited(cx);
                    }
                }
                "w" => {
                    let start = self.word_left(self.cursor);
                    self.delete_range(start, self.cursor);
                    self.edited(cx);
                }
                "b" => self.open_web_search(window, cx),
                "/" => {
                    self.more = false;
                    self.tips = !self.tips;
                    cx.notify();
                }
                "," => self.toggle_settings(window, cx),
                _ => {}
            }
            return;
        }

        // F1: help, like everywhere else.
        if key == "f1" {
            self.more = false;
            self.tips = !self.tips;
            cx.notify();
            return;
        }

        match key {
            "escape" => {
                // Esc closes the "..." menu, then the tips; then it clears the query (like
                // Spotlight), and last it closes the launcher.
                if self.more || self.tips {
                    self.more = false;
                    self.tips = false;
                    cx.notify();
                    return;
                }

                if self.query.is_empty() {
                    self.close(window, cx);
                } else {
                    self.delete_range(0, self.query.len());
                    self.edited(cx);
                }
                return;
            }
            "enter" => {
                // Shift+Enter: a folder in the file manager rather than in here.
                let external = self
                    .results
                    .get(self.selected)
                    .filter(|hit| {
                        shift
                            && (super::folders::file_path(hit).is_some()
                                || crate::support::network::address_of(hit).is_some())
                    })
                    .cloned();

                match external {
                    Some(hit) => self.open_externally(&hit, window, cx),
                    None => self.launch_selected(false, window, cx),
                }
                return;
            }
            "down" => {
                self.move_selection(1, cx);
                return;
            }
            "up" => {
                self.move_selection(-1, cx);
                return;
            }
            "tab" => {
                self.move_selection(if shift { -1 } else { 1 }, cx);
                return;
            }
            // Long previews (news, a sector list) scroll from the keyboard too.
            "pagedown" => {
                self.scroll_preview(240.0, cx);
                return;
            }
            "pageup" => {
                self.scroll_preview(-240.0, cx);
                return;
            }
            _ => {}
        }

        // Other chords (Super, ...) are not text.
        if alt || modifiers.platform {
            return;
        }

        if let Some(text) = keystroke
            .key_char
            .as_ref()
            .filter(|text| !text.chars().any(char::is_control))
        {
            self.replace_selection(text);
            self.edited(cx);
        }
    }
}
