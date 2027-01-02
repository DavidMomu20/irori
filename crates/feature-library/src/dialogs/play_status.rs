//! The dialog making or editing a play status of the user's own, with a name,
//! a colour, an icon and the built-in status it counts as, if any. Creating
//! one puts the games it was opened for in it.

use gpui_kit::component::dialog::Confirm;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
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
use crate::view::bulk::{edit_with_undo, status_message};

/// Longest name: menus and the game page show it in one line.
const MAX_NAME_CHARS: usize = 30;

/// What a status counts as: a built-in one, or none of them.
type Base = Option<PlayStatus>;

pub(super) fn base_label(base: Base) -> SharedString {
    base.map_or_else(
        || t("library.play_status.counts_as_none"),
        play_status::label,
    )
}

/// What the dialog is for.
enum Mode {
    /// A new status for these games.
    New(Vec<GameId>),
    /// The status with this id.
    Edit(String),
}

pub(crate) struct StatusDialog {
    mode: Mode,
    name: Entity<InputState>,
    look: LookPickerState,
    /// Picked by hand, as it can't be changed once the status is made.
    base: Option<Base>,
    _subscriptions: Vec<Subscription>,
}

impl StatusDialog {
    fn new(
        mode: Mode,
        from: Option<&CustomStatus>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(from.map(|s| s.name.clone()).unwrap_or_default())
                .placeholder(t("library.play_status.name_placeholder"))
                .validate(|name, _| name.chars().count() <= MAX_NAME_CHARS)
        });
        let look = LookPickerState::new(
            from.and_then(|s| s.colour.clone()),
            from.and_then(|s| s.icon.clone()),
            |this: &mut Self| &mut this.look,
            None,
            window,
            cx,
        );
        Self {
            _subscriptions: vec![subscribe_enter(&name, window, cx, Self::submit)],
            mode,
            name,
            look,
            base: from.map(|s| s.base),
        }
    }

    /// The name typed, when no other status, built-in or not, has it.
    fn name_result(&self, cx: &App) -> Result<String, NameError> {
        let user = &models(cx).library.read(cx).user;
        let taken: Vec<String> = user
            .custom_statuses
            .iter()
            .filter(|(id, _)| !matches!(&self.mode, Mode::Edit(edited) if edited == *id))
            .map(|(_, status)| status.name.clone())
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
        window.close_dialog(cx);
        let b = backend(cx);
        match &self.mode {
            Mode::New(games) if games.len() > 1 => edit_with_undo(
                games.clone(),
                status_message(&status.name, games.len()),
                move |userdata, games| {
                    userdata.create_custom_status(status, games);
                },
                window,
                cx,
            ),
            Mode::New(games) => {
                let games = games.clone();
                irori_ui::state::run_infallible(cx, async move {
                    b.userdata.create_custom_status(status, &games);
                })
                .detach();
            }
            Mode::Edit(id) => {
                let id = id.clone();
                irori_ui::state::run_infallible(cx, async move {
                    b.userdata.edit_custom_status(&id, status);
                })
                .detach();
            }
        }
    }

    /// The choice of what the status counts as, or what was chosen once it
    /// can't be changed.
    fn render_bases(&self, cx: &mut Context<Self>) -> AnyElement {
        if let (Mode::Edit(_), Some(base)) = (&self.mode, self.base) {
            return h_flex()
                .gap_1p5()
                .text_sm()
                .children(base.map(|status| {
                    Icon::new(play_status::icon(status))
                        .xsmall()
                        .text_color(play_status::color(status, cx))
                }))
                .child(base_label(base))
                .into_any_element();
        }
        let bases = PlayStatus::ALL.into_iter().map(Some).chain([None]);
        let pills = bases.enumerate().map(|(ix, base)| {
            let id = SharedString::from(format!("new-status-base-{ix}"));
            selectable_pill(id.clone(), base_label(base), self.base == Some(base), cx)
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
            .into_any_element()
    }
}

impl Render for StatusDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name_result(cx);
        let colours = self
            .look
            .render_colour(|this: &mut Self| &mut this.look, cx);
        let icons = self
            .look
            .render_icon(|this: &mut Self| &mut this.look, None, cx);
        let bases = self.render_bases(cx);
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
                            t(match self.mode {
                                Mode::New(_) => "library.categories.create",
                                Mode::Edit(_) => "library.common.save",
                            }),
                            cx.listener(|this, _, w, cx| this.submit(w, cx)),
                        )
                        .with_debug("new-status-create")
                        .with_disabled(name.is_err() || self.base.is_none()),
                    ),
            )
    }
}

/// Make a status and put `games` in it.
pub fn open_new_play_status_dialog(games: Vec<GameId>, window: &mut Window, cx: &mut App) {
    let title = t("library.play_status.new_title");
    open(title, Mode::New(games), None, window, cx);
}

/// Edit the status `id`.
pub(super) fn open_edit_play_status_dialog(id: String, window: &mut Window, cx: &mut App) {
    let user = models(cx).library.read(cx).user.clone();
    if let Some(status) = user.custom_statuses.get(&id) {
        let title = t("library.play_status.edit_title");
        open(title, Mode::Edit(id), Some(status), window, cx);
    }
}

fn open(
    title: SharedString,
    mode: Mode,
    from: Option<&CustomStatus>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| StatusDialog::new(mode, from, window, cx));
    let focus = view.read(cx).name.clone();
    open_modal_focused(title, 30.0, view, focus, window, cx);
}

#[cfg(test)]
#[path = "play_status_tests.rs"]
mod tests;
