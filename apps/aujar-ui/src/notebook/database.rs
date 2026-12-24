//! An open database: its rows as a table, as columns of cards or as a gallery, and the menus
//! that change its fields and views. The data itself is [`aujar_vault::notes::database`].

use super::{Confirm, Grab, Notebook, notes::NoteForm};
use crate::{
    support::time::now_secs,
    text_area::{TextArea, TextAreaEvent},
    theme::rounded_px,
};
use aujar_vault::notes::{
    Color, NoteKind,
    database::{Choice, Database, Field, FieldKind, Filter, Layout, Test, View, is_date, tags},
};
use gpui::{
    AnyElement, App, Context, Entity, EntityId, Focusable, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, SharedString, Window, div, prelude::*, px, rgb, rgba,
};

const UNDO: usize = 60;
/// Rows drawn at first, and with each "Show more".
const ROWS: usize = 150;
/// A column's width, when it has none of its own, and as far as it can be dragged.
const WIDTH: f32 = 170.;
const WIDTHS: std::ops::RangeInclusive<f32> = 70. ..=700.;
const ROW: f32 = 36.;
/// Left of each row, for its buttons.
const LEAD: f32 = 46.;

/// A menu, by what it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Field(u32),
    NewField,
    /// The choices, or the days, for a cell; `true` in the open row's window.
    Cell(u32, u32, bool),
    Row(u32),
    View(usize),
    NewView,
    Sort,
    Group,
    Shown,
    FilterField(usize),
    FilterTest(usize),
}

/// Text fields, each for one field of a row.
type Typed = Vec<(u32, Entity<TextArea>)>;

pub(super) struct Db {
    base: Database,
    view: usize,
    open: Option<Menu>,
    /// The field in the open menu: a name, or what to look for.
    input: Entity<TextArea>,
    /// The cell typed in.
    cell: Option<(u32, u32, Entity<TextArea>)>,
    /// The row open in a window of its own, with a field for each one that is typed.
    row: Option<(u32, Typed)>,
    /// The values of the view's filters.
    filters: Vec<Entity<TextArea>>,
    undo: Vec<Database>,
    redo: Vec<Database>,
    /// The field whose letters are one step to undo.
    typing: Option<EntityId>,
    /// The first day of the month the calendar shows.
    month: (i32, u32),
    limit: usize,
    /// Not written again before something is changed.
    touched: bool,
}

/// A row carried to another column.
struct Card(u32);

/// What follows the mouse while a card is dragged: its title, the ground and the ink, and where
/// the card was taken, so that it is under the mouse also when that was far down on a tall one.
pub(super) struct Ghost(
    pub SharedString,
    pub u32,
    pub u32,
    pub gpui::Point<gpui::Pixels>,
);

impl Render for Ghost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let name = rounded_px(div(), 9.)
            .w(px(220.))
            .p(px(10.))
            .truncate()
            .text_size(px(13.))
            .bg(rgb(self.1))
            .text_color(rgb(self.2))
            .opacity(0.92)
            .shadow_lg()
            .child(self.0.clone());

        div()
            .pl((self.3.x - px(24.)).max(px(0.)))
            .pt((self.3.y - px(20.)).max(px(0.)))
            .child(name)
    }
}

fn kind_icon(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Text => "icons/type.svg",
        FieldKind::Number => "icons/numbers.svg",
        FieldKind::Select => "icons/chevron-down.svg",
        FieldKind::Tags => "icons/tag.svg",
        FieldKind::Date => "icons/calendar.svg",
        FieldKind::Checkbox => "icons/check.svg",
        FieldKind::Url => "icons/link.svg",
    }
}

fn layout_icon(layout: Layout) -> &'static str {
    match layout {
        Layout::Table => "icons/table.svg",
        Layout::Board => "icons/kanban.svg",
        Layout::Gallery => "icons/grid.svg",
    }
}

fn is_picked(kind: FieldKind) -> bool {
    matches!(kind, FieldKind::Select | FieldKind::Tags)
}

/// `value` with `name` in it, or without when it was.
fn toggled(value: &str, name: &str) -> String {
    let mut names: Vec<&str> = tags(value).collect();

    match names.iter().position(|other| *other == name) {
        Some(at) => {
            names.remove(at);
        }
        None => names.push(name),
    }

    names.join(", ")
}

/// The days of a month, and the weekday of its first (0 is Sunday).
fn month_shape(year: i32, month: u32) -> (u32, u32) {
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];

    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let y = if month < 3 { year - 1 } else { year };
    let shift = SHIFT[(month.clamp(1, 12) - 1) as usize];
    let first = (y + y / 4 - y / 100 + y / 400 + shift + 1).rem_euclid(7);

    (days, first as u32)
}

fn month_of(date: &str) -> Option<(i32, u32)> {
    let mut parts = date.split('-');

    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
        .filter(|(_, month)| (1..=12).contains(month))
}

impl Db {
    pub(super) fn text(&self) -> Option<String> {
        self.touched.then(|| self.base.to_text())
    }

    pub(super) fn count(&self) -> usize {
        self.base.rows.len()
    }

    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        let mut fields = vec![self.input.clone()];

        fields.extend(self.cell.iter().map(|(_, _, area)| area.clone()));
        fields.extend(self.filters.iter().cloned());
        fields.extend(
            self.row
                .iter()
                .flat_map(|(_, areas)| areas.iter().map(|(_, area)| area.clone())),
        );
        fields
    }

    fn view(&self) -> &View {
        &self.base.views[self.view.min(self.base.views.len() - 1)]
    }

    fn view_mut(&mut self) -> &mut View {
        let at = self.view.min(self.base.views.len() - 1);

        &mut self.base.views[at]
    }

    fn columns(&self) -> Vec<&Field> {
        let hidden = &self.view().hidden;

        self.base
            .fields
            .iter()
            .filter(|field| !hidden.contains(&field.id))
            .collect()
    }

    /// The field a view with columns of cards goes by.
    fn grouped(&self) -> Option<&Field> {
        self.view().group.and_then(|id| self.base.field(id))
    }

    pub(super) fn close(&mut self) -> bool {
        self.open.take().is_some() || self.row.take().is_some() || self.cell.take().is_some()
    }

    pub(super) fn close_menu(&mut self) -> bool {
        self.open.take().is_some()
    }
}

impl Notebook {
    pub(super) fn db(&self) -> Option<&Db> {
        match self.form.as_ref()?.data.as_ref()? {
            super::notes::Data::Db(db) => Some(db),
            _ => None,
        }
    }

    pub(super) fn db_mut(&mut self) -> Option<&mut Db> {
        match self.form.as_mut()?.data.as_mut()? {
            super::notes::Data::Db(db) => Some(db),
            _ => None,
        }
    }

    pub(super) fn make_db(
        &self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Db, String> {
        let base = Database::parse(text)?;
        let input = self.field("", "", false, window, cx);
        let filters = self.filter_fields(&base, 0, window, cx);

        Ok(Db {
            base,
            view: 0,
            open: None,
            input,
            cell: None,
            row: None,
            filters,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            month: (2026, 1),
            limit: ROWS,
            touched: false,
        })
    }

    fn filter_fields(
        &self,
        base: &Database,
        view: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Entity<TextArea>> {
        base.views.get(view).map_or_else(Vec::new, |view| {
            view.filters
                .iter()
                .map(|filter| self.field(&filter.value, "Value", false, window, cx))
                .collect()
        })
    }

    /// Change the database, as a step to undo.
    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Db)) {
        let Some(db) = self.db_mut() else {
            return;
        };

        db.undo.push(db.base.clone());

        if db.undo.len() > UNDO {
            db.undo.remove(0);
        }

        db.redo.clear();
        db.typing = None;
        db.touched = true;
        change(db);
        self.note_changed(cx);
    }

