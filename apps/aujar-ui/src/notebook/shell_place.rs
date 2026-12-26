//! Where the large window was and how large: it opens there again. X11, Windows and macOS put a
//! window where it is asked for. On Wayland only the desktop can, so GNOME is asked through
//! Aujar's Shell extension; on others the size alone comes back.

use super::{Notebook, sticky};
use crate::{support::on_top, view::can_place_windows};
use gpui::{App, Bounds, Context, Pixels, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(super) const TITLE: &str = "Aujar Notes & Vault";
/// As small as a phone.
pub(super) const LEAST: (f32, f32) = (340., 420.);
const SIZE: (f32, f32) = (1180., 760.);
/// GNOME is asked where the window is every so many seconds, while it is used.
const LOOK: u32 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    /// None while no one could tell.
    at: Option<(f32, f32)>,
    size: Option<(f32, f32)>,
    maximized: bool,
}

/// What the large window knows of its place.
#[derive(Default)]
pub(super) struct Home {
    kept: Kept,
    /// The number GNOME's window has.
    shell: Option<u32>,
    used: bool,
    turns: u32,
}

impl Kept {
    /// What cannot be read is as if there were nothing: the window opens in the middle.
    fn read(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .map(Self::sane)
            .unwrap_or_default()
    }

    pub(super) fn load() -> Self {
        Self::read(&aujar_vault::window_path())
    }

    fn sane(self) -> Self {
        let real = |(a, b): &(f32, f32)| a.is_finite() && b.is_finite();

        Self {
            at: self.at.filter(real),
            size: self.size.filter(real),
            ..self
        }
    }

    fn save(&self, path: &Path) {
        let saved = serde_json::to_vec_pretty(self)
            .map_err(std::io::Error::from)
            .and_then(|bytes| aujar_vault::disk::replace_only(path, &bytes));

        if let Err(error) = saved {
            tracing::warn!(%error, "the place of the notes window was not saved");
        }
    }

    /// The size to open with on a screen of `screen`: no larger than fits.
    fn size_on(&self, screen: (f32, f32)) -> (f32, f32) {
        let (wide, high) = self.size.unwrap_or(SIZE);
        // One that was never sized leaves some of the desktop around it.
        let (side, ends) = if self.size.is_some() {
            (0., 0.)
        } else {
            (40., 80.)
        };

        (
            wide.min(screen.0 - side).max(LEAST.0),
            high.min(screen.1 - ends).max(LEAST.1),
        )
    }

    /// Where to open the window.
    pub(super) fn bounds(&self, cx: &App) -> WindowBounds {
        let screens: Vec<Bounds<Pixels>> = cx
            .displays()
            .iter()
            .map(|display| display.bounds())
            .collect();
        let at = self
            .at
            .filter(|_| can_place_windows())
            .filter(|at| sticky::is_seen(*at, self.size.unwrap_or(SIZE).0, &screens));
        let screen = at
            .and_then(|(x, y)| {
                let middle = point(px(x + SIZE.0 / 4.), px(y + 1.));

                screens.iter().find(|screen| screen.contains(&middle))
            })
            .copied()
            .or_else(|| cx.primary_display().map(|display| display.bounds()))
            .or_else(|| screens.first().copied())
            .map_or(SIZE, |screen| {
                (screen.size.width.into(), screen.size.height.into())
            });
        let (wide, high) = self.size_on(screen);
        let size = size(px(wide), px(high));
        let bounds = match at {
            Some((x, y)) => Bounds::new(point(px(x - sticky::SHIFTED), px(y)), size),
            None => Bounds::centered(None, size, cx),
        };

        if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }
    }
}

impl Notebook {
    /// The window opened where `kept` says; from now on its place is written down.
    pub(super) fn settle_home(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        self.home = Some(Home {
            kept,
            ..Home::default()
        });

        if can_place_windows() {
            return;
        }

        let to = kept.at.filter(|_| !kept.maximized);

        cx.spawn_in(window, async move |this, cx| {
            for _ in 0..sticky::TRIES {
                cx.background_executor().timer(sticky::WAIT).await;

                let place = on_top::shell::place(TITLE.to_owned(), to, false);

                if let Some(id) = cx.background_executor().spawn(place).await {
                    let _ = this.update(cx, |this, _| {
                        if let Some(home) = this.home.as_mut() {
                            home.shell = Some(id);
                        }
                    });

                    return;
                }
            }
        })
        .detach();
    }

    /// Write down where the window is, if that changed.
    pub(super) fn keep_home(&mut self, window: &Window) {
        let Some(home) = self.home.as_mut() else {
            return;
        };
        let now = window.window_bounds();
        let mut next = home.kept;

        match now {
            // The size to come back to stays that of before.
            WindowBounds::Fullscreen(_) => return,
            WindowBounds::Maximized(_) => next.maximized = true,
            WindowBounds::Windowed(bounds) => {
                next.maximized = false;
                next.size = Some((bounds.size.width.into(), bounds.size.height.into()));

                if can_place_windows() {
                    next.at = Some(sticky::moved(
                        next.at,
                        (bounds.origin.x.into(), bounds.origin.y.into()),
                    ));
                }
            }
        }

        if next != home.kept {
            home.kept = next;
            next.save(&aujar_vault::window_path());
        }
    }

    /// Once a second.
    pub(super) fn home_tick(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.keep_home(window);

        let Some(home) = self.home.as_mut() else {
            return;
        };

        home.turns = home.turns.wrapping_add(1);
        home.used |= window.is_window_active();

        let Some(id) = home
            .shell
            .filter(|_| home.used && !home.kept.maximized && home.turns % LOOK == 0)
        else {
            return;
        };

        home.used = false;
        cx.spawn(async move |this, cx| {
            let place = on_top::shell::place_of(id);
            let at = cx.background_executor().spawn(place).await;
            let _ = this.update(cx, |this, _| {
                let Some(home) = this.home.as_mut() else {
                    return;
                };

                // Maximized while GNOME was asked: that is not where it goes back to.
                if at.is_some() && at != home.kept.at && !home.kept.maximized {
                    home.kept.at = at;
                    home.kept.save(&aujar_vault::window_path());
                }
            });
        })
        .detach();
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_is_read_back_and_nonsense_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.json");
        let kept = Kept {
            at: Some((-1200., 40.)),
            size: Some((900., 600.)),
            maximized: true,
        };

        assert_eq!(Kept::read(&path), Kept::default());
        kept.save(&path);
        assert_eq!(Kept::read(&path), kept);
        std::fs::write(&path, "{ no").unwrap();
        assert_eq!(Kept::read(&path), Kept::default());
        std::fs::write(&path, r#"{"size":[1e99,5]}"#).unwrap();
        assert_eq!(Kept::read(&path).size, None);
    }

    #[test]
    fn it_fits_the_screen() {
        let sized = |size| Kept {
            size,
            ..Kept::default()
        };

        assert_eq!(sized(None).size_on((1280., 720.)), (1180., 640.));
        assert_eq!(
            sized(Some((1920., 1000.))).size_on((1280., 720.)),
            (1280., 720.)
        );
        assert_eq!(sized(Some((10., 10.))).size_on((1280., 720.)), LEAST);
    }
}

// endregion: --- Tests
