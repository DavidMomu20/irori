//! How the top row and the covers share the window's height, so a short
//! window still shows whole rows of covers.

use std::sync::Arc;

use gpui_kit::Pixels;
use irori_core::GameInfo;
use irori_core::settings::{LibraryLayout, UiPrefs};

use super::LibraryView;
use crate::grid::{self, GridMetrics};
use crate::top::TopKind;

impl LibraryView {
    /// Whether the top row is a slim strip, its items' widths and its height,
    /// in rem, for a library body `body_height_rem` tall.
    pub(super) fn top_row_metrics(
        &self,
        top: Option<&(TopKind, Arc<[Arc<GameInfo>]>)>,
        available_rem: f32,
        body_height_rem: f32,
    ) -> (bool, Vec<f32>, f32) {
        let Some((kind, games)) = top else {
            return (false, Vec::new(), grid::TOP_CARD_MIN_HEIGHT_REM);
        };
        if body_height_rem < grid::TOP_STRIP_BELOW_REM {
            let widths = grid::top_strip_widths(games.len(), available_rem);
            return (true, widths, grid::TOP_STRIP_HEIGHT_REM);
        }
        let featured_first = *kind == TopKind::ContinuePlaying;
        let (widths, height) =
            grid::top_card_widths_for(games.len(), available_rem, featured_first);
        (false, widths, height)
    }

    /// Height of everything over the first row of covers, in rem.
    pub(super) fn above_covers_rem(&self, has_top: bool, top_card_rem: f32, rem: Pixels) -> f32 {
        if !has_top {
            return 0.0;
        }
        let top = if self.ui_prefs.library_top_collapsed {
            grid::TOP_COLLAPSED_REM
        } else {
            grid::top_row_rem(top_card_rem)
        };
        let toolbar = if self.in_title_bar {
            0.0
        } else {
            self.toolbar_height(rem) / rem
        };
        let heading = if self.ui_prefs.library_quick_controls {
            0.0
        } else {
            grid::HEADING_REM
        };
        top + toolbar + heading
    }

    /// The cover grid for the space it has. The default size also follows the
    /// window's height; a size the user picked only follows its width.
    pub(super) fn cover_metrics(&self, available_rem: f32, height_rem: f32) -> GridMetrics {
        let caption = self.ui_prefs.cover_caption;
        let automatic = (self.tile_rem - UiPrefs::default().tile_size).abs() < f32::EPSILON;
        if self.layout == LibraryLayout::Grid && automatic {
            grid::grid_metrics_fitting(
                available_rem,
                height_rem,
                self.tile_rem,
                self.density,
                caption,
                self.cover_shape,
            )
        } else {
            grid::grid_metrics_shaped(
                available_rem,
                self.tile_rem,
                self.density,
                caption,
                self.cover_shape,
            )
        }
    }

    /// Under the title bar with nothing over them, covers need some air.
    pub(super) fn needs_lead_gap(&self, top_row: bool) -> bool {
        self.in_title_bar && !top_row && self.layout != LibraryLayout::List
    }

    /// Height of the row over the covers: that air, or the tools.
    pub(super) fn lead_or_toolbar_height(&self, lead_gap: bool, rem: Pixels) -> Pixels {
        if lead_gap {
            rem * grid::LEAD_GAP_REM
        } else {
            self.toolbar_height(rem)
        }
    }
}
