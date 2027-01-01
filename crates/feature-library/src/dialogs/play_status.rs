//! The "New status" dialog: a play status of the user's own, with a name, a
//! colour, an icon and the built-in status it counts as, if any. Creating it
//! puts the game it was opened for in it.

use gpui_kit::component::dialog::Confirm;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
};
use irori_core::GameId;
use irori_services::play_status::{CustomStatus, EffectiveStatus, PlayStatus};
use irori_ui::components::close_modal_button;
use irori_ui::i18n::t;
use irori_ui::{backend, models, play_status};

use super::categories::{NameError, validate_name};
use super::collection_look::{LookPickerState, capsule_input};
use super::{
    CapsuleBtnExt as _, error_xs, field_block, muted_xs, open_modal_focused, primary_btn,
    selectable_pill, subscribe_enter, text,
};

/// Longest name: menus and the game page show it in one line.
const MAX_NAME_CHARS: usize = 30;

/// What a status counts as: a built-in one, or none of them.
type Base = Option<PlayStatus>;

pub(crate) struct NewStatusDialog {
    game: GameId,
    name: Entity<InputState>,
    look: LookPickerState,
    /// Picked by hand, as it can't be changed once the status is made.
    base: Option<Base>,
    _subscriptions: Vec<Subscription>,
}

impl NewStatusDialog {
    fn new(game: GameId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("library.play_status.name_placeholder"))
                .validate(|name, _| name.chars().count() <= MAX_NAME_CHARS)
        });
        let look = LookPickerState::new(
            None,
            None,
            |this: &mut Self| &mut this.look,
            None,
            window,
            cx,
        );
        Self {
            _subscriptions: vec![subscribe_enter(&name, window, cx, Self::submit)],
            game,
            name,
            look,
            base: None,
        }
    }

    /// The name typed, when no status, built-in or not, has it yet.
    fn name_result(&self, cx: &App) -> Result<String, NameError> {
        let user = &models(cx).library.read(cx).user;
        let taken: Vec<String> = user
            .custom_statuses
            .values()
            .map(|status| status.name.clone())
            .chain(
                EffectiveStatus::ALL
                    .into_iter()
                    .map(|status| play_status::label(status).to_string()),
            )
            .collect();
        validate_name(&text(&self.name, cx), &taken, None)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Ok(name), Some(base)) = (self.name_result(cx), self.base) else {
            return;
        };
        let status = CustomStatus {
            name,
            base,
            colour: self.look.colour.clone(),
            icon: self.look.icon.clone(),
        };
        let (b, game) = (backend(cx), self.game.clone());
        irori_ui::state::run_infallible(cx, async move {
            b.userdata.create_custom_status(status, &game);
        })
        .detach();
        window.close_dialog(cx);
    }

    fn render_bases(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bases = PlayStatus::ALL.into_iter().map(Some).chain([None]);
        let pills = bases.enumerate().map(|(ix, base)| {
            let id = SharedString::from(format!("new-status-base-{ix}"));
            selectable_pill(
                id.clone(),
                base.map_or_else(
                    || t("library.play_status.counts_as_none"),
                    play_status::label,
                ),
                self.base == Some(base),
                cx,
            )
            .debug_selector(move || id.to_string())
            .when_some(base, |pill, status| {
                pill.child(
                    Icon::new(play_status::icon(status))
                        .xsmall()
                        .text_color(play_status::color(status, cx)),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.base = Some(base);
                cx.notify();
            }))
        });
        v_flex()
            .gap_1p5()
            .child(h_flex().flex_wrap().gap_1p5().children(pills))
            .when(self.base == Some(None), |el| {
                el.child(muted_xs(t("library.play_status.counts_as_none_hint"), cx))
            })
            .child(muted_xs(t("library.play_status.counts_as_hint"), cx))
    }
}

impl Render for NewStatusDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name_result(cx);
        let colours = self
            .look
            .render_colour(|this: &mut Self| &mut this.look, cx);
        let icons = self
            .look
            .render_icon(|this: &mut Self| &mut this.look, None, cx);
        let bases = self.render_bases(cx).into_any_element();
        let max_height = (irori_ui::style::visible_size(window).height - window.rem_size() * 11.)
            .max(window.rem_size() * 9.);
        v_flex()
            .id("new-status-dialog")
            .debug_selector(|| "new-status-dialog".into())
            // Enter submits from the name field; the dialog's own handling of
            // it would close a form that isn't complete yet.
            .on_action(cx.listener(|_, _: &Confirm, _, _| {}))
            .w_full()
            .gap_3()
            .child(irori_ui::style::max_h_scroll(
                "new-status-body",
                max_height,
                v_flex()
                    .w_full()
                    .gap_3p5()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(capsule_input(&self.name, None, false, false, window, cx))
                            .when(name == Err(NameError::Exists), |el| {
                                el.child(error_xs(t("library.play_status.name_exists"), cx))
                            }),
                    )
                    .child(field_block(
                        t("library.play_status.counts_as"),
                        None,
                        bases,
                        cx,
                    ))
                    .child(field_block(
                        t("library.categories.colour"),
                        None,
                        colours,
                        cx,
                    ))
                    .child(field_block(t("library.collection.icon"), None, icons, cx)),
            ))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(close_modal_button(
                        "new-status-cancel",
                        t("library.common.cancel"),
                    ))
                    .child(
                        primary_btn(
                            "new-status-create",
                            t("library.categories.create"),
                            cx.listener(|this, _, w, cx| this.submit(w, cx)),
                        )
                        .with_debug("new-status-create")
                        .with_disabled(name.is_err() || self.base.is_none()),
                    ),
            )
    }
}

pub fn open_new_play_status_dialog(game: GameId, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| NewStatusDialog::new(game, window, cx));
    let focus = view.read(cx).name.clone();
    open_modal_focused(
        t("library.play_status.new_title"),
        30.0,
        view,
        focus,
        window,
        cx,
    );
}

#[cfg(test)]
#[path = "play_status_tests.rs"]
mod tests;
