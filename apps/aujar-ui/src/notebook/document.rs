//! The open document as blocks: each has a text field of its own, and is stored as Markdown
//! ([`aujar_vault::notes::blocks`]). This file is what the keys and the menus do to them;
//! `page` draws them.

use super::Notebook;
use crate::{
    text_area::{TextArea, TextAreaEvent, TextAreaStyle},
    theme::MONO,
};
use aujar_vault::notes::{
    Note, NoteKind,
    blocks::{self, Block, Kind, Tone},
    files, layout, pictures,
    shape::{Align, Shape},
};
use gpui::{
    App, Bounds, ClipboardEntry, ClipboardItem, Context, Entity, EntityId, Focusable, FontWeight,
    ImageFormat, KeyDownEvent, PathPromptOptions, Pixels, TextAlign, Window, prelude::*, px, rgb,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

/// Undo steps kept.
const UNDO: usize = 200;
/// Letters typed with shorter pauses are one step.
const PAUSE: Duration = Duration::from_millis(900);
/// The deepest a list goes.
const DEEPEST: u8 = 6;
const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// A block on screen.
pub(super) struct Piece {
    pub(super) kind: Kind,
    pub(super) indent: u8,
    /// Its text; the caption of a picture.
    pub(super) area: Entity<TextArea>,
    /// Of a table, the header first.
    pub(super) cells: Vec<Vec<Entity<TextArea>>>,
    pub(super) shape: Shape,
}

impl Piece {
    /// Of a table: its cells without their words, for what is asked of its shape.
    pub(super) fn bare(&self) -> Block {
        Block {
            kind: self.kind.clone(),
            indent: self.indent,
            rows: self
                .cells
                .iter()
                .map(|row| vec![String::new(); row.len()])
                .collect(),
            shape: self.shape.clone(),
            ..Block::default()
        }
    }
}

/// What is open at a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Open {
    /// What to do with the block.
    Block(usize),
    /// The language of its code.
    Language(usize),
    /// What the selected text's block turns into.
    Turn(usize),
    /// How the words of the cells picked look, or where they are in their column.
    CellWords,
    CellAlign,
    /// What the cells picked come to.
    CellSum,
    /// The menu of a right click: see [`Doc::clicked`].
    Context,
    /// How a picture stands among the words, opened at [`Doc::clicked`].
    Arrange,
}

/// Where a line of a table or a picture was last drawn: its block, whether it is a column
/// (or, of a picture, all of the page's width), and which one.
pub(super) type Laid = Rc<RefCell<HashMap<(usize, bool, usize), Bounds<Pixels>>>>;

pub(super) struct Doc {
    pub(super) pieces: Vec<Piece>,
    /// Whole blocks picked: where that began, and where it goes to.
    pub(super) picked: Option<(usize, usize)>,
    /// The mouse went down on what was picked already.
    pub(super) again: bool,
    /// The mouse went down in this one, and may drag over others.
    pub(super) from: Option<usize>,
    pub(super) open: Option<Open>,
    /// The last right click.
    pub(super) clicked: Option<super::context::Clicked>,
    /// The menu open beside the block's menu.
    pub(super) side: Option<super::handle::Side>,
    /// How large a table the mouse is on in that menu.
    pub(super) size: (usize, usize),
    /// Cells of a table that are picked.
    pub(super) cells: Option<super::grid::Cells>,
    /// The mouse went down in this cell: its block, row and column.
    pub(super) cell_from: Option<(usize, usize, usize)>,
    /// The mouse is on the button that deletes the cells picked.
    pub(super) doomed: bool,
    pub(super) laid: Laid,
    pub(super) heights: super::flow::Heights,
    /// Headings whose text is folded away.
    pub(super) folded: HashSet<EntityId>,
    /// The last field that had the focus.
    pub(super) active: EntityId,
    undo: Vec<Vec<Block>>,
    redo: Vec<Vec<Block>>,
    /// The blocks after the last step.
    now: Vec<Block>,
    /// The field typed in last, and when.
    typing: Option<(EntityId, Instant)>,
}

/// Where a field is: its block, and its row and column in a table.
type Spot = (usize, Option<(usize, usize)>);

impl Doc {
    pub(super) fn blocks(&self, cx: &App) -> Vec<Block> {
        let read = |area: &Entity<TextArea>| area.read(cx).text().to_owned();

        self.pieces
            .iter()
            .map(|piece| Block {
                kind: piece.kind.clone(),
                indent: piece.indent,
                text: read(&piece.area),
                rows: piece
                    .cells
                    .iter()
                    .map(|row| row.iter().map(read).collect())
                    .collect(),
                shape: piece.shape.clone(),
            })
            .collect()
    }

    pub(super) fn text(&self, cx: &App) -> String {
        blocks::write(&self.blocks(cx))
    }

    pub(super) fn fields(&self) -> impl Iterator<Item = &Entity<TextArea>> {
        self.pieces
            .iter()
            .flat_map(|piece| std::iter::once(&piece.area).chain(piece.cells.iter().flatten()))
    }

    pub(super) fn spot(&self, id: EntityId) -> Option<Spot> {
        self.pieces.iter().enumerate().find_map(|(at, piece)| {
            if piece.area.entity_id() == id {
                return Some((at, None));
            }

            piece.cells.iter().enumerate().find_map(|(row, cells)| {
                let column = cells.iter().position(|cell| cell.entity_id() == id)?;

                Some((at, Some((row, column))))
            })
        })
    }

    /// The field that is, or was last, typed in.
    pub(super) fn field(&self) -> Option<&Entity<TextArea>> {
        self.fields()
            .find(|area| area.entity_id() == self.active)
            .or_else(|| self.fields().next())
    }

    /// The block typed in.
    pub(super) fn at(&self) -> usize {
        self.spot(self.active).map_or(0, |(at, _)| at)
    }

    /// The blocks under the heading at `at`, down to the next one that is as high.
    pub(super) fn under(&self, at: usize) -> std::ops::Range<usize> {
        let Some(Kind::Heading(level)) = self.pieces.get(at).map(|piece| &piece.kind) else {
            return at..at;
        };
        let count = self.pieces[at + 1..]
            .iter()
            .take_while(|piece| !matches!(piece.kind, Kind::Heading(other) if other <= *level))
            .count();

        at + 1..at + 1 + count
    }

