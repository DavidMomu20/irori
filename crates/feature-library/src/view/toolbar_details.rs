//! The rows under the library's tabs and tools: the emulated systems, the
//! filters in effect as removable chips, and the artwork offer.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, rems,
};
use irori_core::Runner;
use irori_ui::i18n::{t, t_args};
use irori_ui::models;
use irori_ui::style::{KeyboardFocusable as _, TEXT_CONTRAST, legible};
use irori_ui::theme::UiColors;

use super::LibraryView;
use crate::chips::{self, FilterChipKind};
use crate::ext_collections::toolbar_filter_chips;
use crate::filter::ViewFilter;
use crate::views;

/// A store with two or more signed-in accounts: each account's id and name.
pub(super) type StoreAccounts = (Runner, Vec<(String, String)>);

/// The stores with several signed-in accounts.
pub(super) fn signed_in_accounts(cx: &App) -> Vec<StoreAccounts> {
    let accounts_model = models(cx).accounts.read(cx);
    Runner::ALL
        .into_iter()
        .filter_map(|runner| {
            let signed_in: Vec<(String, String)> = accounts_model
                .accounts(&runner)
                .iter()
                .filter(|a| a.signed_in)
                .map(|a| {
                    let display = if a.display_name.trim().is_empty() {
                        a.account_id.clone()
                    } else {
                        a.display_name.clone()
                    };
                    (a.account_id.clone(), display)
                })
                .collect();
            (signed_in.len() >= 2).then_some((runner, signed_in))
        })
        .collect()
}

/// Name of the account `filter` narrows the library to.
pub(super) fn account_label(filter: &ViewFilter, accounts: &[StoreAccounts]) -> Option<String> {
    filter.account.as_ref().and_then(|acc| {
        accounts
            .iter()
            .find(|(r, _)| *r == acc.runner)
            .and_then(|(_, list)| {
                list.iter()
                    .find(|(id, _)| id == &acc.account_id)
                    .map(|(_, name)| name.clone())
            })
    })
}

impl LibraryView {
    /// Everything that belongs under the tabs and tools, or `None` when no row
    /// has anything to say.
    pub(super) fn render_toolbar_details(
        &mut self,
        filter: &ViewFilter,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rows: Vec<AnyElement> = [
            self.render_emulated_systems_bar(filter, cx),
            self.render_filter_chips(filter, cx),
            self.render_art_fetch_banner(cx),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!rows.is_empty()).then(|| v_flex().w_full().gap_2().children(rows).into_any_element())
    }

    /// The filters in effect, each removable, and Clear.
    fn render_filter_chips(
        &self,
        filter: &ViewFilter,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let user = models(cx).library.read(cx).user.clone();
        let col_tabs = views::all_collection_tabs(&user);
        let active_tab =
            chips::active_tab_for_collections(filter, self.active_tab.as_ref(), &col_tabs);
        let filter_chips = toolbar_filter_chips(filter, active_tab.as_ref(), &user, cx);
        if filter_chips.is_empty() {
            return None;
        }
        let active_account_label = account_label(filter, &signed_in_accounts(cx));
        let c = UiColors::of(cx);
        let chip_fg = legible(c.primary, &[c.bg], TEXT_CONTRAST, cx);
        let (chip_bg, chip_hover, chip_border) = (
            c.primary.opacity(0.14),
            c.primary.opacity(0.24),
            c.primary.opacity(0.36),
        );
        let chip_elements: Vec<AnyElement> = filter_chips
            .into_iter()
            .map(|chip| {
                let kind = chip.kind;
                let label = if kind == FilterChipKind::Account {
                    active_account_label.clone().unwrap_or(chip.label)
                } else {
                    chip.label
                };
                let remove_tip = t_args("library.toolbar.remove_filter", &[("label", &label)]);
                let chip_id = SharedString::from(format!("library-filter-chip-{}", kind.id()));
                h_flex()
                    .id(chip_id.clone())
                    .debug_selector(move || chip_id.to_string())
                    .keyboard_focusable(cx)
                    .flex_shrink_0()
                    .h(rems(1.6))
                    .pl_2p5()
                    .pr_1p5()
                    .gap_1()
                    .items_center()
                    .rounded_full()
                    .bg(chip_bg)
                    .border_1()
                    .border_color(chip_border)
                    .text_xs()
                    .font_medium()
                    .text_color(chip_fg)
                    .cursor_pointer()
                    .hover(move |s| s.bg(chip_hover))
                    .tooltip(move |window, cx| Tooltip::new(remove_tip.clone()).build(window, cx))
                    .child(div().max_w(rems(14.)).truncate().child(label))
                    .child(Icon::new(IconName::X).xsmall())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_filter(|f| chips::remove_filter_chip(f, kind), cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let clear_chips = Button::new("library-clear-filter-chips")
            .debug_selector(|| "library-clear-filter-chips".into())
            .xsmall()
            .ghost()
            .rounded_full()
            .label(t("library.toolbar.clear_filters"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.update_filter(ViewFilter::reset_filters, cx);
            }));

        Some(
            h_flex()
                .w_full()
                .items_center()
                .flex_wrap()
                .gap_1p5()
                .children(chip_elements)
                .child(clear_chips)
                .into_any_element(),
        )
    }
}
