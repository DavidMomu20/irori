//! The slim "Continue playing" strip of short windows: one low row of games
//! with their cover, when they were last played and a Play button.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, rems,
};
use irori_core::GameInfo;
use irori_ui::components::{ArtImage, art_image_cover, art_loading, art_missing, physical_width};
use irori_ui::style::KeyboardFocusable as _;
use irori_ui::theme::UiColors;
use irori_ui::{Route, models, navigate};

use super::menus::game_menu;
use super::{LibraryView, status_text};
use crate::commands::{self, GameCommand};
use crate::grid;

/// Width of an item's cover, in rem.
const THUMB_REM: f32 = 1.75;
/// Height of an item's cover, in rem.
const THUMB_HEIGHT_REM: f32 = 2.5;

impl LibraryView {
    /// One game of the slim strip.
    pub(super) fn render_strip_item(
        &mut self,
        game: &Arc<GameInfo>,
        in_recent: bool,
        width_rem: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = game.id();
        let key = id.key();
        let state = self.state_for(game, in_recent, cx);
        let busy = models(cx)
            .statuses
            .read(cx)
            .get(&id)
            .filter(|s| s.kind.is_busy())
            .map(status_text);
        let (minutes, last) = {
            let lib = models(cx).library.read(cx);
            (
                lib.playtime_minutes(&id),
                lib.last_played(&id).map(str::to_string),
            )
        };
        let line = busy
            .or_else(|| crate::format::last_played(last.as_deref(), crate::format::now()))
            .or_else(|| crate::format::playtime(minutes));
        let image = match game.cover_art() {
            Some(url) => art_image_cover(
                url,
                physical_width(rems(THUMB_REM), window),
                physical_width(rems(THUMB_HEIGHT_REM), window),
                false,
                cx,
            ),
            None => ArtImage::Missing,
        };
        let c = UiColors::of(cx);
        let hover_bg = irori_ui::surface::hover_wash(cx);
        let play = commands::primary(&state)
            .map(|command| self.strip_primary_button(game, command, &state, cx));
        let (view, menu_game, click_id, debug_key) = (
            cx.entity().downgrade(),
            game.clone(),
            id.clone(),
            key.clone(),
        );
        h_flex()
            .id(ElementId::Name(format!("card:{key}").into()))
            .debug_selector(move || format!("top-card:{debug_key}"))
            .keyboard_focusable(cx)
            .map(|el| crate::DraggedGame::attach(el, true, game, &self.images))
            .w(rems(width_rem))
            .h(rems(grid::TOP_STRIP_HEIGHT_REM))
            .flex_shrink_0()
            .items_center()
            .gap_2p5()
            .px_1p5()
            .rounded(rems(0.75))
            .bg(c.secondary.opacity(0.72))
            .border_1()
            .border_color(c.hairline)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(move |_, _, cx| navigate(Route::Game(click_id.clone()), cx))
            .child(
                div()
                    .flex_shrink_0()
                    .w(rems(THUMB_REM))
                    .h(rems(THUMB_HEIGHT_REM))
                    .rounded(rems(0.375))
                    .overflow_hidden()
                    .bg(c.muted_bg)
                    .child(match image {
                        ArtImage::Ready(img) => img
                            .size_full()
                            .rounded(rems(0.375))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        ArtImage::Loading => art_loading(),
                        ArtImage::Missing => art_missing(cx),
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(c.fg)
                            .truncate()
                            .child(game.title.clone()),
                    )
                    .when_some(line, |el, line| {
                        el.child(div().text_xs().text_color(c.muted).truncate().child(line))
                    }),
            )
            .children(play)
            .context_menu(move |menu, window, cx| {
                game_menu(menu, &view, &menu_game, in_recent, window, cx)
            })
            .into_any_element()
    }

    /// The strip's round Play, Install or Stop button.
    fn strip_primary_button(
        &self,
        game: &GameInfo,
        command: GameCommand,
        state: &commands::GameState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = game.id();
        let c = UiColors::of(cx);
        let (primary_fg, primary) = (cx.theme().primary_foreground, c.primary);
        let playing = command == GameCommand::Stop;
        let launching = state.launching;
        let label = command.label(state);
        let icon = if launching {
            IconName::LoaderCircle
        } else {
            command.icon(state)
        };
        let button_id = SharedString::from(format!("card-primary:{}", id.key()));
        let selector = button_id.clone();
        h_flex()
            .id(ElementId::Name(button_id))
            .debug_selector(move || selector.to_string())
            .keyboard_focusable(cx)
            .flex_shrink_0()
            .size(rems(2.0))
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .text_color(c.fg)
            .when(playing, |el| el.bg(primary).text_color(primary_fg))
            .hover(move |s| s.bg(primary).text_color(primary_fg))
            .tooltip(move |window, cx| irori_ui::tooltip::plain(label.clone(), window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if !launching {
                    this.run_command(&id, command.clone(), window, cx);
                }
            }))
            .child(Icon::new(icon))
            .into_any_element()
    }
}
