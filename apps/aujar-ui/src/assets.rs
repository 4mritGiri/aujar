//! Icons embedded in the binary and served to GPUI's `svg()` element.
//! They are stroke-only 24x24 shapes; GPUI tints them with the element's text color. What is under
//! `emoji/` has colors of its own, and is drawn with `img()`.

use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

const ICONS: &[(&str, &[u8])] = &[
    (
        "emoji/1f44d.svg",
        include_bytes!("../assets/emoji/1f44d.svg"),
    ),
    (
        "emoji/1f44c.svg",
        include_bytes!("../assets/emoji/1f44c.svg"),
    ),
    (
        "emoji/1f60a.svg",
        include_bytes!("../assets/emoji/1f60a.svg"),
    ),
    (
        "emoji/1f389.svg",
        include_bytes!("../assets/emoji/1f389.svg"),
    ),
    ("emoji/2764.svg", include_bytes!("../assets/emoji/2764.svg")),
    (
        "emoji/1f44f.svg",
        include_bytes!("../assets/emoji/1f44f.svg"),
    ),
    (
        "emoji/1f64f.svg",
        include_bytes!("../assets/emoji/1f64f.svg"),
    ),
    (
        "emoji/1f602.svg",
        include_bytes!("../assets/emoji/1f602.svg"),
    ),
    (
        "emoji/1f914.svg",
        include_bytes!("../assets/emoji/1f914.svg"),
    ),
    ("emoji/2705.svg", include_bytes!("../assets/emoji/2705.svg")),
    (
        "icons/row-above.svg",
        include_bytes!("../assets/icons/row-above.svg"),
    ),
    (
        "icons/row-below.svg",
        include_bytes!("../assets/icons/row-below.svg"),
    ),
    (
        "icons/column-left.svg",
        include_bytes!("../assets/icons/column-left.svg"),
    ),
    (
        "icons/column-right.svg",
        include_bytes!("../assets/icons/column-right.svg"),
    ),
    ("icons/wrap.svg", include_bytes!("../assets/icons/wrap.svg")),
    (
        "icons/thumbs-up.svg",
        include_bytes!("../assets/icons/thumbs-up.svg"),
    ),
    (
        "icons/reply.svg",
        include_bytes!("../assets/icons/reply.svg"),
    ),
    (
        "icons/check-circle.svg",
        include_bytes!("../assets/icons/check-circle.svg"),
    ),
    (
        "icons/chevrons-right.svg",
        include_bytes!("../assets/icons/chevrons-right.svg"),
    ),
    (
        "aujar.png",
        include_bytes!("../../../packaging/icons/hicolor/256x256/apps/aujar.png"),
    ),
    ("icons/menu.svg", include_bytes!("../assets/icons/menu.svg")),
    ("icons/help.svg", include_bytes!("../assets/icons/help.svg")),
    ("icons/save.svg", include_bytes!("../assets/icons/save.svg")),
    (
        "icons/panel-right.svg",
        include_bytes!("../assets/icons/panel-right.svg"),
    ),
    (
        "icons/to-back.svg",
        include_bytes!("../assets/icons/to-back.svg"),
    ),
    (
        "icons/backward.svg",
        include_bytes!("../assets/icons/backward.svg"),
    ),
    (
        "icons/forward.svg",
        include_bytes!("../assets/icons/forward.svg"),
    ),
    (
        "icons/to-front.svg",
        include_bytes!("../assets/icons/to-front.svg"),
    ),
    (
        "icons/exact.svg",
        include_bytes!("../assets/icons/exact.svg"),
    ),
    (
        "icons/sketchy.svg",
        include_bytes!("../assets/icons/sketchy.svg"),
    ),
    ("icons/wild.svg", include_bytes!("../assets/icons/wild.svg")),
    (
        "icons/sharp.svg",
        include_bytes!("../assets/icons/sharp.svg"),
    ),
    (
        "icons/round.svg",
        include_bytes!("../assets/icons/round.svg"),
    ),
    (
        "icons/level-top.svg",
        include_bytes!("../assets/icons/level-top.svg"),
    ),
    (
        "icons/level-middle.svg",
        include_bytes!("../assets/icons/level-middle.svg"),
    ),
    (
        "icons/level-bottom.svg",
        include_bytes!("../assets/icons/level-bottom.svg"),
    ),
    (
        "icons/edge-left.svg",
        include_bytes!("../assets/icons/edge-left.svg"),
    ),
    (
        "icons/edge-center.svg",
        include_bytes!("../assets/icons/edge-center.svg"),
    ),
    (
        "icons/edge-right.svg",
        include_bytes!("../assets/icons/edge-right.svg"),
    ),
    (
        "icons/edge-top.svg",
        include_bytes!("../assets/icons/edge-top.svg"),
    ),
    (
        "icons/edge-middle.svg",
        include_bytes!("../assets/icons/edge-middle.svg"),
    ),
    (
        "icons/edge-bottom.svg",
        include_bytes!("../assets/icons/edge-bottom.svg"),
    ),
    (
        "icons/spread-across.svg",
        include_bytes!("../assets/icons/spread-across.svg"),
    ),
    (
        "icons/spread-down.svg",
        include_bytes!("../assets/icons/spread-down.svg"),
    ),
    (
        "icons/group.svg",
        include_bytes!("../assets/icons/group.svg"),
    ),
    (
        "icons/ungroup.svg",
        include_bytes!("../assets/icons/ungroup.svg"),
    ),
    (
        "icons/flip-across.svg",
        include_bytes!("../assets/icons/flip-across.svg"),
    ),
    (
        "icons/flip-down.svg",
        include_bytes!("../assets/icons/flip-down.svg"),
    ),
    (
        "icons/lasso.svg",
        include_bytes!("../assets/icons/lasso.svg"),
    ),
    (
        "icons/laser.svg",
        include_bytes!("../assets/icons/laser.svg"),
    ),
    (
        "icons/bucket.svg",
        include_bytes!("../assets/icons/bucket.svg"),
    ),
    (
        "icons/shapes.svg",
        include_bytes!("../assets/icons/shapes.svg"),
    ),
    ("icons/flow.svg", include_bytes!("../assets/icons/flow.svg")),
    (
        "icons/align-left.svg",
        include_bytes!("../assets/icons/align-left.svg"),
    ),
    (
        "icons/align-center.svg",
        include_bytes!("../assets/icons/align-center.svg"),
    ),
    (
        "icons/align-right.svg",
        include_bytes!("../assets/icons/align-right.svg"),
    ),
    (
        "icons/merge.svg",
        include_bytes!("../assets/icons/merge.svg"),
    ),
    (
        "icons/caption.svg",
        include_bytes!("../assets/icons/caption.svg"),
    ),
    (
        "icons/beside.svg",
        include_bytes!("../assets/icons/beside.svg"),
    ),
    (
        "icons/split-left.svg",
        include_bytes!("../assets/icons/split-left.svg"),
    ),
    (
        "icons/split-up.svg",
        include_bytes!("../assets/icons/split-up.svg"),
    ),
    (
        "icons/split-right.svg",
        include_bytes!("../assets/icons/split-right.svg"),
    ),
    (
        "icons/split-down.svg",
        include_bytes!("../assets/icons/split-down.svg"),
    ),
    (
        "icons/scissors.svg",
        include_bytes!("../assets/icons/scissors.svg"),
    ),
    (
        "icons/outline.svg",
        include_bytes!("../assets/icons/outline.svg"),
    ),
    (
        "icons/chevrons-left.svg",
        include_bytes!("../assets/icons/chevrons-left.svg"),
    ),
    (
        "icons/arrow-left.svg",
        include_bytes!("../assets/icons/arrow-left.svg"),
    ),
    (
        "icons/comment.svg",
        include_bytes!("../assets/icons/comment.svg"),
    ),
    (
        "icons/unlock.svg",
        include_bytes!("../assets/icons/unlock.svg"),
    ),
    (
        "icons/width.svg",
        include_bytes!("../assets/icons/width.svg"),
    ),
    (
        "icons/zoom-out.svg",
        include_bytes!("../assets/icons/zoom-out.svg"),
    ),
    (
        "icons/rotate.svg",
        include_bytes!("../assets/icons/rotate.svg"),
    ),
    (
        "icons/indent.svg",
        include_bytes!("../assets/icons/indent.svg"),
    ),
    (
        "icons/actual-size.svg",
        include_bytes!("../assets/icons/actual-size.svg"),
    ),
    ("icons/step.svg", include_bytes!("../assets/icons/step.svg")),
    (
        "icons/hard-drive.svg",
        include_bytes!("../assets/icons/hard-drive.svg"),
    ),
    ("icons/line.svg", include_bytes!("../assets/icons/line.svg")),
    (
        "icons/ellipse.svg",
        include_bytes!("../assets/icons/ellipse.svg"),
    ),
    (
        "icons/zoom-in.svg",
        include_bytes!("../assets/icons/zoom-in.svg"),
    ),
    ("icons/note.svg", include_bytes!("../assets/icons/note.svg")),
    ("icons/lock.svg", include_bytes!("../assets/icons/lock.svg")),
    ("icons/eye.svg", include_bytes!("../assets/icons/eye.svg")),
    (
        "icons/frame.svg",
        include_bytes!("../assets/icons/frame.svg"),
    ),
    (
        "icons/check.svg",
        include_bytes!("../assets/icons/check.svg"),
    ),
    (
        "icons/graph.svg",
        include_bytes!("../assets/icons/graph.svg"),
    ),
    ("icons/grid.svg", include_bytes!("../assets/icons/grid.svg")),
    ("icons/list.svg", include_bytes!("../assets/icons/list.svg")),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    (
        "icons/duplicate.svg",
        include_bytes!("../assets/icons/duplicate.svg"),
    ),
    ("icons/tag.svg", include_bytes!("../assets/icons/tag.svg")),
    (
        "icons/minus.svg",
        include_bytes!("../assets/icons/minus.svg"),
    ),
    (
        "icons/heading.svg",
        include_bytes!("../assets/icons/heading.svg"),
    ),
    (
        "icons/numbers.svg",
        include_bytes!("../assets/icons/numbers.svg"),
    ),
    (
        "icons/quote.svg",
        include_bytes!("../assets/icons/quote.svg"),
    ),
    (
        "icons/sigma.svg",
        include_bytes!("../assets/icons/sigma.svg"),
    ),
    ("icons/link.svg", include_bytes!("../assets/icons/link.svg")),
    (
        "icons/pointer.svg",
        include_bytes!("../assets/icons/pointer.svg"),
    ),
    ("icons/hand.svg", include_bytes!("../assets/icons/hand.svg")),
    (
        "icons/arrow.svg",
        include_bytes!("../assets/icons/arrow.svg"),
    ),
    (
        "icons/sticky.svg",
        include_bytes!("../assets/icons/sticky.svg"),
    ),
    (
        "icons/kanban.svg",
        include_bytes!("../assets/icons/kanban.svg"),
    ),
    (
        "icons/table.svg",
        include_bytes!("../assets/icons/table.svg"),
    ),
    (
        "icons/filter.svg",
        include_bytes!("../assets/icons/filter.svg"),
    ),
    ("icons/home.svg", include_bytes!("../assets/icons/home.svg")),
    (
        "icons/markdown.svg",
        include_bytes!("../assets/icons/markdown.svg"),
    ),
    ("icons/sort.svg", include_bytes!("../assets/icons/sort.svg")),
    (
        "icons/clear-format.svg",
        include_bytes!("../assets/icons/clear-format.svg"),
    ),
    (
        "icons/eraser.svg",
        include_bytes!("../assets/icons/eraser.svg"),
    ),
    (
        "icons/diamond.svg",
        include_bytes!("../assets/icons/diamond.svg"),
    ),
    (
        "icons/refresh.svg",
        include_bytes!("../assets/icons/refresh.svg"),
    ),
    (
        "icons/inbox.svg",
        include_bytes!("../assets/icons/inbox.svg"),
    ),
    ("icons/key.svg", include_bytes!("../assets/icons/key.svg")),
    (
        "icons/checklist.svg",
        include_bytes!("../assets/icons/checklist.svg"),
    ),
    ("icons/pen.svg", include_bytes!("../assets/icons/pen.svg")),
    (
        "icons/highlighter.svg",
        include_bytes!("../assets/icons/highlighter.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../assets/icons/square.svg"),
    ),
    (
        "icons/eye-off.svg",
        include_bytes!("../assets/icons/eye-off.svg"),
    ),
    ("icons/crop.svg", include_bytes!("../assets/icons/crop.svg")),
    ("icons/undo.svg", include_bytes!("../assets/icons/undo.svg")),
    ("icons/redo.svg", include_bytes!("../assets/icons/redo.svg")),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../assets/icons/folder.svg"),
    ),
    (
        "icons/folder-plus.svg",
        include_bytes!("../assets/icons/folder-plus.svg"),
    ),
    (
        "icons/folder-move.svg",
        include_bytes!("../assets/icons/folder-move.svg"),
    ),
    (
        "icons/layers.svg",
        include_bytes!("../assets/icons/layers.svg"),
    ),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
    (
        "icons/file-text.svg",
        include_bytes!("../assets/icons/file-text.svg"),
    ),
    ("icons/pdf.svg", include_bytes!("../assets/icons/pdf.svg")),
    (
        "icons/video.svg",
        include_bytes!("../assets/icons/video.svg"),
    ),
    (
        "icons/music.svg",
        include_bytes!("../assets/icons/music.svg"),
    ),
    (
        "icons/archive.svg",
        include_bytes!("../assets/icons/archive.svg"),
    ),
    ("icons/code.svg", include_bytes!("../assets/icons/code.svg")),
    (
        "icons/briefcase.svg",
        include_bytes!("../assets/icons/briefcase.svg"),
    ),
    (
        "icons/gamepad.svg",
        include_bytes!("../assets/icons/gamepad.svg"),
    ),
    (
        "icons/wrench.svg",
        include_bytes!("../assets/icons/wrench.svg"),
    ),
    ("icons/file.svg", include_bytes!("../assets/icons/file.svg")),
    ("icons/app.svg", include_bytes!("../assets/icons/app.svg")),
    (
        "icons/calculator.svg",
        include_bytes!("../assets/icons/calculator.svg"),
    ),
    (
        "icons/terminal.svg",
        include_bytes!("../assets/icons/terminal.svg"),
    ),
    (
        "icons/sliders.svg",
        include_bytes!("../assets/icons/sliders.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../assets/icons/settings.svg"),
    ),
    ("icons/grip.svg", include_bytes!("../assets/icons/grip.svg")),
    ("icons/swap.svg", include_bytes!("../assets/icons/swap.svg")),
    (
        "icons/maximize.svg",
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (
        "icons/minimize.svg",
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        "icons/map-pin.svg",
        include_bytes!("../assets/icons/map-pin.svg"),
    ),
    (
        "icons/mouse.svg",
        include_bytes!("../assets/icons/mouse.svg"),
    ),
    (
        "icons/smartphone.svg",
        include_bytes!("../assets/icons/smartphone.svg"),
    ),
    (
        "icons/clipboard.svg",
        include_bytes!("../assets/icons/clipboard.svg"),
    ),
    (
        "icons/globe.svg",
        include_bytes!("../assets/icons/globe.svg"),
    ),
    (
        "icons/server.svg",
        include_bytes!("../assets/icons/server.svg"),
    ),
    ("icons/book.svg", include_bytes!("../assets/icons/book.svg")),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
    (
        "icons/cloud.svg",
        include_bytes!("../assets/icons/cloud.svg"),
    ),
    ("icons/rain.svg", include_bytes!("../assets/icons/rain.svg")),
    ("icons/snow.svg", include_bytes!("../assets/icons/snow.svg")),
    (
        "icons/storm.svg",
        include_bytes!("../assets/icons/storm.svg"),
    ),
    ("icons/fog.svg", include_bytes!("../assets/icons/fog.svg")),
    (
        "icons/trend.svg",
        include_bytes!("../assets/icons/trend.svg"),
    ),
    (
        "icons/trophy.svg",
        include_bytes!("../assets/icons/trophy.svg"),
    ),
    (
        "icons/window.svg",
        include_bytes!("../assets/icons/window.svg"),
    ),
    (
        "icons/selection.svg",
        include_bytes!("../assets/icons/selection.svg"),
    ),
    (
        "icons/monitor.svg",
        include_bytes!("../assets/icons/monitor.svg"),
    ),
    (
        "icons/scan-text.svg",
        include_bytes!("../assets/icons/scan-text.svg"),
    ),
    (
        "icons/shield.svg",
        include_bytes!("../assets/icons/shield.svg"),
    ),
    (
        "icons/download.svg",
        include_bytes!("../assets/icons/download.svg"),
    ),
    ("icons/type.svg", include_bytes!("../assets/icons/type.svg")),
    ("icons/pin.svg", include_bytes!("../assets/icons/pin.svg")),
    (
        "icons/timer.svg",
        include_bytes!("../assets/icons/timer.svg"),
    ),
    (
        "icons/power.svg",
        include_bytes!("../assets/icons/power.svg"),
    ),
    (
        "icons/eyedropper.svg",
        include_bytes!("../assets/icons/eyedropper.svg"),
    ),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    (
        "icons/palette.svg",
        include_bytes!("../assets/icons/palette.svg"),
    ),
    (
        "icons/clock.svg",
        include_bytes!("../assets/icons/clock.svg"),
    ),
    (
        "icons/arrow-up-right.svg",
        include_bytes!("../assets/icons/arrow-up-right.svg"),
    ),
    (
        "icons/enter.svg",
        include_bytes!("../assets/icons/enter.svg"),
    ),
    (
        "icons/alert.svg",
        include_bytes!("../assets/icons/alert.svg"),
    ),
    (
        "icons/loader.svg",
        include_bytes!("../assets/icons/loader.svg"),
    ),
    (
        "icons/sidebar.svg",
        include_bytes!("../assets/icons/sidebar.svg"),
    ),
    ("icons/dots.svg", include_bytes!("../assets/icons/dots.svg")),
    (
        "icons/chevron-left.svg",
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    (
        "icons/chevron-right.svg",
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (
        "icons/chevron-down.svg",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/chevron-up.svg",
        include_bytes!("../assets/icons/chevron-up.svg"),
    ),
    ("icons/more.svg", include_bytes!("../assets/icons/more.svg")),
    (
        "icons/database.svg",
        include_bytes!("../assets/icons/database.svg"),
    ),
    (
        "icons/history.svg",
        include_bytes!("../assets/icons/history.svg"),
    ),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    (
        "icons/pause.svg",
        include_bytes!("../assets/icons/pause.svg"),
    ),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    (
        "icons/trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
    ("icons/card.svg", include_bytes!("../assets/icons/card.svg")),
    (
        "icons/calendar.svg",
        include_bytes!("../assets/icons/calendar.svg"),
    ),
    (
        "icons/keyboard.svg",
        include_bytes!("../assets/icons/keyboard.svg"),
    ),
    ("icons/move.svg", include_bytes!("../assets/icons/move.svg")),
    (
        "icons/image.svg",
        include_bytes!("../assets/icons/image.svg"),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}
