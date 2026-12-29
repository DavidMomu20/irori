//! The game page in a wide window: a column with the cover, Play, the tools
//! and the time played beside the title, tabs and content. Narrower windows
//! keep the banner over a single column (`hero.rs`).

use std::sync::Arc;

use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, Window, canvas, div, px, rems,
};
use irori_core::GameInfo;
use irori_core::util::unix_now;
use irori_ui::i18n::t;
use irori_ui::models;

use super::GamePage;
use super::ui::{between_row, ghost_icon_btn, trunc_sm};
use crate::detail_rows::DetailRow;
use crate::i18n::playtime_label;
use crate::load::format_day;
use crate::state::PrimaryAction;

/// Narrowest page, in rem, with the side column.
pub(super) const RAIL_MIN_PAGE_REM: f32 = 46.;
/// Widest the page's columns grow together, in rem.
const PAGE_MAX_REM: f32 = 112.;
/// Height of the art behind the top of the page, in rem.
const BANNER_REM: f32 = 26.;
/// Room under that art for its fade into the page, in rem.
pub(super) const SEAM_REM: f32 = 14.;
/// Shortest window, in rem, that leaves room for art over the title.
const TALL_WINDOW_REM: f32 = 50.;

/// Width of the side column, in rem, on a page `page_rem` wide.
pub(super) fn rail_rem(page_rem: f32) -> f32 {
    if page_rem >= 88. {
        14.5
    } else if page_rem >= 66. {
        13.
    } else {
        11.5
    }
}

impl GamePage {
    /// Width of the whole page, in rem, or `None` before the first layout.
    pub(super) fn outer_rem(&self, window: &Window) -> Option<f32> {
        let width = self.outer_width.get();
        (width > px(0.)).then(|| width / window.rem_size())
    }

    /// Whether the page has room for the side column.
    pub(super) fn has_rail(&self, window: &Window) -> bool {
        self.panel.is_none()
            && self
                .outer_rem(window)
                .unwrap_or(super::PAGE_DEFAULT_WIDTH_REM)
                >= RAIL_MIN_PAGE_REM
    }

    /// Horizontal padding, in rem, of a body `body_rem` wide: the page's own
    /// beside the side column, so both share their edges.
    pub(super) fn body_pad_rem(&self, body_rem: f32, window: &Window) -> f32 {
        let page = if self.has_rail(window) {
            self.outer_rem(window)
                .unwrap_or(super::PAGE_DEFAULT_WIDTH_REM)
        } else {
            body_rem
        };
        super::page_pad_x_rem(page)
    }

    /// Everything that scrolls: the header and the body, beside the side
    /// column when there is room.
    pub(super) fn render_scrolled_page(
        &mut self,
        game: &Arc<GameInfo>,
        seam_fade: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let outer = measure_width(&self.outer_width);
        if self.has_rail(window) {
            return self
                .render_railed_page(game, seam_fade, window, cx)
                .child(outer)
                .into_any_element();
        }
        let header = self.render_header(game, window, cx);
        let body = self.render_body(game, window, cx);
        v_flex()
            .relative()
            .w_full()
            .child(outer)
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(header)
                    .child(measure_width(&self.page_width)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .children(seam_fade)
                    .child(div().relative().w_full().child(body)),
            )
            .into_any_element()
    }