    pub(super) fn is_folded(&self, at: usize) -> bool {
        self.pieces
            .get(at)
            .is_some_and(|piece| self.folded.contains(&piece.area.entity_id()))
    }

    /// Which blocks are folded away.
    pub(super) fn hidden(&self) -> Vec<bool> {
        let mut hidden = vec![false; self.pieces.len()];

        if !self.folded.is_empty() {
            for at in 0..self.pieces.len() {
                if self.is_folded(at) {
                    hidden[self.under(at)].fill(true);
                }
            }
        }

        hidden
    }

    /// Unfold what the block at `at` is in.
    pub(super) fn reveal(&mut self, at: usize) {
        if self.folded.is_empty() {
            return;
        }

        for heading in 0..at {
            if self.is_folded(heading) && self.under(heading).contains(&at) {
                let id = self.pieces[heading].area.entity_id();

                self.folded.remove(&id);
            }
        }
    }

    /// The blocks as they are now belong to the last step.
    pub(super) fn settle(&mut self, cx: &App) {
        self.now = self.blocks(cx);
    }

    /// The first and the last picked block.
    pub(super) fn range(&self) -> Option<(usize, usize)> {
        let (a, b) = self.picked?;
        let last = self.pieces.len().checked_sub(1)?;

        Some((a.min(b).min(last), a.max(b).min(last)))
    }
}

/// What a file is called in the text and on screen.
fn side_of(align: Align) -> TextAlign {
    match align {
        Align::Auto | Align::Left => TextAlign::Left,
        Align::Center => TextAlign::Center,
        Align::Right => TextAlign::Right,
    }
}

pub(super) fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

pub(super) fn is_picture(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| PICTURES.contains(&extension.to_lowercase().as_str()))
}

/// The picture on the clipboard, and its file name's extension.
pub(super) fn picture(item: &ClipboardItem) -> Option<(Vec<u8>, &'static str)> {
    item.entries().iter().find_map(|entry| {
        let ClipboardEntry::Image(image) = entry else {
            return None;
        };
        let extension = match image.format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Svg => "svg",
            _ => return None,
        };

        Some((image.bytes.clone(), extension))
    })
}

/// What Enter makes under a block.
fn next_kind(kind: &Kind) -> Kind {
    match kind {
        Kind::Bullet => Kind::Bullet,
        Kind::Number(number) => Kind::Number(number.saturating_add(1)),
        Kind::Todo(_) => Kind::Todo(false),
        _ => Kind::Text,
    }
}

impl Notebook {
    pub(super) fn doc(&self) -> Option<&Doc> {
        match &self.form {
            Some(form) => form.doc.as_ref(),
            None => self.reading_doc(),
        }
    }

    pub(super) fn doc_mut(&mut self) -> Option<&mut Doc> {
        if self.form.is_none() {
            return self.reading_doc_mut();
        }

        self.form.as_mut()?.doc.as_mut()
    }

    fn look_of(&self, kind: &Kind, cell: bool, cx: &App) -> TextAreaStyle {
        let (size, weight) = match kind {
            Kind::Heading(1) => (27., FontWeight::SEMIBOLD),
            Kind::Heading(2) => (22., FontWeight::SEMIBOLD),
            Kind::Heading(3) => (18.5, FontWeight::SEMIBOLD),
            Kind::Heading(4) => (16.5, FontWeight::SEMIBOLD),
            Kind::Heading(_) => (15., FontWeight::BOLD),
            Kind::Code(_) | Kind::Math | Kind::File { .. } => (13., FontWeight::NORMAL),
            Kind::Table if !cell => (13., FontWeight::NORMAL),
            _ if cell => (14., FontWeight::NORMAL),
            _ => (15.5, FontWeight::NORMAL),
        };
        let size = size * self.letters();
        let mut style = self.look.text_style(size, weight, cx);

        if let Kind::Code(_) | Kind::Math = kind {
            style.font_family = MONO.into();
        }

        if !cell && matches!(kind, Kind::File { .. } | Kind::Table) {
            style.text = rgb(self.look.ink2).into();
        }

        if let Kind::Heading(_) = kind {
            style.line_height = px((size * 1.35).round());
        }

        style
    }

    /// Make the block's field look like what it is.
    fn dress(&self, piece: &Piece, only: bool, cx: &mut Context<Self>) {
        let style = self.look_of(&piece.kind, false, cx);
        let (placeholder, quiet) = match &piece.kind {
            Kind::Heading(level) => (format!("Heading {level}"), false),
            Kind::Bullet | Kind::Number(_) => ("List item".to_owned(), true),
            Kind::Todo(_) => ("To-do".to_owned(), true),
            Kind::Quote => ("Quote".to_owned(), false),
            Kind::Callout(_) => ("Good to know\u{2026}".to_owned(), false),
            Kind::Code(language) if language == super::plot::CODE => ("y = x^2".to_owned(), false),
            Kind::Code(_) => ("Code".to_owned(), false),
            Kind::Math => ("e = mc^2".to_owned(), false),
            Kind::File { .. } | Kind::Table => ("Caption".to_owned(), true),
            _ if only => ("Write, or type / for more".to_owned(), false),
            _ => ("Type / for more".to_owned(), true),
        };
        let code = match &piece.kind {
            Kind::Code(language) => Some(language.clone()),
            Kind::Math => Some("text".to_owned()),
            _ => None,
        };
        let breaks = piece.kind.keeps_lines();
        let align = if piece.kind.can_align() {
            side_of(piece.shape.align)
        } else {
            TextAlign::Left
        };

        piece.area.update(cx, |area, cx| {
            area.set_look(style, placeholder, code, breaks, quiet, cx);
            area.set_align(align, cx);
        });
    }

