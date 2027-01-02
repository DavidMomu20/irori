//! The list of the user's own play statuses, to edit them or delete them with
//! an undo.

use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use irori_services::DeletedStatus;
use irori_services::play_status::CustomStatus;
use irori_ui::i18n::{t, t_args};
use irori_ui::theme::UiColors;
use irori_ui::{backend, categories, models};

use super::play_status::{base_label, open_edit_play_status_dialog};
use super::{CapsuleBtnExt as _, icon_btn, muted_sm, muted_xs, open_modal, outline_btn};
use crate::view::bulk::counted;

/// Delete the status `id`, with a notification to undo it. Returns what was
/// deleted.
fn delete_with_undo(id: &str, window: &mut Window, cx: &mut App) -> Option<DeletedStatus> {
    let user = models(cx).library.read(cx).user.clone();
    let deleted = user.capture_custom_status(id)?;
    let (b, id) = (backend(cx), id.to_string());
    irori_ui::state::run_infallible(cx, async move { b.userdata.delete_custom_status(&id) })
        .detach();
    let undone = deleted.clone();
    window.push_notification(
        Notification::info(deleted_text(&deleted))
            .id1::<DeletedStatus>(SharedString::from(deleted.id.clone()))
            .action(move |_, _, _| {
                let undone = undone.clone();
                Button::new("undo-delete-status")
                    .label(t("library.bulk.undo"))
                    .small()
                    .on_click(move |_, window, cx| undo(undone.clone(), window, cx))
            })
            .autohide(true),
        cx,
    );
    Some(deleted)
}

fn deleted_text(deleted: &DeletedStatus) -> SharedString {
    t_args(
        "library.play_status.deleted",
        &[("name", &deleted.status.name)],
    )
}

fn undo(deleted: DeletedStatus, window: &mut Window, cx: &mut App) {
    window.remove_notification1::<DeletedStatus>(SharedString::from(deleted.id.clone()), cx);
    let b = backend(cx);
    irori_ui::state::run_infallible(cx, async move {
        b.userdata.restore_custom_status(&deleted);
    })
    .detach();
}

struct StatusRow {
    id: String,
    status: CustomStatus,
    /// Library entries in it.
    games: usize,
}

fn status_rows(cx: &App) -> Vec<StatusRow> {
    let library = models(cx).library.read(cx);
    let mut games: HashMap<&str, usize> = HashMap::new();
    for game in &library.snapshot.games {
        if let Some((id, _)) = library.user.custom_status(&game.id().key()) {
            *games.entry(id).or_default() += 1;
        }
    }
    library
        .user
        .custom_statuses_by_name()
        .into_iter()
        .map(|(id, status)| StatusRow {
            id: id.to_string(),
            status: status.clone(),
            games: games.get(id).copied().unwrap_or(0),
        })
        .collect()
}

struct ManageStatusesDialog {
    rows: Vec<StatusRow>,
    /// Those deleted from here, offered back in place: the notification is
    /// out of reach behind the dialog.
    deleted: Vec<DeletedStatus>,
    _subscription: Subscription,
}

impl ManageStatusesDialog {
    fn new(cx: &mut Context<Self>) -> Self {
        let library = models(cx).library.clone();
        Self {
            rows: status_rows(cx),
            deleted: Vec::new(),
            _subscription: cx.observe(&library, |this, _, cx| {
                this.rows = status_rows(cx);
                cx.notify();
            }),
        }
    }

    fn render_row(ix: usize, row: &StatusRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (status, border) = (&row.status, UiColors::of(cx).border);
        let colour = categories::colour(status.colour.as_deref(), cx)
            .unwrap_or_else(|| UiColors::of(cx).muted);
        let about = [
            t_args(
                "library.play_status.counts_as_value",
                &[("status", &base_label(status.base))],
            ),
            counted(
                ("library.fields.games_one", "library.fields.games_other"),
                row.games,
                &[],
            ),
        ]
        .join(" · ");
        let (edit, delete) = (row.id.clone(), row.id.clone());
        h_flex()
            .w_full()
            .gap_2p5()
            .py_2()
            .border_b_1()
            .border_color(border)
            .child(
                Icon::new(categories::icon_by_name(
                    status.icon.as_deref(),
                    IconName::Sparkles,
                ))
                .small()
                .flex_shrink_0()
                .text_color(colour),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .truncate()
                            .child(SharedString::from(status.name.clone())),
                    )
                    .child(muted_xs(about.into(), cx)),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        icon_btn(
                            ("status-edit", ix),
                            IconName::Pencil,
                            t_args("library.play_status.edit", &[("name", &status.name)]),
                            move |_, w, cx| open_edit_play_status_dialog(edit.clone(), w, cx),
                        )
                        .with_debug("status-edit"),
                    )
                    .child(
                        icon_btn(
                            ("status-delete", ix),
                            IconName::Trash,
                            t_args("library.play_status.delete", &[("name", &status.name)]),
                            cx.listener(move |this, _, w, cx| {
                                this.deleted.retain(|d| d.id != delete);
                                this.deleted.extend(delete_with_undo(&delete, w, cx));
                            }),
                        )
                        .with_debug("status-delete"),
                    ),
            )
    }
}

fn render_deleted(ix: usize, deleted: &DeletedStatus, cx: &App) -> impl IntoElement + use<> {
    let undone = deleted.clone();
    h_flex()
        .w_full()
        .gap_2p5()
        .py_2()
        .border_b_1()
        .border_color(UiColors::of(cx).border)
        .child(
            muted_sm(deleted_text(deleted), cx)
                .flex_1()
                .min_w_0()
                .truncate(),
        )
        .child(
            outline_btn(
                ("status-undo", ix),
                t("library.bulk.undo"),
                move |_, w, cx| undo(undone.clone(), w, cx),
            )
            .with_debug("status-undo"),
        )
}

impl Render for ManageStatusesDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(ix, row)| Self::render_row(ix, row, cx))
            .collect();
        let deleted: Vec<_> = self
            .deleted
            .iter()
            .filter(|d| self.rows.iter().all(|row| row.id != d.id))
            .enumerate()
            .map(|(ix, deleted)| render_deleted(ix, deleted, cx))
            .collect();
        v_flex()
            .id("status-list")
            .max_h_96()
            .overflow_y_scroll()
            .when(rows.is_empty() && deleted.is_empty(), |list| {
                list.child(muted_sm(t("library.play_status.empty"), cx).py_4())
            })
            .children(rows)
            .children(deleted)
    }
}

pub fn open_manage_play_statuses_dialog(window: &mut Window, cx: &mut App) {
    let view = cx.new(ManageStatusesDialog::new);
    let title = t("library.play_status.manage_title");
    open_modal(title, 30.0, view, window, cx);
}
