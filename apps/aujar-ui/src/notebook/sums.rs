//! Sums in a note: what `aujar-math` works out is handed to the fields, and the menu that says
//! how answers are given.

use super::{
    Notebook,
    cards::Popup,
    notes::{Data, NoteForm},
};
use crate::text_area::{Ghost, GhostLook, Sums, TextArea, TextAreaEvent, Tint};
use aujar_config::{MathResults, Notes as Choices};
use aujar_math::{Answer, Cell, Line, Options, Row, Sheet, rows_of, table};
use aujar_vault::notes::blocks::Kind;
use gpui::{AnyElement, App, Context, Entity, EntityId, div, prelude::*, px, rgb};
use std::{collections::HashMap, ops::Range, time::Duration};

/// A note with more lines waits for a pause in the typing.
const MANY: usize = 500;
const PAUSE: Duration = Duration::from_millis(120);

/// Where a row of the sheet is.
#[derive(Clone)]
enum Spot {
    Nowhere,
    /// In this field, from this byte on.
    Line(Entity<TextArea>, usize),
    /// In this text on a board, from this byte on, with the line.
    Board(String, usize, String),
    /// A table's cells.
    Table(Vec<Vec<Entity<TextArea>>>),
}

/// The sums of the open note.
#[derive(Default)]
pub(super) struct Worked {
    sheet: Sheet,
    spots: Vec<Spot>,
    /// Counts the edits of a long note.
    round: u64,
}

/// The lines of `words`, and where each starts.
fn lines_of(words: &str) -> impl Iterator<Item = (Row, usize)> + '_ {
    let mut start = 0;

    words.split('\n').map(move |line| {
        let row = if line.trim().is_empty() {
            Row::Break
        } else {
            Row::Words(line.to_owned())
        };
        let at = start;

        start += line.len() + 1;
        (row, at)
    })
}

/// The fields of a note that can have sums.
fn fields(form: &NoteForm) -> Vec<Entity<TextArea>> {
    match (&form.doc, &form.data) {
        (Some(doc), _) => doc.fields().cloned().collect(),
        (None, Some(Data::Board(board))) => board.typing_field().cloned().into_iter().collect(),
        _ => vec![form.text.clone()],
    }
}

/// The rows of a board: its texts, each apart from the next.
fn board_rows(board: &super::board::BoardUi, cx: &App) -> (Vec<Row>, Vec<Spot>) {
    let mut rows = Vec::new();
    let mut spots = Vec::new();

    for piece in board.pieces(cx) {
        for (row, start) in lines_of(&piece.words) {
            spots.push(match (&piece.field, &row) {
                (Some(field), _) => Spot::Line(field.clone(), start),
                (None, Row::Words(line)) => Spot::Board(piece.id.clone(), start, line.clone()),
                _ => Spot::Nowhere,
            });
            rows.push(row);
        }

        rows.push(Row::Break);
        spots.push(Spot::Nowhere);
    }

    (rows, spots)
}

/// A note's rows, and where each is.
fn rows(form: &NoteForm, cx: &App) -> (Vec<Row>, Vec<Spot>) {
    if let Some(Data::Board(board)) = &form.data {
        return board_rows(board, cx);
    }

    let Some(doc) = &form.doc else {
        let mut start = 0;
        let text = form.text.read(cx).text();
        let spots = text
            .split('\n')
            .map(|line| {
                let spot = Spot::Line(form.text.clone(), start);

                start += line.len() + 1;
                spot
            })
            .collect();

        return (rows_of(text), spots);
    };
    let mut rows = Vec::new();
    let mut spots = Vec::new();

    for piece in &doc.pieces {
        let words = match &piece.kind {
            Kind::Table => {
                let cells = piece
                    .cells
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|cell| cell.read(cx).text().to_owned())
                            .collect()
                    })
                    .collect();

                rows.push(Row::Table(cells, !piece.shape.no_header));
                spots.push(Spot::Table(piece.cells.clone()));
                continue;
            }
            Kind::Heading(_) | Kind::Rule | Kind::Code(_) | Kind::Math | Kind::File { .. } => None,
            _ => Some(piece.area.read(cx).text()),
        };
        let Some(words) = words else {
            rows.push(Row::Break);
            spots.push(Spot::Nowhere);
            continue;
        };

        for (row, start) in lines_of(words) {
            rows.push(row);
            spots.push(Spot::Line(piece.area.clone(), start));
        }
    }

    (rows, spots)
}

