//! The library's tabs and tools inside the window's title bar, so the covers
//! start right under it. The shell asks for them on each frame the library is
//! shown and there is room; otherwise they stay in the library itself.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Stateful,
    Styled as _, Window,
};

use irori_core::settings::LibraryLayout;
use irori_ui::focus_zones as fz;

use super::LibraryView;
use crate::layouts;
use crate::{
    FocusSearch, NextLibraryView, ShowFocus, ShowGrid, ShowList, ToggleHiddenGames,
    ToggleModeGroups, ToggleStatusGroups,
};

impl LibraryView {
    /// Tabs, filters, search, view and add controls for the title bar.
    /// `compact` drops the words off the controls that have an icon.
    pub fn render_title_toolbar(
        &mut self,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.in_title_bar = true;
        self.title_compact = compact;
        // The bar renders before the page below it: work the frame out here so
        // counts and tabs never lag one frame behind the covers.
        self.prepare_frame(window, cx);
        self.frame_prepared = true;
        let filter = self.filters.read(cx).filter().clone();
        let trailing = self.render_header_actions(compact, cx);
        let bar = self.render_toolbar_row(&filter, Some(trailing), window, cx);
        let tools = self
            .with_library_actions(h_flex().id("library-title-toolbar"), cx)
            .debug_selector(|| "library-title-toolbar".into())
            .key_context(crate::LIBRARY_CONTEXT)
            // Laid over its slot, so long tabs scroll instead of widening the
            // title bar past the window.
            .absolute()
            .inset_0()
            .items_center()
            .child(bar)
            .child(irori_ui::tour::mark(
                irori_ui::tour::anchors::LIBRARY_HEADER,
            ));
        h_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(tools)
            .into_any_element()
    }

    /// Put the tabs and tools back over the covers.
    pub fn leave_title_bar(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.in_title_bar) {
            self.frame_prepared = false;
            cx.notify();
        }
    }

    /// The library's own shortcuts, for the page and for its title bar tools.
    pub(super) fn with_library_actions(
        &self,
        el: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        el.on_action(
            cx.listener(|this, _: &ShowGrid, w, cx| {
                this.on_show_layout(LibraryLayout::Grid, w, cx)
            }),
        )
        .on_action(
            cx.listener(|this, _: &ShowList, w, cx| {
                this.on_show_layout(LibraryLayout::List, w, cx)
            }),
        )
        .on_action(cx.listener(|this, _: &ShowFocus, w, cx| {
            this.on_show_layout(LibraryLayout::Focus, w, cx)
        }))
        .on_action(cx.listener(|this, _: &NextLibraryView, w, cx| {
            this.on_show_layout(layouts::next_layout(this.layout), w, cx)
        }))
        .on_action(cx.listener(|this, _: &FocusSearch, w, cx| this.focus_search(w, cx)))
        .on_action(cx.listener(|this, _: &fz::FocusSearch, w, cx| this.focus_search(w, cx)))
        .on_action(cx.listener(|this, _: &ToggleStatusGroups, _, cx| this.toggle_status_groups(cx)))
        .on_action(cx.listener(|this, _: &ToggleModeGroups, _, cx| this.toggle_mode_groups(cx)))
        .on_action(cx.listener(|_, _: &crate::ToggleAmbientMute, _, cx| {
            irori_ui::ambient_media::toggle_mute(cx)
        }))
        .on_action(cx.listener(|this, _: &ToggleHiddenGames, window, cx| {
            crate::toggle_hidden_mode(this.filters.clone(), window, cx)
        }))
        .when(self.ui_prefs.library_quick_controls, |el| {
            el.on_action(cx.listener(|this, _: &fz::PrevTab, w, cx| this.step_view_tab(-1, w, cx)))
                .on_action(cx.listener(|this, _: &fz::NextTab, w, cx| this.step_view_tab(1, w, cx)))
        })
    }
}