    fn piece(&self, block: &Block, window: &mut Window, cx: &mut Context<Self>) -> Piece {
        let ink = self.look.rich_ink();
        // Of a cell: whether it is a header, and where its words are.
        let field = |text: &str,
                     cell: Option<(bool, Align)>,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            let mut style = self.look_of(&block.kind, cell.is_some(), cx);
            let align = cell.map_or(Align::Auto, |(_, align)| align);

            if let Some((header, _)) = cell {
                style.line_height = px((21. * self.letters()).round());

                if header {
                    style.font_weight = FontWeight::SEMIBOLD;
                }
            }

            let area = cx.new(|cx| {
                TextArea::new(text, style, cx)
                    .editable(true)
                    .rich(ink)
                    .part()
                    .hugging(matches!(align, Align::Center | Align::Right))
            });

            if cell.is_some() {
                area.update(cx, |area, cx| {
                    area.set_align(side_of(align), cx);

                    if block.shape.cut {
                        area.set_cut(true, cx);
                    }
                });
            }

            cx.subscribe_in(&area, window, Self::on_field).detach();
            area
        };
        let area = field(&block.text, None, window, cx);
        let shape = &block.shape;
        let cells = block
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                row.iter()
                    .enumerate()
                    .map(|(c, text)| {
                        let header = (r == 0 && !shape.no_header) || (c == 0 && shape.side);
                        let align = shape.aligns.get(c).copied().unwrap_or_default();

                        field(text, Some((header, align)), window, cx)
                    })
                    .collect()
            })
            .collect();
        let piece = Piece {
            kind: block.kind.clone(),
            indent: block.indent,
            area,
            cells,
            shape: block.shape.clone(),
        };

        self.dress(&piece, false, cx);
        piece
    }

    /// Letters of another size in all blocks.
    pub(super) fn dress_all(&self, cx: &mut Context<Self>) {
        for piece in self.doc().into_iter().flat_map(|doc| &doc.pieces) {
            self.dress(piece, false, cx);

            let mut style = self.look_of(&piece.kind, true, cx);

            style.line_height = px((21. * self.letters()).round());

            for (row, cells) in piece.cells.iter().enumerate() {
                let mut style = style.clone();

                if row == 0 && !piece.shape.no_header {
                    style.font_weight = FontWeight::SEMIBOLD;
                }

                for area in cells {
                    area.update(cx, |area, cx| {
                        area.set_look(style.clone(), "", None, false, true, cx);
                    });
                }
            }
        }
    }

    /// The document of a note's text. Its checklist becomes to-dos in it.
    pub(super) fn make_doc(
        &self,
        note: &Note,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Doc> {
        if note.kind != NoteKind::Document {
            return None;
        }

        let mut blocks = blocks::parse(&note.text);

        blocks.extend(
            note.checks
                .iter()
                .map(|check| Block::new(Kind::Todo(check.done), check.text.as_str())),
        );

        self.doc_of(blocks, window, cx)
    }

    /// The document of these blocks.
    pub(super) fn doc_of(
        &self,
        mut blocks: Vec<Block>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Doc> {
        if blocks.is_empty() {
            blocks.push(Block::default());
        }

        let pieces: Vec<Piece> = blocks
            .iter()
            .map(|block| self.piece(block, window, cx))
            .collect();

        if let [only] = pieces.as_slice()
            && only.kind == Kind::Text
        {
            self.dress(only, true, cx);
        }

        Some(Doc {
            active: pieces.first()?.area.entity_id(),
            pieces,
            picked: None,
            again: false,
            from: None,
            open: None,
            clicked: None,
            side: None,
            size: (0, 0),
            cells: None,
            cell_from: None,
            doomed: false,
            laid: Laid::default(),
            heights: super::flow::Heights::default(),
            folded: HashSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            now: blocks,
            typing: None,
        })
    }

    /// Show these blocks. Fields whose block stays the same are kept, with their caret.
    pub(super) fn show_blocks(
        &mut self,
        mut blocks: Vec<Block>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if blocks.is_empty() {
            blocks.push(Block::default());
        }

        let Some(doc) = self.doc_mut() else {
            return;
        };
        let old = doc.blocks(cx);
        let mut pieces = std::mem::take(&mut doc.pieces);
        let same = |(a, b): &(&Block, &Block)| a == b;
        let head = old.iter().zip(&blocks).take_while(same).count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(blocks[head..].iter().rev())
            .take_while(same)
            .count();
        let made: Vec<Piece> = blocks[head..blocks.len() - tail]
            .iter()
            .map(|block| self.piece(block, window, cx))
            .collect();

        pieces.splice(head..old.len() - tail, made);

        if let Some(doc) = self.doc_mut() {
            doc.pieces = pieces;
            doc.picked = None;
            doc.open = None;
            doc.cells = None;

            if doc.spot(doc.active).is_none()
                && let Some(piece) = doc.pieces.get(head).or(doc.pieces.last())
            {
                doc.active = piece.area.entity_id();
            }
        }
    }

    /// Replace the blocks `from..to`; returns where they end now.
    pub(super) fn put_blocks(
        &mut self,
        range: std::ops::Range<usize>,
        blocks: &[Block],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let made: Vec<Piece> = blocks
            .iter()
            .map(|block| self.piece(block, window, cx))
            .collect();
        let end = range.start + made.len();

        if let Some(doc) = self.doc_mut() {
            let columns = |at: Option<usize>| {
                at.and_then(|at| doc.pieces.get(at))
                    .map_or(0, |piece| piece.shape.columns)
            };
            let around = columns(range.start.checked_sub(1));
            let mut made = made;

            // What comes between blocks in columns is in them too.
            if around > 1 && around == columns(Some(range.end)) {
                for piece in &mut made {
                    piece.shape.columns = around;
                }
            }

            doc.pieces.splice(range, made);
        }

        // There is always somewhere to write.
        if self.doc().is_some_and(|doc| doc.pieces.is_empty()) {
            let empty = self.piece(&Block::default(), window, cx);

            self.dress(&empty, true, cx);

            if let Some(doc) = self.doc_mut() {
                doc.pieces.push(empty);
            }
        }

        end
    }

    /// The document changed: a step to undo, and saved soon. Letters typed in a row in one
    /// field are one step.
    pub(super) fn doc_changed(&mut self, typed: Option<EntityId>, cx: &mut Context<Self>) {
        if self.doc().is_none() {
            return;
        }

        // Drawn next, it is as it was: see `undo_locked`.
        if self.reader.is_some() {
            self.untouched = true;
            cx.notify();
            return;
        }

        // Answers that follow the edit are in its step.
        self.work_out(true, cx);

        let Some(doc) = self.doc_mut() else {
            return;
        };
        let now = doc.blocks(cx);

        if now != doc.now {
            let joins = typed.is_some()
                && doc
                    .typing
                    .is_some_and(|(id, at)| Some(id) == typed && at.elapsed() < PAUSE);
            let before = std::mem::replace(&mut doc.now, now);

            if !joins {
                doc.undo.push(before);

                if doc.undo.len() > UNDO {
                    doc.undo.remove(0);
                }
            }

            doc.redo.clear();
        }

        doc.typing = typed.map(|id| (id, Instant::now()));
        self.note_changed(cx);
    }

    pub(super) fn doc_step(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let (from, to) = if again {
            (&mut doc.redo, &mut doc.undo)
        } else {
            (&mut doc.undo, &mut doc.redo)
        };
        let Some(blocks) = from.pop() else {
            return;
        };
        // The caret goes to the first block that differs.
        let at = blocks
            .iter()
            .zip(&doc.now)
            .take_while(|(a, b)| a == b)
            .count()
            .min(blocks.len().saturating_sub(1));

        to.push(std::mem::replace(&mut doc.now, blocks.clone()));
        doc.typing = None;
        self.show_blocks(blocks, window, cx);
        self.work_out(false, cx);
        self.enter(at, true, None, window, cx);
        self.note_changed(cx);
    }

    // ---- Going around ----------------------------------------------------------------------

    pub(super) fn focus_area(
        &mut self,
        area: &Entity<TextArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.doc_mut() {
            doc.active = area.entity_id();
            doc.picked = None;
            doc.cells = None;

            if let Some((at, _)) = doc.spot(area.entity_id()) {
                doc.reveal(at);
            }
        }

        window.focus(&area.focus_handle(cx), cx);
        self.center_caret(window, cx);
        cx.notify();
    }

    /// Put the caret into block `at`: at its end (`back`) or its start, or as far right as `x`.
    /// A block without text is picked.
    pub(super) fn enter(
        &mut self,
        at: usize,
        back: bool,
        x: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(piece) = self.doc().and_then(|doc| doc.pieces.get(at)) else {
            return;
        };
        let area = if piece.kind == Kind::Table {
            let row = if back {
                piece.cells.last()
            } else {
                piece.cells.first()
            };

            row.and_then(|row| {
                if back && x.is_none() {
                    row.last()
                } else {
                    row.first()
                }
            })
            .cloned()
        } else {
            piece.kind.has_text().then(|| piece.area.clone())
        };

        match area {
            Some(area) => {
                area.update(cx, |area, cx| area.enter(back, x, cx));
                self.focus_area(&area, window, cx);
            }
            None => self.pick(at, at, window, cx),
        }
    }

    pub(super) fn put_caret(
        &mut self,
        at: usize,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(area) = self
            .doc()
            .and_then(|doc| doc.pieces.get(at))
            .map(|piece| piece.area.clone())
        {
            area.update(cx, |area, cx| area.put_caret(offset, cx));
            self.focus_area(&area, window, cx);
        }
    }

    /// Pick whole blocks. The window gets the keys then.
    pub(super) fn pick(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.doc_mut() {
            let last = doc.pieces.len().saturating_sub(1);

            doc.picked = Some((from.min(last), to.min(last)));
            doc.open = None;
            doc.cells = None;
        }

        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The caret goes out of a field.
    fn leave(
        &mut self,
        (at, cell): Spot,
        (back, row, extend): (bool, bool, bool),
        x: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc() else {
            return;
        };
        let count = doc.pieces.len();

        if let Some((r, c)) = cell {
            let cells = &doc.pieces[at].cells;
            let columns = cells[0].len();
            let index = r * columns + c;
            let step = if row { columns } else { 1 };
            let next = if back {
                index.checked_sub(step)
            } else {
                Some(index + step).filter(|index| *index < cells.len() * columns)
            };

            // Merged cells are one: past those that have no words of their own.
            let bare = doc.pieces[at].bare();
            let mut next = next;

            while let Some(index) = next {
                let (r, c) = (index / columns, index % columns);
                let covered = bare
                    .merged_at(r, c)
                    .is_some_and(|area| (area.row, area.column) != (r, c));

                if !covered {
                    break;
                }

                next = if back {
                    index.checked_sub(step)
                } else {
                    Some(index + step).filter(|index| *index < cells.len() * columns)
                };
            }

            if let Some(next) = next {
                let area = cells[next / columns][next % columns].clone();

                area.update(cx, |area, cx| area.enter(back, x.filter(|_| row), cx));
                self.focus_area(&area, window, cx);
                return;
            }
        }

        if extend {
            let to = if back {
                at.saturating_sub(1)
            } else {
                (at + 1).min(count - 1)
            };

            self.pick(at, to, window, cx);
        } else if !back && at + 1 < count {
            self.enter(at + 1, false, x.filter(|_| row), window, cx);
        } else if back && at > 0 {
            self.enter(at - 1, true, x.filter(|_| row), window, cx);
        } else if back {
            if let Some(form) = &self.form {
                window.focus(&form.title.focus_handle(cx), cx);
            }
        } else {
            self.write_on(window, cx);
        }

        cx.notify();
    }

    /// Go on at the end of the document, in a new block when the last one is no plain text.
    pub(super) fn write_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_fixed() {
            return;
        }

        let Some(last) = self.doc().and_then(|doc| doc.pieces.len().checked_sub(1)) else {
            return;
        };
        let plain = self.doc().is_some_and(|doc| {
            let piece = &doc.pieces[last];

            piece.kind == Kind::Text
                || (piece.kind.is_list() && piece.area.read(cx).text().is_empty())
        });

        if plain {
            self.enter(last, true, None, window, cx);
        } else {
            self.put_blocks(last + 1..last + 1, &[Block::default()], window, cx);
            self.enter(last + 1, false, None, window, cx);
        }
    }

    // ---- What typing does ------------------------------------------------------------------

    /// An event of one of the document's fields; `false` when it is not one.
    pub(super) fn doc_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let id = area.entity_id();
        let Some(spot) = self.doc().and_then(|doc| doc.spot(id)) else {
            return false;
        };

        match event {
            TextAreaEvent::Changed => {
                if let Some(doc) = self.doc_mut() {
                    doc.active = id;
                    doc.picked = None;
                    doc.open = None;
                }

                // Its own step, so that Ctrl+Z gives the marks back.
                self.doc_changed(Some(id), cx);

                if spot.1.is_none() && self.convert(spot.0, window, cx) {
                    self.doc_changed(None, cx);
                }

                self.look_for_slash(area, cx);
                self.look_again(false, cx);
                self.center_caret(window, cx);
                cx.notify();
            }
            TextAreaEvent::Split => match spot {
                (at, Some((row, column))) => self.under_cell(at, row, column, window, cx),
                (at, None) => self.split(at, window, cx),
            },
            TextAreaEvent::Join { next } => self.join(spot, *next, window, cx),
            TextAreaEvent::Leave { back, row, extend } => {
                let x = area.read(cx).caret_point().map(|caret| caret.x);

                self.leave(spot, (*back, *row, *extend), x, window, cx);
            }
            TextAreaEvent::All => {
                let last = self.doc().map_or(0, |doc| doc.pieces.len() - 1);

                self.pick(0, last, window, cx);
            }
            TextAreaEvent::Undo { again } => self.doc_step(*again, window, cx),
            TextAreaEvent::Paste => self.paste(spot, window, cx),
            _ => return false,
        }

        true
    }

    /// `# `, `- `, `[] ` at the start of a paragraph, and `---` in it, make another block.
    fn convert(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(piece) = self.doc().and_then(|doc| doc.pieces.get(at)) else {
            return false;
        };

        if !matches!(piece.kind, Kind::Text | Kind::Bullet) {
            return false;
        }

        let area = piece.area.read(cx);
        let start = area.text()[..area.caret_offset()].to_owned();
        let bullet = piece.kind == Kind::Bullet;

        if !bullet && area.text() == "---" {
            self.put_blocks(
                at..at + 1,
                &[Block::new(Kind::Rule, ""), Block::default()],
                window,
                cx,
            );
            self.enter(at + 1, false, None, window, cx);
            return true;
        }

        let Some(block) = Block::typed(&start) else {
            return false;
        };

        // `- [] ` is a to-do; nothing else inside a list is.
        if bullet && !matches!(block.kind, Kind::Todo(_)) {
            return false;
        }

        let rest = area.text()[start.len()..].to_owned();
        let area = piece.area.clone();

        area.update(cx, |area, cx| {
            area.set_text(rest, cx);
            area.put_caret(0, cx);
        });
        self.set_kind(at, block.kind, cx);
        true
    }

    fn set_kind(&mut self, at: usize, kind: Kind, cx: &mut Context<Self>) {
        if let Some(piece) = self.doc_mut().and_then(|doc| doc.pieces.get_mut(at)) {
            if kind.is_list() != piece.kind.is_list() {
                piece.indent = 0;
            }

            if !kind.can_align() {
                piece.shape.align = Align::Auto;
            }

            piece.kind = kind;
        }

        if let Some(piece) = self.doc().and_then(|doc| doc.pieces.get(at)) {
            self.dress(piece, false, cx);
        }

        cx.notify();
    }

    /// Enter in a block.
    fn split(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(piece) = self.doc().and_then(|doc| doc.pieces.get(at)) else {
            return;
        };
        let (kind, indent, area) = (piece.kind.clone(), piece.indent, piece.area.clone());
        let align = piece.shape.align;
        let columns = piece.shape.columns;
        let text = area.read(cx).text().to_owned();

        if text.is_empty() && kind != Kind::Text {
            // Enter in an empty item goes one level out, then out of the list.
            if indent > 0 {
                self.indent(at..at + 1, true, cx);
            } else {
                self.set_kind(at, Kind::Text, cx);
            }

            self.doc_changed(None, cx);
            return;
        }

        if kind == Kind::Text
            && let Some(Kind::Code(language)) =
                Block::typed(&format!("{text}\n")).map(|block| block.kind)
        {
            area.update(cx, |area, cx| area.set_text("", cx));
            self.set_kind(at, Kind::Code(language), cx);
            self.doc_changed(None, cx);
            return;
        }

        let rest = area.update(cx, |area, cx| area.split_off(cx));
        let before = area.read(cx).text().is_empty();

        if before && !rest.is_empty() {
            // At the start of a block: an empty one comes before it.
            area.update(cx, |area, cx| {
                area.set_text(rest, cx);
                area.put_caret(0, cx);
            });

            let mut above = Block::new(if kind.is_list() { kind } else { Kind::Text }, "");

            above.indent = indent;
            above.shape.align = align;
            above.shape.columns = columns;
            self.put_blocks(at..at, &[above], window, cx);
            self.focus_area(&area, window, cx);
        } else {
            let mut block = Block::new(next_kind(&kind), rest);

            block.indent = indent;
            block.shape.align = align;
            block.shape.columns = columns;
            self.put_blocks(at + 1..at + 1, &[block], window, cx);
            self.put_caret(at + 1, 0, window, cx);
        }

        self.doc_changed(None, cx);
    }

    /// Enter in a table: the cell below, in a new row under the last.
    fn under_cell(
        &mut self,
        at: usize,
        row: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.doc().map_or(0, |doc| doc.pieces[at].cells.len());

        if row + 1 == rows {
            self.add_table_row(at, rows, window, cx);
        }

        if let Some(area) = self
            .doc()
            .and_then(|doc| doc.pieces[at].cells.get(row + 1)?.get(column))
            .cloned()
        {
            area.update(cx, |area, cx| area.enter(true, None, cx));
            self.focus_area(&area, window, cx);
        }
    }

    /// Backspace at the start of a block, or Delete at its end (`next`).
    fn join(&mut self, (at, cell): Spot, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc().filter(|_| cell.is_none()) else {
            return;
        };
        let piece = &doc.pieces[at];

        // A list item, a heading, a quote first becomes plain text.
        if !next && piece.kind != Kind::Text {
            if piece.kind.keeps_lines() && !piece.area.read(cx).text().is_empty() {
                return;
            }

            if piece.indent > 0 {
                self.indent(at..at + 1, true, cx);
            } else {
                self.set_kind(at, Kind::Text, cx);
            }

            self.doc_changed(None, cx);
            return;
        }

        let (first, second) = if next {
            (at, at + 1)
        } else if at > 0 {
            (at - 1, at)
        } else {
            return;
        };
        let Some(below) = doc.pieces.get(second) else {
            return;
        };
        let above = &doc.pieces[first];
        let (above_text, below_text) = (
            above.area.read(cx).text().to_owned(),
            below.area.read(cx).text().to_owned(),
        );

        if !below.kind.has_text() || !above.kind.has_text() {
            // Nothing to join with: the empty one goes, or the other is picked.
            if !next && below_text.is_empty() {
                self.put_blocks(second..second + 1, &[], window, cx);
                self.enter(first, true, None, window, cx);
                self.doc_changed(None, cx);
            } else {
                let other = if next { second } else { first };

                self.pick(other, other, window, cx);
            }

            return;
        }

        if above_text.is_empty() && above.kind == Kind::Text {
            self.put_blocks(first..second, &[], window, cx);
            self.put_caret(first, 0, window, cx);
        } else {
            let offset = above_text.len();
            let area = above.area.clone();

            area.update(cx, |area, cx| area.set_text(above_text + &below_text, cx));
            self.put_blocks(second..second + 1, &[], window, cx);
            self.put_caret(first, offset, window, cx);
        }

        self.doc_changed(None, cx);
    }

    /// Paste where the caret is, as Ctrl+V does, or only the text as it is.
    pub(super) fn paste_here(&mut self, plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((spot, area)) = self.doc().and_then(|doc| {
            let area = doc.field()?.clone();

            Some((doc.spot(area.entity_id())?, area))
        }) else {
            return;
        };

        window.focus(&area.focus_handle(cx), cx);

        // In code every line stays in it.
        let code = self
            .doc()
            .is_some_and(|doc| doc.pieces[spot.0].kind.keeps_lines());

        if !plain && !code {
            self.paste(spot, window, cx);
        } else if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            area.update(cx, |area, cx| area.insert(text.trim_end(), cx));
        }
    }

    /// Paste what is more than a few words: Markdown as blocks, pictures as files.
    fn paste(&mut self, (at, cell): Spot, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(text) = item.text() else {
            if let Some((bytes, extension)) = picture(&item) {
                let kept = files::keep(self.notes.path(), &format!("picture.{extension}"), &bytes);

                match kept {
                    Ok(path) => {
                        let block = Block::new(
                            Kind::File {
                                picture: true,
                                path,
                            },
                            "",
                        );

                        self.put_block(block, window, cx);
                    }
                    Err(error) => self.fail(format!("The picture was not kept: {error}")),
                }
            }

            cx.notify();
            return;
        };
        let Some(area) = self.doc().and_then(Doc::field).cloned() else {
            return;
        };
        let mut blocks = pictures::spread(blocks::parse(&text));
        let one = blocks.len() < 2 && blocks.iter().all(|block| block.kind == Kind::Text);

        if cell.is_some() || one {
            area.update(cx, |area, cx| area.insert(text.trim_end(), cx));
            return;
        }

        let web = self.keep_written_out(&mut blocks);
        let rest = area.update(cx, |area, cx| area.split_off(cx));
        let empty = area.read(cx).text().is_empty();
        let start = if empty { at } else { at + 1 };
        // The caret stays between what is pasted and what was after it.
        let offset = match blocks.last_mut() {
            Some(last) if last.kind.has_text() && !last.kind.keeps_lines() => {
                let offset = last.text.len();

                last.text.push_str(&rest);
                offset
            }
            _ => {
                blocks.push(Block::new(Kind::Text, rest));
                0
            }
        };
        let end = self.put_blocks(start..at + 1, &blocks, window, cx);

        self.put_caret(end - 1, offset, window, cx);
        self.doc_changed(None, cx);
        self.fetch_pictures(web, cx);
    }

    // ---- What the menus do -----------------------------------------------------------------

    /// Give the blocks picked, or the one typed in, another kind.
    pub(super) fn turn(&mut self, kind: &Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let (first, last) = doc.range().unwrap_or((doc.at(), doc.at()));

        for at in first..=last {
            let has_text = self.doc().is_some_and(|doc| doc.pieces[at].kind.has_text());

            if has_text {
                self.set_kind(at, kind.clone(), cx);
            }
        }

        if let Some(doc) = self.doc_mut() {
            doc.open = None;
        }

        if first == last {
            self.enter(first, true, None, window, cx);
        }

        self.doc_changed(None, cx);
    }

    /// Put a new block where the caret is: instead of an empty paragraph, else after it.
    pub(super) fn put_block(&mut self, block: Block, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let at = doc.range().map_or_else(|| doc.at(), |(_, last)| last);
        let piece = &doc.pieces[at];
        let empty = piece.kind == Kind::Text && piece.area.read(cx).text().is_empty();
        let start = if empty { at } else { at + 1 };
        let last = start == doc.pieces.len() || (empty && at + 1 == doc.pieces.len());
        let writes = block.kind.has_text() || block.kind == Kind::Table;
        let mut blocks = vec![block];

        // Somewhere to go on under it.
        if last && !writes {
            blocks.push(Block::default());
        }

        let end = self.put_blocks(start..at + 1, &blocks, window, cx);

        self.enter(
            if writes {
                start
            } else {
                end.min(self.last_block())
            },
            false,
            None,
            window,
            cx,
        );
        self.doc_changed(None, cx);
    }

    pub(super) fn last_block(&self) -> usize {
        self.doc()
            .map_or(0, |doc| doc.pieces.len().saturating_sub(1))
    }

    pub(super) fn copy_blocks(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };

        if let Some((first, last)) = doc.range() {
            let text = blocks::write(&doc.blocks(cx)[first..=last]);

            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn cut_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_blocks(cx);
        self.drop_blocks(window, cx);
    }

    /// The picture `old` of the open note is the file `new` now.
    pub(super) fn swap_picture(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        if let Some(doc) = self.doc_mut() {
            for piece in &mut doc.pieces {
                if let Kind::File { path, .. } = &mut piece.kind
                    && path == old
                {
                    new.clone_into(path);
                }
            }

            self.doc_changed(None, cx);
        } else if let Some(area) = self.form.as_ref().map(|form| form.text.clone()) {
            let text = area.read(cx).text().replace(old, new);

            area.update(cx, |area, cx| area.set_text(text, cx));
            self.note_changed(cx);
        }
    }

    /// Delete the blocks picked. Ctrl+Z brings them back.
    pub(super) fn drop_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((first, last)) = self.doc().and_then(Doc::range) {
            self.put_blocks(first..last + 1, &[], window, cx);
            self.enter(first.min(self.last_block()), false, None, window, cx);
            self.doc_changed(None, cx);
        }
    }

    pub(super) fn copy_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let (first, last) = doc.range().unwrap_or((doc.at(), doc.at()));
        let blocks = doc.blocks(cx)[first..=last].to_vec();
        let end = self.put_blocks(last + 1..last + 1, &blocks, window, cx);

        if self.doc().is_some_and(|doc| doc.picked.is_some()) {
            self.pick(last + 1, end - 1, window, cx);
        } else {
            self.enter(last + 1, true, None, window, cx);
        }

        self.doc_changed(None, cx);
    }

    /// Move the blocks picked, or the one typed in, up or down by one.
    pub(super) fn move_blocks(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let (first, last) = doc.range().unwrap_or((doc.at(), doc.at()));

        if (up && first == 0) || (!up && last + 1 >= doc.pieces.len()) {
            return;
        }

        if up {
            doc.pieces[first - 1..=last].rotate_left(1);
        } else {
            doc.pieces[first..=last + 1].rotate_right(1);
        }

        if let Some((a, b)) = doc.picked.as_mut() {
            if up {
                *a -= 1;
                *b -= 1;
            } else {
                *a += 1;
                *b += 1;
            }
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    /// Dropped with the mouse: block `from` goes where `to` is.
    pub(super) fn drag_block(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc_mut().filter(|doc| to < doc.pieces.len()) else {
            return;
        };
        let Some(first) = doc.pieces.get(from) else {
            return;
        };
        // A list item takes along those further in under it.
        let under = doc.pieces[from + 1..]
            .iter()
            .take_while(|piece| {
                first.kind.is_list() && piece.kind.is_list() && piece.indent > first.indent
            })
            .count();
        // A folded heading all of what is under it.
        let under = if doc.is_folded(from) {
            doc.under(from).len()
        } else {
            under
        };
        let end = from + 1 + under;

        if (from..end).contains(&to) {
            return;
        }

        // Among those of a grid or of columns it is one of them, and elsewhere it is not.
        let there = doc.pieces[to].shape.clone();
        let mut moved: Vec<Piece> = doc.pieces.drain(from..end).collect();
        let at = if to < from { to } else { to - under };

        for piece in &mut moved {
            piece.shape.columns = there.columns;

            if !piece.shape.place.is_loose() && layout::is_picture(&piece.kind) {
                piece.shape.in_row = there.in_row;
            }
        }

        doc.pieces.splice(at..at, moved);
        doc.picked = None;
        self.doc_changed(None, cx);
        cx.notify();
    }

    /// Put blocks further in, or (`back`) out: list items at most one deeper than the one above.
    pub(super) fn indent(
        &mut self,
        range: std::ops::Range<usize>,
        back: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.doc_mut() {
            for at in range {
                let most = at
                    .checked_sub(1)
                    .and_then(|above| doc.pieces.get(above))
                    .filter(|above| above.kind.is_list())
                    .map_or(0, |above| above.indent + 1)
                    .min(DEEPEST);

                if let Some(piece) = doc.pieces.get_mut(at) {
                    let most = if piece.kind.is_list() { most } else { DEEPEST };

                    piece.indent = if back {
                        piece.indent.saturating_sub(1)
                    } else {
                        (piece.indent + 1).min(most)
                    };
                }
            }
        }

        cx.notify();
    }

    /// Put the lines of these blocks at the left, in the middle or at the right.
    pub(super) fn align_blocks(
        &mut self,
        range: std::ops::Range<usize>,
        align: Align,
        cx: &mut Context<Self>,
    ) {
        // At the left is as usual, and needs no word in the file.
        let align = match align {
            Align::Left => Align::Auto,
            align => align,
        };

        if let Some(doc) = self.doc_mut() {
            for piece in doc.pieces.iter_mut().take(range.end).skip(range.start) {
                if piece.kind.can_align() {
                    piece.shape.align = align;
                }
            }
        }

        for piece in self
            .doc()
            .into_iter()
            .flat_map(|doc| doc.pieces.iter().take(range.end).skip(range.start))
        {
            self.dress(piece, false, cx);
        }

        self.doc_changed(None, cx);
        cx.notify();
    }

    pub(super) fn tick_block(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(Kind::Todo(done)) = self
            .doc_mut()
            .and_then(|doc| doc.pieces.get_mut(at))
            .map(|piece| &mut piece.kind)
        {
            *done = !*done;
        }

        self.doc_changed(None, cx);
    }

    pub(super) fn next_tone(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(Kind::Callout(tone)) = self
            .doc_mut()
            .and_then(|doc| doc.pieces.get_mut(at))
            .map(|piece| &mut piece.kind)
        {
            let next = Tone::ALL
                .iter()
                .position(|other| other == tone)
                .unwrap_or(0)
                + 1;

            *tone = Tone::ALL[next % Tone::ALL.len()];
        }

        self.doc_changed(None, cx);
    }

    pub(super) fn set_language(&mut self, at: usize, language: &str, cx: &mut Context<Self>) {
        self.set_kind(at, Kind::Code(language.to_owned()), cx);

        if let Some(doc) = self.doc_mut() {
            doc.open = None;
        }

        self.doc_changed(None, cx);
    }

    /// Tab in a table goes to the next cell, in a list further in, in code it is spaces.
    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc() else {
            return false;
        };

        if let Some((first, last)) = doc.range() {
            self.indent(first..last + 1, back, cx);
            self.doc_changed(None, cx);
            return true;
        }

        let Some((at, cell)) = doc
            .field()
            .filter(|area| area.focus_handle(cx).is_focused(window))
            .and_then(|area| doc.spot(area.entity_id()))
        else {
            return false;
        };
        let piece = &doc.pieces[at];

        if let Some((row, column)) = cell {
            let end = (row + 1, column + 1) == (piece.cells.len(), piece.cells[0].len());

            if end && !back {
                self.add_table_row(at, row + 1, window, cx);

                if let Some(area) = self
                    .doc()
                    .and_then(|doc| doc.pieces[at].cells.last()?.first())
                    .cloned()
                {
                    self.focus_area(&area, window, cx);
                }
            } else {
                self.leave((at, cell), (back, false, false), None, window, cx);
            }
        } else if piece.kind.is_list() {
            self.indent(at..at + 1, back, cx);
            self.doc_changed(None, cx);
        } else if piece.kind.keeps_lines() {
            if !back {
                let area = piece.area.clone();

                area.update(cx, |area, cx| area.insert("    ", cx));
            }
        } else {
            self.leave((at, None), (back, false, false), None, window, cx);
        }

        true
    }

    // ---- Keys ------------------------------------------------------------------------------

    /// Keys of the document that no field takes: `true` when it was one.
    pub(super) fn doc_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.cells_key(event, window, cx) {
            return true;
        }

        let Some(doc) = self.doc() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let (command, shift) = (modifiers.control || modifiers.platform, modifiers.shift);
        let writing = doc
            .field()
            .is_some_and(|area| area.focus_handle(cx).is_focused(window));
        let picking = doc.picked.is_some() && self.focus_handle.is_focused(window);

        if modifiers.alt || !(writing || picking) {
            return false;
        }

        if self.is_fixed() {
            let copies = picking && command && key == "c";

            if copies {
                self.copy_blocks(cx);
            }

            return copies;
        }

        match key {
            "up" | "down" if command && shift => {
                self.move_blocks(key == "up", cx);
                return true;
            }
            "d" if command => {
                self.copy_under(window, cx);
                return true;
            }
            "tab" if !command => return self.tab(shift, window, cx),
            "l" | "e" | "r" if command && shift => {
                let (first, last) = doc.range().unwrap_or((doc.at(), doc.at()));
                let align = match key {
                    "l" => Align::Left,
                    "e" => Align::Center,
                    _ => Align::Right,
                };

                self.align_blocks(first..last + 1, align, cx);
                return true;
            }
            _ => {}
        }

        let Some((from, to)) = doc.picked.filter(|_| picking) else {
            return false;
        };
        let last = doc.pieces.len() - 1;
        let (low, high) = (from.min(to), from.max(to));

        match key {
            "up" if shift => self.pick(from, to.saturating_sub(1), window, cx),
            "down" if shift => self.pick(from, (to + 1).min(last), window, cx),
            "up" | "left" if low > 0 => self.enter(low - 1, true, None, window, cx),
            "down" | "right" if high < last => self.enter(high + 1, false, None, window, cx),
            "up" | "left" | "down" | "right" => {}
            "a" if command => self.pick(0, last, window, cx),
            "c" if command => self.copy_blocks(cx),
            "x" if command => self.cut_blocks(window, cx),
            "z" | "y" if command => self.doc_step(shift || key == "y", window, cx),
            "backspace" | "delete" => self.drop_blocks(window, cx),
            // The menu of a block first.
            "escape" if doc.open.is_none() => {
                if let Some(doc) = self.doc_mut() {
                    doc.picked = None;
                }
            }
            "enter" => {
                let writes = doc.pieces[high].kind.has_text();

                if writes {
                    self.enter(high, true, None, window, cx);
                } else {
                    self.put_blocks(high + 1..high + 1, &[Block::default()], window, cx);
                    self.enter(high + 1, false, None, window, cx);
                }
            }
            _ => return false,
        }

        true
    }

    // ---- Links and files -------------------------------------------------------------------

    /// Make a link of the selected words: to the web address on the clipboard, else to the note
    /// with that title.
    pub(super) fn link_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let address = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.trim().to_owned())
            .filter(|text| {
                (text.starts_with("https://") || text.starts_with("http://"))
                    && !text.contains([' ', '\n', ')', '('])
            });

        self.format(window, cx, |area, cx| {
            let words = area.selected_text().to_owned();

            if words.contains('\n') {
                return;
            }

            area.insert(
                &match address {
                    Some(address) if !words.is_empty() => format!("[{words}]({address})"),
                    _ => format!("[[{words}]]"),
                },
                cx,
            );
        });
    }

    pub(super) fn open_address(&mut self, address: &str, cx: &mut Context<Self>) {
        if ["https://", "http://", "mailto:"]
            .iter()
            .any(|start| address.starts_with(start))
        {
            cx.open_url(address);
        } else {
            self.fail("Only web and mail addresses are opened");
            cx.notify();
        }
    }

    /// Open a file of the note: here when it can be read here.
    pub(super) fn open_attachment(
        &mut self,
        path: &str,
        // What it is called, and its note when that is not the open one.
        (name, note): (&str, Option<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let there = files::find(self.notes.path(), path).is_some_and(|file| file.is_file());

        if there && self.open_kept(path, (name, note), window, cx) {
            return;
        }

        match files::find(self.notes.path(), path) {
            Some(file) => crate::support::files::open_path(&file),
            None => {
                self.fail(format!("{path} is not there any more"));
                cx.notify();
            }
        }
    }

    /// Choose pictures or files for the document.
    pub(super) fn choose_files(&mut self, window: &Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => return,
                _ => Vec::new(),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if paths.is_empty() {
                    this.fail("No file dialog on this desktop. Drop the file here instead");
                }

                this.add_files(paths, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Copy these files beside the notes and put them into the open note.
    pub(super) fn add_files(
        &mut self,
        paths: Vec<PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.form.as_ref().map(|form| form.title.entity_id()) else {
            return;
        };
        let notes_file = self.notes.path().to_owned();

        cx.spawn_in(window, async move |this, cx| {
            let kept = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| (name_of(&path), files::keep_file(&notes_file, &path)))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                // Another note was opened while they were copied.
                if this.form.as_ref().map(|form| form.title.entity_id()) != Some(open) {
                    return;
                }

                for (name, kept) in kept {
                    match kept {
                        Ok(path) => {
                            let picture = is_picture(&path);
                            let text = if picture { String::new() } else { name };

                            this.put_file(
                                Block::new(Kind::File { picture, path }, text),
                                window,
                                cx,
                            );
                        }
                        Err(error) => this.fail(format!("{name} was not added: {error}")),
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn put_file(&mut self, block: Block, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc().is_some() {
            self.put_block(block, window, cx);
        } else if self
            .form
            .as_ref()
            .is_some_and(super::notes::NoteForm::writes)
        {
            let text = format!("\n{}\n", blocks::write(&[block]));

            self.format(window, cx, |area, cx| area.insert(&text, cx));
        }
    }

    // ---- Page or Markdown ------------------------------------------------------------------

    /// Show the open note as a page, or as the Markdown it is. That is kept with the note.
    pub(super) fn switch_kind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let mut note = form.note(cx);

        note.kind = match note.kind {
            NoteKind::Markdown => NoteKind::Document,
            NoteKind::Document => NoteKind::Markdown,
            _ => return,
        };

        let doc = self.make_doc(&note, window, cx);

        self.over.slash = None;

        if let Some(form) = self.form.as_mut() {
            form.note.kind = note.kind;
            form.find = None;

            if doc.is_some() {
                // They are to-dos of the page now.
                form.drop_checks();
            } else {
                form.text
                    .update(cx, |area, cx| area.set_text(note.text, cx));
            }

            form.doc = doc;
        }

        self.work_out(false, cx);
        self.note_changed(cx);
        self.focus_text(window, cx);
    }
}