/// What is shown at the sums of `line`, which starts at the byte `start` of its field.
fn ghosts(line: &str, answers: &[Answer], start: usize) -> Vec<Ghost> {
    let ghost = |at: usize, text: String, look, tip, commits| Ghost {
        at: start + at,
        stands: false,
        text,
        look,
        tip,
        commits,
    };

    answers
        .iter()
        .filter_map(|answer| {
            let rest = line.get(answer.at..)?;
            // Behind the space that was typed already, when nothing else comes.
            let (at, gap) = if rest.trim().is_empty() && !rest.is_empty() {
                (line.len(), "")
            } else {
                (answer.at, " ")
            };

            match (&answer.value, &answer.written) {
                (Ok(_), Some(_)) if answer.agrees => None,
                (Ok(_), Some(written)) => Some(ghost(
                    written.end,
                    format!(" \u{2192} {}", answer.shown),
                    GhostLook::Stale,
                    Some("Tab puts the new answer here".to_owned()),
                    Some((
                        start + written.start..start + written.end,
                        answer.shown.clone(),
                    )),
                )),
                (Ok(_), None) => {
                    let text = format!("{gap}{}", answer.shown);
                    let commits = (!answer.lone).then(|| (start + at..start + at, text.clone()));

                    Some(ghost(at, text, GhostLook::Answer, None, commits))
                }
                (Err(why), written) => Some(ghost(
                    written.as_ref().map_or(at, |written| written.end),
                    if written.is_some() {
                        " ?".to_owned()
                    } else {
                        format!("{gap}?")
                    },
                    GhostLook::Trouble,
                    Some(why.to_string()),
                    None,
                )),
            }
        })
        .collect()
}

/// The names and units of `line`, from first to last, none over another.
fn tints(line: &Line, start: usize) -> Vec<(Range<usize>, Tint)> {
    let given = line.defines.iter().chain(&line.names);
    let mut tints: Vec<_> = given
        .map(|(range, _)| (range, Tint::Name))
        .chain(line.units.iter().map(|range| (range, Tint::Unit)))
        .map(|(range, tint)| (start + range.start..start + range.end, tint))
        .collect();

    tints.sort_by_key(|(range, _)| (range.start, range.end));

    let mut end = 0;

    tints.retain(|(range, _)| {
        let apart = range.start >= end;

        if apart {
            end = range.end;
        }

        apart
    });
    tints
}

/// What a table's cell shows.
fn in_cell(text: &str, cell: &Cell) -> Sums {
    match cell {
        Cell::Among(answers) => Sums {
            ghosts: ghosts(text, answers, 0),
            ..Sums::default()
        },
        Cell::Stands(value) => {
            let (shown, look, tip) = match value {
                Ok(value) => (value.clone(), GhostLook::Answer, None),
                Err(why) => ("?".to_owned(), GhostLook::Trouble, Some(why.to_string())),
            };
            let ghost = Ghost {
                at: text.len(),
                stands: true,
                text: shown,
                look,
                tip,
                commits: None,
            };

            Sums {
                // One that is not finished says nothing.
                ghosts: if ghost.text.is_empty() {
                    Vec::new()
                } else {
                    vec![ghost]
                },
                tints: table::tints(text)
                    .into_iter()
                    .map(|range| (range, Tint::Name))
                    .collect(),
                eager: false,
            }
        }
    }
}

