//! The library's tabs and tools placed in the window's title bar.

use gpui_kit::{AnyElement, Context, Window};
use irori_ui::nav::Route;

use super::AppShell;
use crate::sidebar;

/// Narrowest window, in rem, whose title bar has room for the tabs and tools.
const MIN_WINDOW_REM: f32 = 52.;
/// Window width, in rem, under which the tools drop their words.
const COMPACT_BELOW_REM: f32 = 82.;

impl AppShell {
    /// The library's tabs and tools for the title bar, or `None` on other
    /// pages and in windows too narrow for them, where the library shows them
    /// itself.
    pub(super) fn library_tools(
        &mut self,
        route: &Route,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let library = self.pages.library()?.clone();
        let width_rem =
            irori_ui::style::visible_size(window).width / window.rem_size().max(gpui_kit::px(1.));
        let shown = *route == Route::Library
            && sidebar::active_addon_page(cx).is_none()
            && width_rem >= MIN_WINDOW_REM;
        if !shown {
            library.update(cx, |view, cx| view.leave_title_bar(cx));
            return None;
        }
        let compact = width_rem < COMPACT_BELOW_REM;
        Some(library.update(cx, |view, cx| {
            view.render_title_toolbar(compact, window, cx)
        }))
    }
}