    /// The same for a letter typed in `area`: all of them are one step.
    fn typed(&mut self, area: EntityId, cx: &mut Context<Self>, change: impl FnOnce(&mut Db)) {
        if let Some(db) = self.db_mut()
            && db.typing == Some(area)
        {
            change(db);
            self.note_changed(cx);
        } else {
            self.change(cx, |db| {
                change(db);
                db.typing = Some(area);
            });
        }
    }

    /// Fields that show what is in the database get it again.
    fn refresh_db(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(db) = self.db() else {
            return;
        };
        let filters = self.filter_fields(&db.base, db.view, window, cx);
        let row = db
            .row
            .as_ref()
            .map(|(row, _)| *row)
            .filter(|row| db.base.row(*row).is_some());

        if let Some(db) = self.db_mut() {
            db.filters = filters;
            db.view = db.view.min(db.base.views.len() - 1);
            db.cell = None;
            db.row = None;
        }

        if let Some(row) = row {
            self.open_row(row, window, cx);
        }

        cx.notify();
    }

    pub(super) fn db_step(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(db) = self.db_mut() else {
            return;
        };
        let (from, to) = if again {
            (&mut db.redo, &mut db.undo)
        } else {
            (&mut db.undo, &mut db.redo)
        };

        if let Some(base) = from.pop() {
            to.push(std::mem::replace(&mut db.base, base));
            db.typing = None;
            db.open = None;
            self.refresh_db(window, cx);
            self.note_changed(cx);
        }
    }

    // ---- What is typed ---------------------------------------------------------------------

    pub(super) fn db_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let id = area.entity_id();
        let text = area.read(cx).text().to_owned();
        let filter = db.filters.iter().position(|other| other == area);
        let cell = db
            .cell
            .as_ref()
            .filter(|(_, _, other)| other == area)
            .map(|(row, field, _)| (*row, *field));
        let in_row = db.row.as_ref().and_then(|(row, areas)| {
            let (field, _) = areas.iter().find(|(_, other)| other == area)?;

            Some((*row, *field))
        });
        let menu = db.open.filter(|_| db.input == *area);

        if filter.is_none() && cell.is_none() && in_row.is_none() && db.input != *area {
            return false;
        }

        match event {
            TextAreaEvent::Changed => {
                if let Some((row, field)) = cell.or(in_row) {
                    self.typed(id, cx, |db| db.base.set(row, field, &text));
                } else if let Some(at) = filter {
                    self.typed(id, cx, |db| {
                        if let Some(filter) = db.view_mut().filters.get_mut(at) {
                            filter.value = text;
                        }
                    });
                } else if let Some(Menu::Field(field)) = menu {
                    self.typed(id, cx, |db| {
                        if let Some(field) = db.base.field_mut(field) {
                            field.name = text;
                        }
                    });
                } else if let Some(Menu::View(view)) = menu {
                    self.typed(id, cx, |db| {
                        if let Some(view) = db.base.views.get_mut(view) {
                            view.name = text;
                        }
                    });
                }

                cx.notify();
            }
            TextAreaEvent::Submit => match (cell, menu) {
                (Some(cell), _) => self.next_cell(cell, (1, 0), window, cx),
                (_, Some(Menu::Cell(row, field, _))) => {
                    self.pick_typed(row, field, &text, window, cx);
                }
                (_, Some(_)) => self.shut(window, cx),
                _ => {}
            },
            TextAreaEvent::Step { back } => {
                if let Some(cell) = cell {
                    self.next_cell(cell, (if *back { -1 } else { 1 }, 0), window, cx);
                }
            }
            TextAreaEvent::Escape => self.escape(window, cx),
            _ => {}
        }