impl Worked {
    /// What every field with sums in it shows.
    fn shown(&self, eager: bool, cx: &App) -> HashMap<EntityId, Sums> {
        let mut shown: HashMap<EntityId, Sums> = HashMap::new();

        for (line, spot) in self.sheet.lines().iter().zip(&self.spots) {
            match spot {
                Spot::Nowhere | Spot::Board(..) => {}
                Spot::Line(area, start) => {
                    let (ghosts, tints) = (
                        if line.answers.is_empty() {
                            Vec::new()
                        } else {
                            let text = area.read(cx).text().get(*start..).unwrap_or_default();

                            ghosts(
                                text.split('\n').next().unwrap_or_default(),
                                &line.answers,
                                *start,
                            )
                        },
                        tints(line, *start),
                    );

                    if !ghosts.is_empty() || !tints.is_empty() {
                        let sums = shown.entry(area.entity_id()).or_default();

                        sums.ghosts.extend(ghosts);
                        sums.tints.extend(tints);
                    }
                }
                Spot::Table(cells) => {
                    for ((row, column), cell) in &line.cells {
                        if let Some(area) = cells.get(*row).and_then(|row| row.get(*column)) {
                            let sums = in_cell(area.read(cx).text(), cell);

                            shown.insert(area.entity_id(), sums);
                        }
                    }
                }
            }
        }

        for sums in shown.values_mut() {
            sums.eager = eager;
        }

        shown
    }

    /// What is shown on a board, by the text.
    fn on_board(&self) -> HashMap<String, Vec<Ghost>> {
        let mut shown: HashMap<String, Vec<Ghost>> = HashMap::new();

        for (line, spot) in self.sheet.lines().iter().zip(&self.spots) {
            if let Spot::Board(id, start, text) = spot {
                let ghosts = ghosts(text, &line.answers, *start);

                if !ghosts.is_empty() {
                    shown.entry(id.clone()).or_default().extend(ghosts);
                }
            }
        }

        shown
    }

    /// The row of the sheet that `offset` of a field is in, and how far.
    fn row_of(&self, id: EntityId, offset: usize) -> Option<(usize, usize)> {
        self.spots
            .iter()
            .enumerate()
            .rev()
            .find_map(|(at, spot)| match spot {
                Spot::Line(area, start) if area.entity_id() == id && *start <= offset => {
                    Some((at, offset - start))
                }
                _ => None,
            })
    }

    /// What goes with the name or the answer at `offset` of a field.
    fn linked(&self, id: EntityId, offset: usize) -> Vec<(usize, Range<usize>)> {
        let Some((at, offset)) = self.row_of(id, offset) else {
            return Vec::new();
        };
        let linked = self.sheet.linked(at, offset);

        if !linked.is_empty() {
            return linked;
        }

        let Some(line) = self.sheet.line(at) else {
            return Vec::new();
        };
        let on_answer = line.answers.iter().any(|answer| {
            let end = answer
                .written
                .as_ref()
                .map_or(answer.at + 1, |written| written.end);

            (answer.at..=end).contains(&offset)
        });

        if !on_answer {
            return Vec::new();
        }

        // An answer goes with every name it is made of, and where those come from.
        line.names
            .iter()
            .flat_map(|(range, _)| {
                self.sheet
                    .linked(at, range.start)
                    .into_iter()
                    .take(1)
                    .chain([(at, range.clone())])
            })
            .collect()
    }

    /// Whether `text` ends with a name that has a value.
    fn ends_with_name(&self, text: &str) -> bool {
        let text = text.to_lowercase();

        self.sheet.lines().iter().any(|line| {
            line.defines.as_ref().is_some_and(|(_, name)| {
                text.strip_suffix(&name.to_lowercase())
                    .is_some_and(|before| !before.ends_with(char::is_alphanumeric))
            })
        })
    }
}

fn options(notes: &Choices) -> Options {
    Options {
        places: notes.math_places,
        lakh: notes.math_lakh,
    }
}

