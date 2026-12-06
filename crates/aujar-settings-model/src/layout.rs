//! Sizes of the settings panel inside the launcher, validated once.

use crate::error::ModelError;

/// The geometry the UI lays the settings panel out with.
///
/// The launcher's own width is a user setting (`appearance.width`); the panel needs room for a
/// sidebar and a content pane, so it never gets narrower than [`PanelLayout::min_width`]. Its
/// height follows the launcher's card height (`appearance.height`), but never drops below
/// [`PanelLayout::min_height`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelLayout {
    min_width: f32,
    min_height: f32,
    sidebar_width: f32,
}

impl PanelLayout {
    /// Build a layout. Every size must be finite and positive, and the sidebar must leave at
    /// least half of the minimum width to the content pane.
    pub fn new(min_width: f32, min_height: f32, sidebar_width: f32) -> Result<Self, ModelError> {
        positive("min_width", min_width)?;
        positive("min_height", min_height)?;
        positive("sidebar_width", sidebar_width)?;

        if sidebar_width * 2.0 > min_width {
            return Err(ModelError::invalid(
                "sidebar_width",
                format!("{sidebar_width} leaves too little of {min_width} for the content"),
            ));
        }

        Ok(Self {
            min_width,
            min_height,
            sidebar_width,
        })
    }

    /// The narrowest the panel is drawn.
    pub fn min_width(&self) -> f32 {
        self.min_width
    }

    /// The lowest the panel is drawn.
    pub fn min_height(&self) -> f32 {
        self.min_height
    }

    /// Width of the page list on the left.
    pub fn sidebar_width(&self) -> f32 {
        self.sidebar_width
    }

    /// How wide the panel is drawn for a launcher configured `configured` pixels wide.
    pub fn panel_width(&self, configured: u32) -> f32 {
        (configured as f32).max(self.min_width)
    }

    /// How tall the panel is drawn for a card configured `configured` pixels high. Switching
    /// pages never changes it, so the launcher does not jump while you browse.
    pub fn panel_height(&self, configured: u32) -> f32 {
        (configured as f32).max(self.min_height)
    }
}

fn positive(field: &'static str, value: f32) -> Result<(), ModelError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(ModelError::invalid(
            field,
            format!("{value} is not a positive size"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_sensible_layout() {
        let layout = PanelLayout::new(820.0, 520.0, 250.0);

        assert!(layout.is_ok_and(|layout| layout.min_height() == 520.0));
    }

    #[test]
    fn rejects_bad_sizes() {
        assert!(PanelLayout::new(0.0, 520.0, 250.0).is_err());
        assert!(PanelLayout::new(820.0, f32::NAN, 250.0).is_err());
        assert!(PanelLayout::new(820.0, 520.0, -1.0).is_err());
        assert!(matches!(
            PanelLayout::new(400.0, 520.0, 250.0),
            Err(ModelError::InvalidConfig {
                field: "sidebar_width",
                ..
            })
        ));
    }

    #[test]
    fn panel_is_never_narrower_than_the_minimum() -> Result<(), ModelError> {
        let layout = PanelLayout::new(820.0, 520.0, 250.0)?;

        assert_eq!(layout.panel_width(720), 820.0);
        assert_eq!(layout.panel_width(980), 980.0);
        assert_eq!(layout.panel_height(300), 520.0);
        assert_eq!(layout.panel_height(700), 700.0);

        Ok(())
    }
}