        true
    }

    fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(db) = self.db_mut() {
            db.open = None;
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Enter in the menu of choices: the first that matches, else a new one.
    fn pick_typed(
        &mut self,
        row: u32,
        field: u32,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim().replace(',', " ");
        let Some(known) = self.db().and_then(|db| db.base.field(field)) else {
            return;
        };

        if known.kind == FieldKind::Date {
            if let Some(date) = typed_date(&text) {
                self.set_cell(row, field, &date, cx);
                self.shut(window, cx);
            } else {
                self.fail("Try 2026-12-24, today or tomorrow");
                cx.notify();
            }

            return;
        }

        let low = text.to_lowercase();
        let name = known
            .choices
            .iter()
            .find(|choice| choice.name.to_lowercase() == low)
            .or_else(|| {
                known
                    .choices
                    .iter()
                    .find(|choice| choice.name.to_lowercase().starts_with(&low))
            })
            .map_or(text, |choice| choice.name.clone());

        if !name.is_empty() {
            self.pick_choice(row, field, &name, window, cx);
        }
    }

    fn pick_choice(
        &mut self,
        row: u32,
        field: u32,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(db) = self.db() else {
            return;
        };
        let several = db
            .base
            .field(field)
            .is_some_and(|field| field.kind == FieldKind::Tags);
        let value = db.base.value(row, field);
        let input = db.input.clone();

        if several {
            let value = toggled(value, name);

            self.set_cell(row, field, &value, cx);
            input.update(cx, |input, cx| input.set_text("", cx));
        } else {
            let value = if value == name { "" } else { name }.to_owned();

            self.set_cell(row, field, &value, cx);
            self.shut(window, cx);
        }
    }

    fn set_cell(&mut self, row: u32, field: u32, value: &str, cx: &mut Context<Self>) {
        self.change(cx, |db| db.base.set(row, field, value));
    }

    // ---- Cells -----------------------------------------------------------------------------

    /// A click on a cell: tick it, choose for it, or type in it.
    fn open_cell(
        &mut self,
        row: u32,
        field: u32,
        in_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(db) = self.db() else {
            return;
        };
        let Some(kind) = db.base.field(field).map(|field| field.kind) else {
            return;
        };
        let value = db.base.value(row, field).to_owned();

        if kind == FieldKind::Checkbox {
            self.set_cell(row, field, if value.is_empty() { "x" } else { "" }, cx);
            return;
        }

        if is_picked(kind) || kind == FieldKind::Date {
            let month = month_of(&value)
                .or_else(|| month_of(&super::when::day(now_secs())))
                .unwrap_or((2026, 1));

            if let Some(db) = self.db_mut() {
                db.month = month;
                db.cell = None;
            }

            let hint = if kind == FieldKind::Date {
                "2026-12-24, today"
            } else {
                "Find or add\u{2026}"
            };

            self.open_menu(Menu::Cell(row, field, in_window), "", hint, window, cx);
            return;
        }

        let area = self.field(&value, "", false, window, cx);

        area.update(cx, |area, cx| area.select_all(cx));
        window.focus(&area.focus_handle(cx), cx);

        if let Some(db) = self.db_mut() {
            db.open = None;
            db.cell = Some((row, field, area));
        }

        cx.notify();
    }

    fn open_menu(
        &mut self,
        menu: Menu,
        text: &str,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(db) = self.db_mut() {
            db.open = Some(menu);
            db.typing = None;
        }

        if let Some(input) = self.db().map(|db| db.input.clone()) {
            input.update(cx, |input, cx| {
                input.set_text(text, cx);
                input.set_placeholder(hint, cx);
            });
            window.focus(&input.focus_handle(cx), cx);
        }

        cx.notify();
    }

    /// Go on typing `by` rows and columns from a cell.
    fn next_cell(
        &mut self,
        (row, field): (u32, u32),
        by: (isize, isize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(db) = self.db() else {
            return;
        };
        let rows: Vec<u32> = db
            .base
            .shown(db.view())
            .into_iter()
            .map(|at| db.base.rows[at].id)
            .collect();
        let columns: Vec<u32> = db.columns().iter().map(|field| field.id).collect();
        let step = |list: &[u32], id: u32, by: isize| {
            let at = list.iter().position(|other| *other == id)?;

            list.get(at.checked_add_signed(by)?).copied()
        };
        let next = step(&rows, row, by.0).zip(step(&columns, field, by.1));

        match next {
            // Down the title of the last row: a new one, to go on writing.
            None if by == (1, 0) && columns.first() == Some(&field) => {
                self.add_row("", false, window, cx);
            }
            None => {
                if let Some(db) = self.db_mut() {
                    db.cell = None;
                }

                window.focus(&self.focus_handle, cx);
            }
            Some((row, field)) => {
                let kind = self.db().and_then(|db| db.base.field(field));

                // Going through a row must not change it.
                if kind.is_some_and(|field| field.kind == FieldKind::Checkbox) && by.1 != 0 {
                    self.next_cell((row, field), by, window, cx);
                    return;
                }

                self.open_cell(row, field, false, window, cx);
            }
        }

        cx.notify();
    }

    /// Tab in a cell, and undo while nothing is typed in: `true` when it was one of those.
    pub(super) fn db_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;
        let by = if modifiers.shift { -1 } else { 1 };

        match key {
            "tab" if !command => {
                if let Some((row, field, _)) = db.cell {
                    self.next_cell((row, field), (0, by), window, cx);
                    return true;
                }

                if let Some(Menu::Cell(row, field, false)) = db.open {
                    self.shut(window, cx);
                    self.next_cell((row, field), (0, by), window, cx);
                    return true;
                }

                false
            }
            "z" | "y" if command && self.focus_handle.is_focused(window) => {
                self.db_step(modifiers.shift || key == "y", window, cx);
                true
            }
            _ => false,
        }
    }

    // ---- Rows, fields, views ---------------------------------------------------------------

    fn add_row(
        &mut self,
        value: &str,
        in_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut new = 0;

        self.change(cx, |db| {
            new = db.base.add_row_in(db.view, value);
            db.limit = db.limit.max(db.base.rows.len());
        });

        if in_window {
            self.open_row(new, window, cx);
        } else if let Some(first) = self
            .db()
            .and_then(|db| db.columns().first().map(|field| field.id))
        {
            self.open_cell(new, first, false, window, cx);
        }

        cx.notify();
    }

    fn open_row(&mut self, row: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(db) = self.db() else {
            return;
        };
        let areas: Typed = db
            .base
            .fields
            .iter()
            .filter(|field| {
                matches!(
                    field.kind,
                    FieldKind::Text | FieldKind::Number | FieldKind::Url
                )
            })
            .map(|field| {
                let value = db.base.value(row, field.id);

                (field.id, self.field(value, "Empty", false, window, cx))
            })
            .collect();

        if let Some((_, area)) = areas.first() {
            window.focus(&area.focus_handle(cx), cx);
        }

        if let Some(db) = self.db_mut() {
            db.open = None;
            db.cell = None;
            db.row = Some((row, areas));
        }

        cx.notify();
    }

    pub(super) fn drop_row(&mut self, row: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |db| db.base.rows.retain(|other| other.id != row));
        self.refresh_db(window, cx);
    }

    pub(super) fn drop_field(&mut self, field: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |db| db.base.remove_field(field));
        self.refresh_db(window, cx);
    }

    pub(super) fn drop_view(&mut self, view: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |db| {
            if db.base.views.len() > 1 && view < db.base.views.len() {
                db.base.views.remove(view);
            }
        });
        self.refresh_db(window, cx);
    }

    pub(super) fn drop_choice(
        &mut self,
        field: u32,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(cx, |db| db.base.rename_choice(field, name, ""));
        self.refresh_db(window, cx);
    }

    fn show_view(&mut self, view: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(db) = self.db_mut() {
            db.view = view;
            db.open = None;
            db.limit = ROWS;
        }

        self.refresh_db(window, cx);
    }

    fn add_view(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |db| {
            let group = (layout == Layout::Board)
                .then(|| db.base.fields.iter().find(|field| is_picked(field.kind)))
                .flatten()
                .map(|field| field.id);

            db.base.views.push(View {
                name: layout.label().to_owned(),
                layout,
                group,
                ..View::default()
            });
        });

        if let Some(last) = self.db().map(|db| db.base.views.len() - 1) {
            self.show_view(last, window, cx);
        }
    }

    fn add_filter(&mut self, field: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.change(cx, |db| {
            let test = match db.base.field(field).map(|field| field.kind) {
                Some(FieldKind::Select | FieldKind::Number) => Test::Is,
                Some(FieldKind::Checkbox) => Test::Filled,
                Some(FieldKind::Date) => Test::Above,
                _ => Test::Contains,
            };

            db.open = None;
            db.view_mut().filters.push(Filter {
                field,
                test,
                value: String::new(),
            });
        });
        self.refresh_db(window, cx);

        if let Some(area) = self.db().and_then(|db| db.filters.last()) {
            window.focus(&area.focus_handle(cx), cx);
        }
    }

    fn move_field(&mut self, field: u32, by: isize, cx: &mut Context<Self>) {
        self.change(cx, |db| {
            let fields = &mut db.base.fields;

            // The first is the title, and stays the first.
            if let Some(at) = fields.iter().position(|other| other.id == field)
                && let Some(to) = at.checked_add_signed(by)
                && at > 0
                && (1..fields.len()).contains(&to)
            {
                fields.swap(at, to);
            }
        });
    }

    /// A column's edge is dragged.
    pub(super) fn set_column(&mut self, field: u32, width: f32) {
        if let Some(db) = self.db_mut() {
            db.touched = true;

            if let Some(field) = db.base.field_mut(field) {
                field.width = width.clamp(*WIDTHS.start(), *WIDTHS.end()) as u16;
            }
        }
    }

    pub(super) fn export_table(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let Some(text) = self.db().map(|db| db.base.to_csv()) else {
            return;
        };
        let name = super::notes::file_name(form.title.read(cx).text(), "database", "csv");

        self.save_as(name, move || Ok(text.into_bytes()), cx);
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn choice_chip(&self, name: &str, color: Color) -> gpui::Div {
        let look = self.look;
        let (back, ink) = match color.rgb() {
            Some(color) => (
                rgba((color << 8) | if look.dark { 0x38 } else { 0x40 }),
                rgb(look.ink),
            ),
            None => (rgba(look.fill2), rgb(look.ink2)),
        };

        rounded_px(div(), 5.)
            .flex_shrink_0()
            .max_w_full()
            .truncate()
            .px(px(7.))
            .text_size(px(12.))
            .line_height(px(20.))
            .bg(back)
            .text_color(ink)
            .child(name.to_owned())
    }

    /// What a cell says, not being typed in.
    fn value(&self, field: &Field, value: &str) -> AnyElement {
        let look = self.look;

        match field.kind {
            FieldKind::Checkbox => self.tick_box(!value.is_empty(), 16.).into_any_element(),
            _ if value.is_empty() => div().into_any_element(),
            FieldKind::Select | FieldKind::Tags => {
                let names: Vec<&str> = if field.kind == FieldKind::Tags {
                    tags(value).collect()
                } else {
                    vec![value]
                };

                div()
                    .flex()
                    .gap(px(4.))
                    .min_w_0()
                    .overflow_hidden()
                    .children(
                        names
                            .into_iter()
                            .map(|name| self.choice_chip(name, field.color(name))),
                    )
                    .into_any_element()
            }
            FieldKind::Url => div()
                .truncate()
                .text_color(rgb(look.accent_ink))
                .underline()
                .child(value.to_owned())
                .into_any_element(),
            FieldKind::Number => div()
                .w_full()
                .text_right()
                .truncate()
                .child(value.to_owned())
                .into_any_element(),
            _ => div().truncate().child(value.to_owned()).into_any_element(),
        }
    }

    /// The choices, or the days, under a cell.
    fn cell_menu(&self, db: &Db, row: u32, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let id = field.id;
        let value = db.base.value(row, id).to_owned();
        let mut rows = vec![
            div()
                .pb(px(5.))
                .flex()
                .child(self.boxed(db.input.clone()))
                .into_any_element(),
        ];

        if field.kind == FieldKind::Date {
            rows.push(self.calendar(db, row, id, &value, cx));
            rows.push(
                self.menu_row("no-date", Some("icons/x.svg"), "Clear")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_cell(row, id, "", cx);
                        this.shut(window, cx);
                    }))
                    .into_any_element(),
            );
            return self.popup("cell-menu", 236., rows, cx);
        }

        let typed = db.input.read(cx).text().trim().to_owned();
        let low = typed.to_lowercase();
        let found: Vec<&Choice> = field
            .choices
            .iter()
            .filter(|choice| choice.name.to_lowercase().contains(&low))
            .collect();
        let known = found.iter().any(|choice| choice.name.to_lowercase() == low);

        rows.extend(found.into_iter().enumerate().map(|(index, choice)| {
            let name = choice.name.clone();
            let on = if field.kind == FieldKind::Tags {
                tags(&value).any(|other| other == name)
            } else {
                value == name
            };

            rounded_px(div(), 6.)
                .id(("choice", index))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .h(px(30.))
                .px_2()
                .cursor_pointer()
                .hover(move |style| style.bg(rgba(look.fill2)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .child(self.choice_chip(&name, choice.color)),
                )
                .when(on, |this| {
                    this.child(self.icon("icons/check.svg", 13., look.accent))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pick_choice(row, id, &name, window, cx);
                }))
                .into_any_element()
        }));

        if !typed.is_empty() && !known {
            let name = typed.replace(',', " ");

            rows.push(
                self.menu_row(
                    "new-choice",
                    Some("icons/plus.svg"),
                    format!("Add \u{201c}{name}\u{201d}"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pick_choice(row, id, &name, window, cx);
                }))
                .into_any_element(),
            );
        } else if field.choices.is_empty() {
            rows.push(
                self.dim("Type a name and press Enter")
                    .p_2()
                    .into_any_element(),
            );
        }

        self.popup("cell-menu", 220., rows, cx)
    }

    fn calendar(
        &self,
        db: &Db,
        row: u32,
        field: u32,
        value: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];

        let look = self.look;
        let (year, month) = db.month;
        let (days, first) = month_shape(year, month);
        let today = super::when::day(now_secs());
        let turn =
            |id: &'static str, icon: &'static str, to: (i32, u32), cx: &mut Context<Self>| {
                self.icon_button(id, icon, "Another month", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(db) = this.db_mut() {
                            db.month = to;
                        }

                        cx.notify();
                    }))
            };
        let before = if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        };
        let after = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        let square = || {
            rounded_px(div(), 7.)
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
        };
        let names = ["S", "M", "T", "W", "T", "F", "S"]
            .map(|name| square().h(px(22.)).text_color(rgb(look.ink3)).child(name));
        let cells: Vec<AnyElement> = (0..first)
            .map(|_| square().into_any_element())
            .chain((1..=days).map(|day| {
                let date = format!("{year:04}-{month:02}-{day:02}");
                let (on, now) = (date == value, date == today);

                square()
                    .id(("day", day))
                    .cursor_pointer()
                    .when(on, |this| {
                        this.bg(rgb(look.accent)).text_color(rgb(look.on_accent))
                    })
                    .when(!on, |this| {
                        this.hover(move |style| style.bg(rgba(look.fill2)))
                    })
                    .when(now && !on, |this| {
                        this.border_1().border_color(rgb(look.accent))
                    })
                    .child(day.to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_cell(row, field, &date, cx);
                        this.shut(window, cx);
                    }))
                    .into_any_element()
            }))
            .collect();

        div()
            .flex_shrink_0()
            .px(px(3.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(turn("month-before", "icons/chevron-left.svg", before, cx))
                    .child(
                        div()
                            .flex_1()
                            .text_center()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{} {year}", MONTHS[(month - 1) as usize])),
                    )
                    .child(turn("month-after", "icons/chevron-right.svg", after, cx)),
            )
            .child(
                div()
                    .w(px(210.))
                    .flex()
                    .flex_wrap()
                    .children(names)
                    .children(cells),
            )
            .into_any_element()
    }

    fn field_menu(&self, db: &Db, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut Notebook, u32, &mut Window, &mut Context<Notebook>);

        let look = self.look;
        let id = field.id;
        let title = db.base.fields.first().is_some_and(|first| first.id == id);
        let mut acts: Vec<(&'static str, &'static str, Act)> = vec![
            ("Sort upwards", "icons/chevron-up.svg", |this, id, _, cx| {
                this.change(cx, |db| db.view_mut().sort = Some((id, false)));
            }),
            (
                "Sort downwards",
                "icons/chevron-down.svg",
                |this, id, _, cx| {
                    this.change(cx, |db| db.view_mut().sort = Some((id, true)));
                },
            ),
            ("Filter", "icons/filter.svg", |this, id, window, cx| {
                this.add_filter(id, window, cx);
            }),
        ];

        // The title is always there, and always the first.
        if !title {
            acts.extend::<[(&'static str, &'static str, Act); 5]>([
                ("Group by this", "icons/kanban.svg", |this, id, _, cx| {
                    this.change(cx, |db| db.view_mut().group = Some(id));
                }),
                ("Move left", "icons/chevron-left.svg", |this, id, _, cx| {
                    this.move_field(id, -1, cx);
                }),
                (
                    "Move right",
                    "icons/chevron-right.svg",
                    |this, id, _, cx| this.move_field(id, 1, cx),
                ),
                ("Hide", "icons/eye-off.svg", |this, id, _, cx| {
                    this.change(cx, |db| db.view_mut().hidden.push(id));
                }),
                (
                    "Delete\u{2026}",
                    "icons/trash.svg",
                    |this, id, window, cx| {
                        this.ask(Confirm::DropField(id), window, cx);
                    },
                ),
            ]);
        }

        let mut rows = vec![
            div()
                .pb(px(5.))
                .flex()
                .child(self.boxed(db.input.clone()))
                .into_any_element(),
        ];

        rows.extend(acts.into_iter().map(|(label, icon, act)| {
            self.menu_row(label, Some(icon), label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.shut(window, cx);
                    act(this, id, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        }));

        if !title {
            rows.push(self.menu_line());
            rows.push(self.dim("Type").px_2().py_1().into_any_element());
            rows.extend(FieldKind::ALL.map(|kind| {
                let on = kind == field.kind;

                self.menu_row(kind.label(), Some(kind_icon(kind)), kind.label())
                    .when(on, |this| {
                        this.child(self.icon("icons/check.svg", 13., look.accent))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(cx, |db| db.base.retype(id, kind));
                    }))
                    .into_any_element()
            }));
        }

        if is_picked(field.kind) && !field.choices.is_empty() {
            rows.push(self.menu_line());
            rows.push(
                self.dim("Choices: a click changes the color")
                    .px_2()
                    .py_1()
                    .into_any_element(),
            );
            rows.extend(field.choices.iter().enumerate().map(|(index, choice)| {
                let name = choice.name.clone();

                div()
                    .id(("known-choice", index))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .h(px(30.))
                    .px_2()
                    .child(
                        div().flex_1().min_w_0().flex().child(
                            self.choice_chip(&choice.name, choice.color)
                                .id(("choice-color", index))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change(cx, |db| next_color(&mut db.base, id, index));
                                })),
                        ),
                    )
                    .child(
                        self.icon_button(
                            format!("choice-drop-{index}"),
                            "icons/x.svg",
                            "Remove this choice",
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.ask(Confirm::DropChoice(id, name.clone()), window, cx);
                            },
                        )),
                    )
                    .into_any_element()
            }));
        }

        self.popup("field-menu", 230., rows, cx)
    }

    /// A menu with every field; `on` marks one.
    fn fields_menu(
        &self,
        db: &Db,
        id: &'static str,
        mark: impl Fn(&Field) -> Option<&'static str>,
        act: impl Fn(&mut Self, u32, &mut Window, &mut Context<Self>) + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let rows: Vec<AnyElement> = db
            .base
            .fields
            .iter()
            .map(|field| {
                let of = field.id;

                self.menu_row(
                    format!("{id}-{of}"),
                    Some(kind_icon(field.kind)),
                    field.name.clone(),
                )
                .children(mark(field).map(|icon| self.icon(icon, 13., look.accent)))
                .on_click(cx.listener(move |this, _, window, cx| act(this, of, window, cx)))
                .into_any_element()
            })
            .collect();

        self.popup(id, 210., rows, cx)
    }

    fn view_menu(&self, db: &Db, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let layout = db.base.views[at].layout;
        let mut rows = vec![
            div()
                .pb(px(5.))
                .flex()
                .child(self.boxed(db.input.clone()))
                .into_any_element(),
        ];

        rows.extend(Layout::ALL.map(|other| {
            self.menu_row(other.label(), Some(layout_icon(other)), other.label())
                .when(other == layout, |this| {
                    this.child(self.icon("icons/check.svg", 13., look.accent))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |db| {
                        let group = db.base.fields.iter().find(|field| is_picked(field.kind));
                        let group = group.map(|field| field.id);
                        let view = db.view_mut();

                        view.layout = other;

                        if other == Layout::Board && view.group.is_none() {
                            view.group = group;
                        }
                    });
                }))
                .into_any_element()
        }));
        rows.push(self.menu_line());
        rows.push(
            self.menu_row("view-copy", Some("icons/duplicate.svg"), "Duplicate")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.change(cx, |db| {
                        let mut copy = db.base.views[at].clone();

                        copy.name.push_str(" copy");
                        db.base.views.insert(at + 1, copy);
                    });
                    this.show_view(at + 1, window, cx);
                }))
                .into_any_element(),
        );

        if db.base.views.len() > 1 {
            rows.push(
                self.menu_row("view-drop", Some("icons/trash.svg"), "Delete\u{2026}")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.shut(window, cx);
                        this.ask(Confirm::DropView(at), window, cx);
                    }))
                    .into_any_element(),
            );
        }

        self.popup("view-menu", 200., rows, cx)
    }

    /// The views, and what narrows and sorts the one shown.
    fn db_bar(&self, db: &Db, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let shown = db.view;
        let view = db.view();
        let tabs: Vec<AnyElement> = db
            .base
            .views
            .iter()
            .enumerate()
            .map(|(at, view)| {
                let on = at == shown;
                let icon = layout_icon(view.layout);
                let name = view.name.clone();

                div()
                    .flex_shrink_0()
                    .child(
                        self.chip(
                            format!("view-{at}"),
                            on,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .child(self.icon(
                                    icon,
                                    13.,
                                    if on { look.accent_ink } else { look.ink2 },
                                ))
                                .child(name.clone()),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if on {
                                    this.open_menu(Menu::View(at), &name, "Name", window, cx);
                                } else {
                                    this.show_view(at, window, cx);
                                }
                            },
                        )),
                    )
                    .when(db.open == Some(Menu::View(at)), |this| {
                        this.child(self.view_menu(db, at, cx))
                    })
                    .into_any_element()
            })
            .collect();
        let new_views = (db.open == Some(Menu::NewView)).then(|| {
            let rows = Layout::ALL.map(|layout| {
                self.menu_row(layout.label(), Some(layout_icon(layout)), layout.label())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_view(layout, window, cx);
                    }))
                    .into_any_element()
            });

            self.popup("new-view", 170., rows, cx)
        });
        let sort = view.sort;
        let sorts = (db.open == Some(Menu::Sort)).then(|| {
            self.fields_menu(
                db,
                "sort-by",
                move |field| {
                    sort.filter(|(id, _)| *id == field.id).map(|(_, down)| {
                        if down {
                            "icons/chevron-down.svg"
                        } else {
                            "icons/chevron-up.svg"
                        }
                    })
                },
                |this, id, _, cx| {
                    this.change(cx, |db| {
                        let view = db.view_mut();

                        // Upwards, downwards, not at all.
                        view.sort = match view.sort {
                            Some((old, false)) if old == id => Some((id, true)),
                            Some((old, true)) if old == id => None,
                            _ => Some((id, false)),
                        };
                    });
                },
                cx,
            )
        });
        let group = view.group;
        let groups = (db.open == Some(Menu::Group)).then(|| {
            self.fields_menu(
                db,
                "group-by",
                move |field| (group == Some(field.id)).then_some("icons/check.svg"),
                |this, id, _, cx| {
                    this.change(cx, |db| {
                        let view = db.view_mut();

                        view.group = (view.group != Some(id)).then_some(id);
                        db.open = None;
                    });
                },
                cx,
            )
        });
        let hidden = view.hidden.clone();
        let some_hidden = !hidden.is_empty();
        let columns = (db.open == Some(Menu::Shown)).then(|| {
            let first = db.base.fields.first().map(|field| field.id);

            self.fields_menu(
                db,
                "shown-fields",
                move |field| (!hidden.contains(&field.id)).then_some("icons/eye.svg"),
                move |this, id, _, cx| {
                    if Some(id) == first {
                        return;
                    }

                    this.change(cx, |db| {
                        let hidden = &mut db.view_mut().hidden;

                        match hidden.iter().position(|other| *other == id) {
                            Some(at) => {
                                hidden.remove(at);
                            }
                            None => hidden.push(id),
                        }
                    });
                },
                cx,
            )
        });
        let filters = (db.open == Some(Menu::FilterField(usize::MAX))).then(|| {
            self.fields_menu(
                db,
                "filter-by",
                |_| None,
                |this, id, window, cx| this.add_filter(id, window, cx),
                cx,
            )
        });

        let toggle = |menu: Menu| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                if let Some(db) = this.db_mut() {
                    db.open = (db.open != Some(menu)).then_some(menu);
                }

                cx.notify();
            })
        };
        let more = |menu: Menu,
                    id: &'static str,
                    icon: &'static str,
                    tip: &'static str,
                    on: bool,
                    content: Option<AnyElement>| {
            div()
                .flex_shrink_0()
                .child(self.icon_button(id, icon, tip, on).on_click(toggle(menu)))
                .children(content.filter(|_| db.open == Some(menu)))
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.))
            .px_4()
            .py_2()
            .child(
                div()
                    .id("views-bar")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .children(tabs)
                    .child(more(
                        Menu::NewView,
                        "view-add",
                        "icons/plus.svg",
                        "Another view of the same rows",
                        false,
                        new_views,
                    )),
            )
            .child(more(
                Menu::FilterField(usize::MAX),
                "db-filter",
                "icons/filter.svg",
                "Filter",
                !view.filters.is_empty(),
                filters,
            ))
            .child(more(
                Menu::Sort,
                "db-sort",
                "icons/sort.svg",
                "Sort",
                sort.is_some(),
                sorts,
            ))
            .child(more(
                Menu::Group,
                "db-group",
                "icons/kanban.svg",
                "Group",
                group.is_some(),
                groups,
            ))
            .child(more(
                Menu::Shown,
                "db-shown",
                "icons/eye.svg",
                "Fields shown",
                some_hidden,
                columns,
            ))
            .child(
                self.icon_button("db-csv", "icons/download.svg", "Export CSV\u{2026}", false)
                    .on_click(cx.listener(|this, _, _, cx| this.export_table(cx))),
            )
            .child(self.button("db-new", "New", true).on_click(cx.listener(
                |this, _, window, cx| {
                    this.add_row("", true, window, cx);
                },
            )))
            .into_any_element()
    }

    fn filter_bar(&self, db: &Db, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let filters = &db.view().filters;

        if filters.is_empty() {
            return None;
        }

        let rows: Vec<AnyElement> = filters
            .iter()
            .zip(&db.filters)
            .enumerate()
            .map(|(at, (filter, area))| {
                let name = db
                    .base
                    .field(filter.field)
                    .map_or_else(String::new, |field| field.name.clone());
                let fields = (db.open == Some(Menu::FilterField(at))).then(|| {
                    self.fields_menu(
                        db,
                        "filter-field",
                        |_| None,
                        move |this, id, _, cx| {
                            this.change(cx, |db| {
                                db.open = None;
                                db.view_mut().filters[at].field = id;
                            });
                        },
                        cx,
                    )
                });
                let tests = (db.open == Some(Menu::FilterTest(at))).then(|| {
                    let rows = Test::ALL.map(|test| {
                        self.menu_row(test.label(), None, test.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change(cx, |db| {
                                    db.open = None;
                                    db.view_mut().filters[at].test = test;
                                });
                            }))
                            .into_any_element()
                    });

                    self.popup("filter-test", 170., rows, cx)
                });

                let open = |menu: Menu| {
                    cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                        if let Some(db) = this.db_mut() {
                            db.open = (db.open != Some(menu)).then_some(menu);
                        }

                        cx.notify();
                    })
                };
                rounded_px(div(), 8.)
                    .flex()
                    .items_center()
                    .px(px(3.))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .child(
                        div()
                            .child(
                                self.chip(format!("filter-field-{at}"), false, name)
                                    .on_click(open(Menu::FilterField(at))),
                            )
                            .children(fields),
                    )
                    .child(
                        div()
                            .child(
                                self.chip(format!("filter-test-{at}"), false, filter.test.label())
                                    .on_click(open(Menu::FilterTest(at))),
                            )
                            .children(tests),
                    )
                    .when(filter.test.takes_value(), |this| {
                        this.child(div().w(px(110.)).px_1().child(area.clone()))
                    })
                    .child(
                        self.icon_button(
                            format!("filter-drop-{at}"),
                            "icons/x.svg",
                            "Remove this filter",
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.change(cx, |db| {
                                    db.view_mut().filters.remove(at);
                                });
                                this.refresh_db(window, cx);
                            },
                        )),
                    )
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .flex()
                .flex_wrap()
                .flex_shrink_0()
                .gap_2()
                .px_4()
                .pb_2()
                .children(rows)
                .into_any_element(),
        )
    }

    fn row_menu(&self, row: u32, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut Notebook, u32, &mut Window, &mut Context<Notebook>);

        let acts: [(&'static str, &'static str, Act); 3] = [
            ("Open", "icons/maximize.svg", |this, row, window, cx| {
                this.open_row(row, window, cx);
            }),
            ("Duplicate", "icons/duplicate.svg", |this, row, _, cx| {
                this.change(cx, |db| {
                    db.base.copy_row(row);
                });
            }),
            (
                "Delete\u{2026}",
                "icons/trash.svg",
                |this, row, window, cx| {
                    this.ask(Confirm::DropRow(row), window, cx);
                },
            ),
        ];
        let rows = acts.map(|(label, icon, act)| {
            self.menu_row(label, Some(icon), label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.shut(window, cx);
                    act(this, row, window, cx);
                }))
                .into_any_element()
        });

        self.popup("row-menu", 160., rows, cx)
    }

    fn table_row(
        &self,
        db: &Db,
        at: usize,
        columns: &[&Field],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let row = &db.base.rows[at];
        let id = row.id;
        let group = SharedString::from(format!("db-row-{id}"));
        let menu = db.open == Some(Menu::Row(id));
        let cells: Vec<AnyElement> = columns
            .iter()
            .map(|field| {
                let of = field.id;
                let editing = db
                    .cell
                    .as_ref()
                    .filter(|(row, field, _)| (*row, *field) == (id, of))
                    .map(|(_, _, area)| area.clone());
                let open = db.open == Some(Menu::Cell(id, of, false));
                let typing = editing.is_some();
                let value = db.base.value(id, of);
                let link =
                    (field.kind == FieldKind::Url && !value.is_empty()).then(|| value.to_owned());

                div()
                    .id(SharedString::from(format!("db-{id}-{of}")))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .w(px(width_of(field)))
                    .h(px(ROW))
                    .px(px(9.))
                    .overflow_hidden()
                    .border_r_1()
                    .border_color(rgba(look.line))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .when(typing || open, |this| this.bg(rgba(look.selected)))
                    .map(|this| match editing {
                        Some(area) => this.child(area),
                        None => this
                            .child(div().flex_1().min_w_0().child(self.value(field, value)))
                            .children(link.map(|link| {
                                self.icon_button(
                                    format!("db-link-{id}-{of}"),
                                    "icons/arrow-up-right.svg",
                                    "Open",
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_address(&web(&link), cx);
                                        cx.stop_propagation();
                                    },
                                ))
                            })),
                    })
                    .when(open, |this| this.child(self.cell_menu(db, id, field, cx)))
                    .when(!typing, |this| {
                        this.on_click(cx.listener(move |this, _, window, cx| {
                            this.open_cell(id, of, false, window, cx);
                        }))
                    })
                    .into_any_element()
            })
            .collect();

        div()
            .group(group.clone())
            .flex()
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgba(look.line))
            .hover(move |style| style.bg(rgba(look.fill)))
            .child(
                div()
                    .w(px(LEAD))
                    .h(px(ROW))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .when(!menu, |this| {
                        this.invisible().group_hover(group, |style| style.visible())
                    })
                    .child(
                        div()
                            .child(
                                self.icon_button(
                                    format!("db-more-{id}"),
                                    "icons/more.svg",
                                    "Open, duplicate, delete",
                                    menu,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(db) = this.db_mut() {
                                            db.open = (!menu).then_some(Menu::Row(id));
                                        }

                                        cx.notify();
                                    },
                                )),
                            )
                            .when(menu, |this| this.child(self.row_menu(id, cx))),
                    ),
            )
            .children(cells)
            .into_any_element()
    }

    fn table_head(&self, db: &Db, columns: &[&Field], cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let heads: Vec<AnyElement> = columns
            .iter()
            .map(|field| {
                let id = field.id;
                let name = field.name.clone();
                let width = width_of(field);
                let open = db.open == Some(Menu::Field(id));

                div()
                    .relative()
                    .flex_shrink_0()
                    .w(px(width))
                    .child(
                        div()
                            .id(("db-head", id as usize))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(34.))
                            .px(px(9.))
                            .cursor_pointer()
                            .border_r_1()
                            .border_color(rgba(look.line))
                            .when(open, |this| this.bg(rgba(look.selected)))
                            .hover(move |style| style.bg(rgba(look.fill2)))
                            .child(self.icon(kind_icon(field.kind), 13., look.ink3))
                            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_menu(Menu::Field(id), &name, "Name", window, cx);
                            })),
                    )
                    .child(
                        div()
                            .id(("db-edge", id as usize))
                            .absolute()
                            .right(px(-3.))
                            .top_0()
                            .bottom_0()
                            .w(px(7.))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    this.grab = Some(Grab::Column {
                                        field: id,
                                        from: event.position.x,
                                        width,
                                    });
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .when(open, |this| this.child(self.field_menu(db, field, cx)))
                    .into_any_element()
            })
            .collect();
        let kinds = (db.open == Some(Menu::NewField)).then(|| {
            let rows = FieldKind::ALL.map(|kind| {
                self.menu_row(kind.label(), Some(kind_icon(kind)), kind.label())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut id = 0;

                        this.change(cx, |db| id = db.base.add_field(kind.label(), kind));
                        // Its name can be typed right away.
                        this.open_menu(Menu::Field(id), kind.label(), "Name", window, cx);

                        if let Some(input) = this.db().map(|db| db.input.clone()) {
                            input.update(cx, |input, cx| input.select_all(cx));
                        }
                    }))
                    .into_any_element()
            });

            self.popup("new-field", 170., rows, cx)
        });

        div()
            .flex()
            .flex_shrink_0()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(look.ink2))
            .bg(rgba(look.fill))
            .border_t_1()
            .border_b_1()
            .border_color(rgba(look.line))
            .child(div().w(px(LEAD)).flex_shrink_0())
            .children(heads)
            .child(
                div()
                    .px_1()
                    .flex()
                    .items_center()
                    .child(
                        self.icon_button("db-field-add", "icons/plus.svg", "New field", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(db) = this.db_mut() {
                                    db.open = Some(Menu::NewField);
                                }

                                cx.notify();
                            })),
                    )
                    .children(kinds),
            )
            .into_any_element()
    }

    fn table_view(&self, db: &Db, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let columns = db.columns();
        let grouped = db.grouped().is_some();
        let groups = db.base.groups(db.view());
        let wide: f32 = LEAD + 50. + columns.iter().map(|field| width_of(field)).sum::<f32>();
        let mut left = db.limit;
        let mut more = 0;
        let mut body: Vec<AnyElement> = Vec::new();

        for (index, group) in groups.iter().enumerate() {
            if grouped {
                let value = group.value.clone();

                body.push(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .pl(px(LEAD))
                        .pt(px(if index == 0 { 10. } else { 18. }))
                        .pb(px(6.))
                        .child(if value.is_empty() {
                            self.dim("None")
                        } else {
                            self.choice_chip(&value, group.color)
                        })
                        .child(self.dim(group.rows.len().to_string()))
                        .child(
                            self.icon_button(
                                format!("group-add-{index}"),
                                "icons/plus.svg",
                                "New row here",
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.add_row(&value, false, window, cx);
                                },
                            )),
                        )
                        .into_any_element(),
                );
            }

            more += group.rows.len().saturating_sub(left);

            for at in group.rows.iter().take(left) {
                body.push(self.table_row(db, *at, &columns, cx));
            }

            left = left.saturating_sub(group.rows.len());
        }

        let all: Vec<usize> = db.base.shown(db.view());
        let sums = columns.iter().map(|field| {
            div()
                .flex_shrink_0()
                .w(px(width_of(field)))
                .px(px(9.))
                .truncate()
                .text_right()
                .child(db.base.summary(field, &all))
        });

        div()
            .id("db-table")
            .flex_1()
            .min_h_0()
            .overflow_scroll()
            .child(
                div()
                    .min_w(px(wide))
                    .flex()
                    .flex_col()
                    .child(self.table_head(db, &columns, cx))
                    .children(body)
                    .when(more > 0, |this| {
                        this.child(
                            div().p_3().flex().child(
                                self.button("db-more-rows", format!("Show more ({more})"), false)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(db) = this.db_mut() {
                                            db.limit += ROWS;
                                        }

                                        cx.notify();
                                    })),
                            ),
                        )
                    })
                    .when(!grouped, |this| {
                        this.child(
                            div()
                                .id("db-row-add")
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_2()
                                .h(px(ROW))
                                .pl(px(LEAD + 9.))
                                .cursor_pointer()
                                .text_size(px(13.))
                                .text_color(rgb(look.ink3))
                                .hover(move |style| style.bg(rgba(look.fill)))
                                .child(self.icon("icons/plus.svg", 13., look.ink3))
                                .child("New row")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_row("", false, window, cx);
                                })),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .py_2()
                            .text_size(px(11.5))
                            .text_color(rgb(look.ink3))
                            .child(div().w(px(LEAD)).flex_shrink_0())
                            .children(sums),
                    ),
            )
            .into_any_element()
    }

    /// A row as a card: its title, and the other fields that say something.
    fn db_card(&self, db: &Db, at: usize, skip: Option<u32>, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let row = &db.base.rows[at];
        let id = row.id;
        let title = db.base.title(row);
        let title = if title.is_empty() { "Untitled" } else { title }.to_owned();
        let ghost = SharedString::from(title.clone());
        let values: Vec<AnyElement> = db
            .columns()
            .into_iter()
            .skip(1)
            .filter(|field| Some(field.id) != skip)
            .filter_map(|field| {
                let value = db.base.value(id, field.id);

                (!value.is_empty()).then(|| {
                    let named = matches!(field.kind, FieldKind::Checkbox | FieldKind::Number);

                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(rgb(look.ink2))
                        .when(named, |this| {
                            this.child(div().flex_shrink_0().child(field.name.clone()))
                        })
                        .child(div().min_w_0().child(self.value(field, value)))
                        .into_any_element()
                })
            })
            .collect();

        rounded_px(div(), 10.)
            .id(("db-card", id as usize))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(6.))
            .p(px(11.))
            .cursor_pointer()
            .bg(rgb(look.raise))
            .border_1()
            .border_color(rgba(look.line2))
            .hover(move |style| style.border_color(rgba((look.accent << 8) | 0x88)))
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .line_clamp(3)
                    .child(title),
            )
            .children(values)
            .on_click(cx.listener(move |this, _, window, cx| this.open_row(id, window, cx)))
            .on_drag(Card(id), move |_, offset, _, cx| {
                let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                cx.new(|_| ghost)
            })
            .into_any_element()
    }

    fn columns_view(&self, db: &Db, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let Some(field) = db.grouped().map(|field| field.id) else {
            return self.empty(
                "icons/kanban.svg",
                "Which columns?",
                "Choose the field to group by, with the button above",
                None,
            );
        };
        let columns: Vec<AnyElement> = db
            .base
            .groups(db.view())
            .into_iter()
            .enumerate()
            .map(|(index, group)| {
                let (value, dropped) = (group.value.clone(), group.value.clone());
                let count = group.rows.len();
                let cards: Vec<AnyElement> = group
                    .rows
                    .iter()
                    .take(db.limit)
                    .map(|at| self.db_card(db, *at, Some(field), cx))
                    .collect();

                rounded_px(div(), 12.)
                    .id(("db-column", index))
                    .w(px(258.))
                    .max_h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .p_2()
                    .bg(rgba(look.fill))
                    .drag_over::<Card>(move |style, _, _, _| style.bg(rgba(look.selected)))
                    .on_drop(cx.listener(move |this, card: &Card, _, cx| {
                        this.set_cell(card.0, field, &dropped, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .px_1()
                            .pb_2()
                            .child(if group.value.is_empty() {
                                self.dim("None")
                            } else {
                                self.choice_chip(&group.value, group.color)
                            })
                            .child(self.dim(count.to_string()).flex_1())
                            .child(
                                self.icon_button(
                                    format!("column-new-{index}"),
                                    "icons/plus.svg",
                                    "New here",
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.add_row(&value, true, window, cx);
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id(("db-cards", index))
                            .min_h(px(40.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .children(cards),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .id("db-columns")
            .flex_1()
            .min_h_0()
            .overflow_x_scroll()
            .flex()
            .items_start()
            .gap_3()
            .px_4()
            .pb_4()
            .children(columns)
            .into_any_element()
    }

    fn gallery_view(&self, db: &Db, cx: &mut Context<Self>) -> AnyElement {
        let rows = db.base.shown(db.view());
        let cards: Vec<AnyElement> = rows
            .iter()
            .take(db.limit)
            .map(|at| {
                div()
                    .w(px(224.))
                    .child(self.db_card(db, *at, None, cx))
                    .into_any_element()
            })
            .collect();

        div()
            .id("db-gallery")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_4()
            .pb_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .children(cards),
            )
            .into_any_element()
    }

    pub(super) fn db_body(&self, form: &NoteForm, db: &Db, cx: &mut Context<Self>) -> AnyElement {
        let content = match db.view().layout {
            Layout::Table => self.table_view(db, cx),
            Layout::Board => self.columns_view(db, cx),
            Layout::Gallery => self.gallery_view(db, cx),
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .px_6()
                    .pt_5()
                    .pb_1()
                    .child(form.title.clone()),
            )
            .child(self.db_bar(db, cx))
            .children(self.filter_bar(db, cx))
            .child(content)
            .into_any_element()
    }

    /// The open row, in a window over the rest.
    pub(super) fn row_window(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.look;
        let db = self.db()?;
        let (row, areas) = db.row.as_ref()?;
        let row = *row;
        let fields: Vec<AnyElement> = db
            .base
            .fields
            .iter()
            .map(|field| {
                let id = field.id;
                let area = areas
                    .iter()
                    .find(|(of, _)| *of == id)
                    .map(|(_, area)| area.clone());
                let open = db.open == Some(Menu::Cell(row, id, true));

                div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .w(px(130.))
                            .h(px(30.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.icon(kind_icon(field.kind), 13., look.ink3))
                            .child(self.dim(field.name.clone()).truncate()),
                    )
                    .child(match area {
                        Some(area) => self.boxed(area).into_any_element(),
                        None => rounded_px(div(), 7.)
                            .id(("row-value", id as usize))
                            .flex_1()
                            .min_w_0()
                            .min_h(px(30.))
                            .flex()
                            .items_center()
                            .px(px(9.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .hover(move |style| style.bg(rgba(look.fill2)))
                            .child(self.value(field, db.base.value(row, id)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_cell(row, id, true, window, cx);
                            }))
                            .when(open, |this| this.child(self.cell_menu(db, row, field, cx)))
                            .into_any_element(),
                    })
                    .into_any_element()
            })
            .collect();

        Some(
            self.dialog_box(
                "Row",
                db.base
                    .row(row)
                    .map_or("", |row| db.base.title(row))
                    .to_owned(),
                520.,
                cx,
            )
            .child(
                div()
                    .id("row-fields")
                    .max_h(px(460.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .children(fields),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px_4()
                    .pb_4()
                    .child(
                        self.danger_button("row-delete", "Delete")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask(Confirm::DropRow(row), window, cx);
                            })),
                    )
                    .child(self.button("row-done", "Done", true).on_click(cx.listener(
                        |this, _, window, cx| {
                            if let Some(db) = this.db_mut() {
                                db.row = None;
                            }

                            window.focus(&this.focus_handle, cx);
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element(),
        )
    }

    /// Close the open row: `false` when there was none.
    pub(super) fn close_row(&mut self) -> bool {
        self.db_mut().is_some_and(|db| db.row.take().is_some())
    }
}

/// A web address, also when it was written without `https://`.
fn web(address: &str) -> String {
    if address.contains("://") || address.starts_with("mailto:") {
        address.to_owned()
    } else {
        format!("https://{address}")
    }
}

fn width_of(field: &Field) -> f32 {
    if field.width == 0 {
        WIDTH
    } else {
        f32::from(field.width)
    }
}

fn next_color(base: &mut Database, field: u32, at: usize) {
    const COLORS: [Color; 9] = [
        Color::Gray,
        Color::Blue,
        Color::Green,
        Color::Orange,
        Color::Purple,
        Color::Pink,
        Color::Teal,
        Color::Yellow,
        Color::Red,
    ];

    if let Some(choice) = base
        .field_mut(field)
        .and_then(|field| field.choices.get_mut(at))
    {
        let now = COLORS.iter().position(|color| *color == choice.color);

        choice.color = COLORS[now.map_or(0, |now| (now + 1) % COLORS.len())];
    }
}

/// `2026-12-24`, `today`, `tomorrow 9am`: the day of it.
fn typed_date(text: &str) -> Option<String> {
    if is_date(text) {
        return Some(text.to_owned());
    }

    if text.eq_ignore_ascii_case("today") {
        return Some(super::when::day(now_secs()));
    }

    let text = if text.eq_ignore_ascii_case("tomorrow") {
        "tomorrow 12:00"
    } else {
        text
    };

    super::when::parse(text, now_secs()).map(super::when::day)
}

/// What the bar under a database says.
pub(super) fn count_text(form: &NoteForm, cx: &App) -> String {
    use super::notes::Data;

    match &form.data {
        Some(Data::Db(db)) => match db.count() {
            1 => "1 row".to_owned(),
            count => format!("{count} rows"),
        },
        Some(Data::Board(board)) => board.count_text(),
        Some(Data::Broken(_)) => NoteKind::label(form.note.kind).to_owned(),
        None => {
            let note = form.note(cx);

            format!("{} words", note.words().split_whitespace().count())
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_start_on_the_right_day() {
        // 1 December 2026 is a Tuesday, 1 February 2028 one too, in a leap year.
        assert_eq!(month_shape(2026, 12), (31, 2));
        assert_eq!(month_shape(2028, 2), (29, 2));
        assert_eq!(month_shape(2100, 2).0, 28);
        assert_eq!(month_of("2026-12-24"), Some((2026, 12)));
        assert_eq!(month_of("2026-13-24"), None);
        assert_eq!(month_of(""), None);
    }

    #[test]
    fn a_choice_goes_in_and_out() {
        assert_eq!(toggled("", "a"), "a");
        assert_eq!(toggled("a, b", "c"), "a, b, c");
        assert_eq!(toggled("a, b", "a"), "b");
        assert_eq!(web("example.org"), "https://example.org");
        assert_eq!(web("http://a.b"), "http://a.b");
    }
}

// endregion: --- Tests