impl Notebook {
    /// The names in the open note that have a value, for its graphs.
    pub(super) fn sum_names(&self) -> Vec<(String, aujar_math::Value)> {
        self.form
            .as_ref()
            .map(|form| form.worked.sheet.names().collect())
            .unwrap_or_default()
    }

    /// Work out the sums of the open note. After an edit (`typed`) the answers written in the
    /// text follow what was changed, and a long note waits for a pause.
    pub(super) fn work_out(&mut self, typed: bool, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut().filter(|form| form.sums()) else {
            return;
        };
        let long = match (&form.doc, &form.data) {
            (Some(doc), _) => doc.pieces.len() > MANY,
            (None, Some(Data::Board(board))) => board.texts() > MANY,
            _ => form.text.read(cx).text().split('\n').nth(MANY).is_some(),
        };

        form.worked.round += 1;

        if !typed || !long || self.settings.notes.math == MathResults::Off {
            self.work_now(typed, cx);
            return;
        }

        let round = form.worked.round;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;

            let _ = this.update(cx, |this, cx| {
                let last = this
                    .form
                    .as_ref()
                    .is_some_and(|form| form.worked.round == round);

                if last && this.work_now(true, cx) {
                    // Of the step that was made for the edit.
                    if let Some(doc) = this.doc_mut() {
                        doc.settle(cx);
                    }

                    this.note_changed(cx);
                }
            });
        })
        .detach();
    }

    /// The same at once; whether written answers were changed.
    fn work_now(&mut self, typed: bool, cx: &mut Context<Self>) -> bool {
        let fixed = self.is_fixed();
        let choices = &self.settings.notes;
        let (mode, options) = (choices.math, options(choices));
        let Some(form) = self.form.as_mut() else {
            return false;
        };
        let fields = fields(form);

        if mode == MathResults::Off {
            form.worked = Worked {
                round: form.worked.round,
                ..Worked::default()
            };

            for field in fields {
                field.update(cx, |field, cx| {
                    field.set_sums(None, cx);
                    field.set_glow(Vec::new(), cx);
                });
            }

            if let Some(Data::Board(board)) = &mut form.data {
                board.take_answers(HashMap::new());
            }

            return false;
        }

        let (mut lines, mut spots) = rows(form, cx);
        let mut followed = false;

        // Changed answers can be names' values: until nothing follows any more.
        for _ in 0..4 {
            let mut follows = form.worked.sheet.update(lines.clone(), options);

            form.worked.spots = spots;

            if !typed || fixed || follows.is_empty() {
                break;
            }

            // From the last on: those before stay where they are.
            follows.sort_by_key(|follow| (follow.row, follow.cell, follow.range.start));

            for follow in follows.into_iter().rev() {
                let (area, start) = match (form.worked.spots.get(follow.row), follow.cell) {
                    (Some(Spot::Board(id, start, _)), None) => {
                        let range = start + follow.range.start..start + follow.range.end;

                        if let Some(Data::Board(board)) = &mut form.data {
                            followed |= board.follow(id, range, &follow.text);
                        }

                        continue;
                    }
                    (Some(Spot::Line(area, start)), None) => (area, *start),
                    (Some(Spot::Table(cells)), Some((row, column))) => {
                        match cells.get(row).and_then(|row| row.get(column)) {
                            Some(area) => (area, 0),
                            None => continue,
                        }
                    }
                    _ => continue,
                };
                let range = start + follow.range.start..start + follow.range.end;

                area.update(cx, |area, cx| area.follow(range, &follow.text, cx));
                followed = true;
            }

            (lines, spots) = rows(form, cx);
        }

        let mut shown = form.worked.shown(mode == MathResults::Insert, cx);

        for field in fields {
            let sums = shown.remove(&field.entity_id()).unwrap_or(Sums {
                eager: mode == MathResults::Insert,
                ..Sums::default()
            });

            field.update(cx, |field, cx| field.set_sums(Some(sums), cx));
        }

        if let Some(Data::Board(board)) = &mut form.data {
            board.take_answers(form.worked.on_board());
        }

        followed
    }

    /// A key for the answer at the caret, before anything else has it.
    pub(super) fn sum_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();

        if !matches!(key, "tab" | "enter" | "space" | "escape") || self.is_fixed() {
            return false;
        }

        // On a board Esc ends the typing, as always.
        let Some(area) = self
            .form
            .as_ref()
            .and_then(|form| match &form.data {
                Some(Data::Board(board)) => board.typing_field().filter(|_| key != "escape"),
                _ => form.writes().then(|| form.area()),
            })
            .cloned()
            .filter(|area| gpui::Focusable::focus_handle(area, cx).is_focused(window))
        else {
            return false;
        };

        area.update(cx, |area, cx| area.sum_key(event, cx))
    }

    /// The mouse is on a name or an answer of a field, or left it: mark what goes with it.
    pub(super) fn sums_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let TextAreaEvent::Over(over) = event else {
            return false;
        };
        let Some(form) = &self.form else {
            return true;
        };
        let mut glow: HashMap<EntityId, Vec<Range<usize>>> = HashMap::new();

        for (row, range) in over
            .map(|offset| form.worked.linked(area.entity_id(), offset))
            .unwrap_or_default()
        {
            if let Some(Spot::Line(area, start)) = form.worked.spots.get(row) {
                glow.entry(area.entity_id())
                    .or_default()
                    .push(start + range.start..start + range.end);
            }
        }

        for field in fields(form) {
            let glow = glow.remove(&field.entity_id()).unwrap_or_default();

            field.update(cx, |field, cx| field.set_glow(glow, cx));
        }

        true
    }

    /// Whether a `/` after `before` divides: after a number, a bracket or a name.
    pub(super) fn is_dividing(&self, before: &str) -> bool {
        let before = before.trim_end();

        self.settings.notes.math != MathResults::Off
            && (before.ends_with(|c: char| c.is_numeric() || matches!(c, ')' | '%'))
                || self
                    .form
                    .as_ref()
                    .is_some_and(|form| form.worked.ends_with_name(before)))
    }

    // ---- The menu --------------------------------------------------------------------------

    pub(super) fn math_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.settings.notes.math;
        let open = self.pop == Some(Popup::Math);
        let menu = open.then(|| {
            let rows = self.math_rows(cx);

            self.popup("math-menu", 262., rows, cx)
        });

        div()
            .relative()
            .child(
                self.icon_button(
                    "note-math",
                    "icons/calculator.svg",
                    format!("Math Results: {}", mode.name()),
                    open,
                )
                .when(mode == MathResults::Off, |this| this.opacity(0.5))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pop = Some(Popup::Math);
                    cx.notify();
                })),
            )
            .children(menu)
            .into_any_element()
    }

    fn math_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let notes = &self.settings.notes;
        let mut rows = vec![
            self.dim("Math Results")
                .px_2()
                .pt(px(4.))
                .pb(px(3.))
                .text_size(px(11.))
                .into_any_element(),
        ];

        for mode in MathResults::ALL {
            let on = notes.math == mode;
            let about = match mode {
                MathResults::Insert => "Enter or Space writes the answer",
                MathResults::Suggest => "Shown; Tab or Enter writes it",
                MathResults::Off => "",
            };

            // It stays open, to see what it does.
            rows.push(
                self.menu_row(mode.name(), None, mode.name())
                    .when(!about.is_empty(), |this| this.h(px(42.)))
                    .children((!about.is_empty()).then(|| {
                        self.dim(about)
                            .absolute()
                            .left(px(8.))
                            .bottom(px(4.))
                            .text_size(px(11.))
                    }))
                    .when(!about.is_empty(), |this| {
                        this.relative().items_start().pt(px(4.))
                    })
                    .when(on, |this| {
                        this.child(self.icon("icons/check.svg", 14., look.accent))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set(|settings| settings.notes.math = mode, cx);
                    }))
                    .into_any_element(),
            );
        }

        let places = notes.math_places;
        let step = |id: &'static str, icon: &'static str, up: bool, cx: &mut Context<Self>| {
            let next = u32::from(if up {
                places.saturating_add(1)
            } else {
                places.saturating_sub(1)
            });
            let can = Choices::MATH_PLACES.contains(&next) && next != u32::from(places);

            self.icon_button(id, icon, if up { "More" } else { "Fewer" }, false)
                .when(!can, |this| this.opacity(0.35))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();

                    if can {
                        this.set(|settings| settings.notes.math_places = next as u8, cx);
                    }
                }))
        };

        rows.push(self.menu_line());
        rows.push(
            div()
                .flex()
                .items_center()
                .h(px(32.))
                .px_2()
                .gap_1()
                .text_size(px(13.))
                .text_color(rgb(look.ink))
                .child(div().flex_1().child("Decimals"))
                .child(step("math-fewer", "icons/minus.svg", false, cx))
                .child(
                    div()
                        .w(px(18.))
                        .text_center()
                        .text_color(rgb(look.ink2))
                        .child(places.to_string()),
                )
                .child(step("math-more", "icons/plus.svg", true, cx))
                .into_any_element(),
        );
        rows.push(
            self.menu_row("math-lakh", None, "Group as 12,50,000")
                .child(self.knob(notes.math_lakh))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.set(
                        |settings| settings.notes.math_lakh = !settings.notes.math_lakh,
                        cx,
                    );
                }))
                .into_any_element(),
        );
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<Ghost> {
        let mut sheet = Sheet::default();

        sheet.update(rows_of(text), Options::default());

        let last = sheet.lines().len() - 1;
        let start = text.rfind('\n').map_or(0, |at| at + 1);

        ghosts(&text[start..], &sheet.lines()[last].answers, start)
    }

    #[test]
    fn an_answer_stands_behind_its_sum() {
        let ghosts = shown("5 * 2 =");

        assert_eq!(ghosts.len(), 1);
        assert_eq!((ghosts[0].at, ghosts[0].text.as_str()), (7, " 10"));
        assert_eq!(ghosts[0].commits, Some((7..7, " 10".to_owned())));

        // The space is there already.
        let ghosts = shown("5 * 2 = ");

        assert_eq!((ghosts[0].at, ghosts[0].text.as_str()), (8, "10"));

        // Words go on after it.
        let ghosts = shown("5 * 2 = for two");

        assert_eq!((ghosts[0].at, ghosts[0].text.as_str()), (7, " 10"));
    }

    #[test]
    fn a_written_answer_is_shown_again_only_when_it_is_wrong() {
        assert!(shown("5 * 2 = 10").is_empty());

        let ghosts = shown("a\n5 * 2 = 11");

        assert_eq!(ghosts[0].look, GhostLook::Stale);
        assert_eq!(ghosts[0].text, " \u{2192} 10");
        assert_eq!(ghosts[0].commits, Some((10..12, "10".to_owned())));
    }

    #[test]
    fn trouble_is_told_and_what_is_not_finished_is_not() {
        let ghosts = shown("5 / 0 =");

        assert_eq!(ghosts[0].look, GhostLook::Trouble);
        assert!(ghosts[0].tip.is_some() && ghosts[0].commits.is_none());
        assert!(shown("5 * =").is_empty());
        assert!(shown("5 * (2 =").is_empty());
    }

    #[test]
    fn a_name_alone_is_shown_and_never_written() {
        let ghosts = shown("rent = 25000\nrent =");

        assert_eq!(ghosts[0].text, " 25,000");
        assert_eq!(ghosts[0].commits, None);
    }

    #[test]
    fn colors_never_lie_over_each_other() {
        let mut sheet = Sheet::default();

        sheet.update(
            rows_of("trip = 120 km\ntrip + 5 km in mi ="),
            Options::default(),
        );

        for line in sheet.lines() {
            let tints = tints(line, 0);

            assert!(!tints.is_empty());
            assert!(tints.windows(2).all(|two| two[0].0.end <= two[1].0.start));
        }
    }
}