    fn render_railed_page(
        &mut self,
        game: &Arc<GameInfo>,
        seam_fade: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let page = self
            .outer_rem(window)
            .unwrap_or(super::PAGE_DEFAULT_WIDTH_REM);
        let pad = super::page_pad_x_rem(page);
        let tall =
            irori_ui::style::visible_size(window).height / window.rem_size() >= TALL_WINDOW_REM;
        let show_logos = models(cx).settings.read(cx).app.ui.show_hero_logos;
        let is_dark = cx.theme().mode.is_dark();
        let banner = div()
            .id("game-header-art")
            .debug_selector(|| "game-hero-banner".into())
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(rems(BANNER_REM))
            .overflow_hidden();
        let banner = self.with_hero_banner(banner, game, cx);
        let top = self.render_top_row(game, cx);
        let heading = self.render_hero_heading(game, 5.0, !tall, is_dark, show_logos, cx);
        let badges = self.render_hero_badge_row(game, cx);
        let status = self.render_status_line(game, cx);
        let rail = self.render_rail(game, rail_rem(page), cx);
        let body = self.render_body(game, window, cx);
        let title = v_flex()
            .id("game-header")
            .w_full()
            .px(rems(pad))
            .gap_2p5()
            .justify_end()
            .when(tall, |d| d.min_h(rems(8.5)))
            .child(heading)
            .children(badges)
            .children(status)
            .context_menu(self.page_menu_builder(game, false, cx));
        let columns = h_flex()
            .w_full()
            .max_w(rems(PAGE_MAX_REM))
            .mx_auto()
            .pl(rems(pad))
            .items_start()
            .child(rail)
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(measure_width(&self.page_width))
                    .child(title)
                    .child(body),
            );
        let seam = seam_fade.map(|fade| {
            div()
                .absolute()
                .top(rems(BANNER_REM))
                .left_0()
                .w_full()
                .h(rems(SEAM_REM))
                .child(fade)
        });
        v_flex()
            .relative()
            .w_full()
            .child(banner)
            .children(seam)
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .pt_4()
                    .gap_4()
                    .child(
                        div()
                            .w_full()
                            .max_w(rems(PAGE_MAX_REM))
                            .mx_auto()
                            .px(rems(pad))
                            .child(top),
                    )
                    .child(columns),
            )
    }

    /// The side column: cover, Play, tools and the time played.
    fn render_rail(
        &mut self,
        game: &Arc<GameInfo>,
        width_rem: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cover = self.render_page_cover(game, width_rem, cx);
        let primary = self
            .primary_action(cx)
            .filter(|a| *a != PrimaryAction::ReadOnly)
            .map(|action| {
                div()
                    .debug_selector(|| "game-primary-action".into())
                    .w_full()
                    .child(self.render_primary(action, game, true, cx))
            });
        let account = self.render_account_switcher_pill(game, "hero-account-picker", false, cx);
        let tools = self.render_tools(game, cx);
        let facts = self.render_rail_facts(game, cx);
        v_flex()
            .id("game-rail")
            .debug_selector(|| "game-rail".into())
            .w(rems(width_rem))
            .flex_shrink_0()
            .gap_4()
            .pb_8()
            .child(cover)
            .children(primary)
            .children(account)
            .child(v_flex().w_full().child(tools).child(self.sticky_marker()))
            .child(facts)
            .into_any_element()
    }

    /// Time played, last played and sessions, one line each.
    fn render_rail_facts(&self, game: &Arc<GameInfo>, cx: &mut Context<Self>) -> AnyElement {
        let (muted, text) = (self.ink.muted, self.ink.text);
        let (minutes, last) = {
            let lib = models(cx).library.read(cx);
            let record = lib.user.playtime.get(&self.id.key());
            (
                record.map_or(0, |r| r.total_minutes),
                record.and_then(|r| r.last_played.clone()),
            )
        };
        let played = last.is_some() || minutes > 0;
        let sessions = self.timeline.data.ready().map_or(0, |tl| tl.played);
        let id = self.id.clone();
        let edit = ghost_icon_btn(
            "rail-edit-playtime",
            gpui_kit::assets::IconName::Pencil,
            t("game.menu.edit_playtime"),
        )
        .on_click(move |_, w, cx| {
            crate::playtime_edit::open_playtime_dialog(id.clone(), w, cx);
        });
        let hltb = (DetailRow::HowLongToBeat
            .shown_in(&crate::detail_rows::effective_hidden(&self.id, cx))
            && !self.has_hltb_times())
        .then(|| self.hltb_edit_button(game, cx))
        .flatten();
        let fact = |label: SharedString, value: SharedString, action: Option<AnyElement>| {
            h_flex()
                .w_full()
                .min_h(rems(2.))
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(trunc_sm(label, muted)))
                .child(trunc_sm(value, text).font_medium())
                .children(action)
        };
        v_flex()
            .id("game-rail-facts")
            .debug_selector(|| "game-rail-facts".into())
            .w_full()
            .pt_2()
            .border_t_1()
            .border_color(irori_ui::surface::hairline_color(cx))
            .child(
                v_flex()
                    .w_full()
                    .py_1()
                    .child(trunc_sm(t("game.info.playtime"), muted))
                    .child(
                        between_row()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_lg()
                                    .font_semibold()
                                    .text_color(text)
                                    .child(playtime_label(minutes, played)),
                            )
                            .child(edit),
                    ),
            )
            .when_some(last, |el, last| {
                el.child(fact(
                    t("game.info.last_played"),
                    format_day(&last, unix_now() as i64).into(),
                    None,
                ))
            })
            .when(sessions > 0, |el| {
                el.child(fact(
                    t("game.panel.sessions"),
                    sessions.to_string().into(),
                    None,
                ))
            })
            .when_some(hltb, |el, button| {
                el.child(fact(
                    "HowLongToBeat".into(),
                    "\u{2014}".into(),
                    Some(button.into_any_element()),
                ))
            })
            .into_any_element()
    }
}

/// Records the width of the element it covers, and draws again once it changed.
fn measure_width(cell: &std::rc::Rc<std::cell::Cell<Pixels>>) -> AnyElement {
    let cell = cell.clone();
    canvas(
        move |bounds, window, _| {
            if cell.replace(bounds.size.width) != bounds.size.width {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}
