//! Play status on every screen that shows or sets it: its names, colours and
//! icons, the menu that sets it and the button the game page shows. Setting
//! a status writes the library file, so it runs off the UI thread.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::{
    AnyElement, App, ElementId, Hsla, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};
use irori_core::GameId;
use irori_services::UserData;
use irori_services::play_status::{CustomStatus, EffectiveStatus, PlayStatus, StatusPick};

use crate::i18n::t;
use crate::{backend, categories, hooks, models};

/// "Play status", for menus and headings.
pub fn title() -> SharedString {
    t("ui.play_status.title")
}

/// Name of a status ("Plan to play", "Beaten").
pub fn label(status: impl Into<EffectiveStatus>) -> SharedString {
    t(match status.into() {
        EffectiveStatus::Beaten => "ui.play_status.beaten",
        EffectiveStatus::Playing => "ui.play_status.playing",
        EffectiveStatus::PlanToPlay => "ui.play_status.plan_to_play",
        EffectiveStatus::Played => "ui.play_status.played",
        EffectiveStatus::OnHold => "ui.play_status.on_hold",
        EffectiveStatus::Abandoned => "ui.play_status.abandoned",
        EffectiveStatus::NotPlayed => "ui.play_status.not_played",
    })
}

/// Colour of a status in charts, legends and badges, from the theme's own
/// status and chart colours so it reads on every theme.
pub fn color(status: impl Into<EffectiveStatus>, cx: &App) -> Hsla {
    let theme = cx.theme();
    match status.into() {
        EffectiveStatus::Beaten => theme.success,
        EffectiveStatus::Playing => theme.info,
        EffectiveStatus::PlanToPlay => theme.chart_5,
        // The two groups without a status the user set stay neutral.
        EffectiveStatus::Played => theme.muted_foreground.opacity(0.75),
        EffectiveStatus::OnHold => theme.warning,
        EffectiveStatus::Abandoned => theme.danger,
        EffectiveStatus::NotPlayed => theme.muted_foreground.opacity(0.3),
    }
}

pub fn icon(status: impl Into<EffectiveStatus>) -> IconName {
    match status.into() {
        EffectiveStatus::Beaten => IconName::Trophy,
        EffectiveStatus::Playing => IconName::CirclePlay,
        EffectiveStatus::PlanToPlay => IconName::Bookmark,
        EffectiveStatus::Played => IconName::CircleCheck,
        EffectiveStatus::OnHold => IconName::CirclePause,
        EffectiveStatus::Abandoned => IconName::CircleX,
        EffectiveStatus::NotPlayed => IconName::CircleDashed,
    }
}

/// Set a game's status, or clear it with `None`.
pub fn set(id: &GameId, status: Option<PlayStatus>, cx: &mut App) {
    let (b, id) = (backend(cx), id.clone());
    crate::state::run_infallible(cx, async move {
        b.userdata.set_play_status(&id, status);
    })
    .detach();
}

/// The status the user set for a game.
pub fn of(id: &GameId, cx: &App) -> Option<PlayStatus> {
    models(cx).library.read(cx).user.play_status(&id.key())
}

/// How a game's status shows: its own name, colour and icon when it is one
/// the user made, else those of the built-in one.
pub struct StatusLook {
    pub label: SharedString,
    pub color: Hsla,
    pub icon: IconName,
}

/// How a status shows; `None` without one, or for one the user deleted.
pub fn look(pick: Option<StatusPick>, cx: &App) -> Option<StatusLook> {
    match pick? {
        StatusPick::BuiltIn(status) => Some(built_in_look(status, cx)),
        StatusPick::Custom(id) => {
            let user = &models(cx).library.read(cx).user;
            Some(custom_look(user.custom_statuses.get(&id)?, cx))
        }
    }
}

fn built_in_look(status: PlayStatus, cx: &App) -> StatusLook {
    StatusLook {
        label: label(status),
        color: color(status, cx),
        icon: icon(status),
    }
}

fn custom_look(status: &CustomStatus, cx: &App) -> StatusLook {
    StatusLook {
        label: status.name.clone().into(),
        color: categories::colour(status.colour.as_deref(), cx)
            .unwrap_or_else(|| color(status.base.map_or(EffectiveStatus::Played, Into::into), cx)),
        icon: categories::icon_by_name(status.icon.as_deref(), IconName::Sparkles),
    }
}

/// Add one checked item per status to `menu`, the built-in ones first, then
/// one making a new status, one managing those the user made, and one
/// clearing the status when there is one.
pub fn menu(menu: PopupMenu, id: &GameId, window: &Window, cx: &App) -> PopupMenu {
    menu_many_with(menu, vec![id.clone()], window, cx, |ids, pick, _, cx| {
        let b = backend(cx);
        crate::state::run_infallible(cx, async move {
            match (pick, ids.first()) {
                (Some(StatusPick::Custom(id)), _) => b.userdata.set_custom_status(&ids, &id),
                (Some(StatusPick::BuiltIn(status)), Some(game)) => {
                    b.userdata.set_play_status(game, Some(status));
                }
                (None, Some(game)) => b.userdata.set_play_status(game, None),
                (_, None) => {}
            }
        })
        .detach();
    })
}

/// [`menu`] for several games. A status is checked when every one of them
/// has it, and clearing is offered when any has one. Picks go to `on_pick`
/// (with the games and the status, `None` to clear it), so callers can offer
/// an undo.
pub fn menu_many_with(
    menu: PopupMenu,
    ids: Vec<GameId>,
    window: &Window,
    cx: &App,
    on_pick: impl Fn(Vec<GameId>, Option<StatusPick>, &mut Window, &mut App) + 'static,
) -> PopupMenu {
    let on_pick = Rc::new(on_pick);
    let user = models(cx).library.read(cx).user.clone();
    let current: Vec<Option<StatusPick>> =
        ids.iter().map(|id| user.status_pick(&id.key())).collect();
    let shared = current
        .first()
        .cloned()
        .flatten()
        .filter(|first| current.iter().all(|s| s.as_ref() == Some(first)));
    // The user can make more statuses than a small window has room for.
    let mut menu = menu
        .scrollable(true)
        .max_h(crate::style::clamped_dropdown_max_h(24.0, window));
    for (pick, look) in choices(&user, cx) {
        let (ids, on_pick) = (ids.clone(), on_pick.clone());
        menu = menu.item(
            PopupMenuItem::new(look.label)
                .icon(Icon::new(look.icon))
                .checked(shared.as_ref() == Some(&pick))
                .on_click(move |_, window, cx| {
                    on_pick(ids.clone(), Some(pick.clone()), window, cx);
                }),
        );
    }
    let new_for = ids.clone();
    menu = menu.separator().item(
        PopupMenuItem::new(t("ui.play_status.new"))
            .icon(Icon::new(IconName::Plus))
            .on_click(move |_, window, cx| {
                hooks::open_new_play_status(new_for.clone(), window, cx);
            }),
    );
    if !user.custom_statuses.is_empty() {
        menu = menu.item(
            PopupMenuItem::new(t("ui.play_status.manage"))
                .icon(Icon::new(IconName::Settings2))
                .on_click(|_, window, cx| hooks::open_manage_play_statuses(window, cx)),
        );
    }
    if current.iter().any(Option::is_some) {
        menu = menu.item(
            PopupMenuItem::new(t("ui.play_status.clear"))
                .icon(Icon::new(IconName::X))
                .on_click(move |_, window, cx| on_pick(ids.clone(), None, window, cx)),
        );
    }
    menu
}

/// Every status there is to pick, the built-in ones first.
fn choices(user: &UserData, cx: &App) -> Vec<(StatusPick, StatusLook)> {
    let built_in = PlayStatus::ALL
        .into_iter()
        .map(|status| (StatusPick::BuiltIn(status), built_in_look(status, cx)));
    let custom = user
        .custom_statuses_by_name()
        .into_iter()
        .map(|(id, status)| (StatusPick::Custom(id.to_string()), custom_look(status, cx)));
    built_in.chain(custom).collect()
}

/// An outline pill naming the game's status after a dot in its colour,
/// opening [`menu`]. Without a status it reads "Set status". Long names
/// are cut short to fit the row it sits in.
pub fn button(element_id: impl Into<ElementId>, id: &GameId, cx: &App) -> AnyElement {
    let pick = models(cx).library.read(cx).user.status_pick(&id.key());
    let (text, dot) = match look(pick, cx) {
        Some(look) => (look.label, look.color),
        None => (t("ui.play_status.set"), cx.theme().muted_foreground),
    };
    let id = id.clone();
    Button::new(element_id)
        .outline()
        .small()
        .rounded(px(999.))
        .min_w_0()
        .max_w_full()
        .tooltip(t("ui.play_status.title"))
        .accessibility_label(text.clone())
        .dropdown_caret(true)
        .child(
            h_flex()
                .min_w_0()
                .gap_1p5()
                .items_center()
                .child(div().size_2().flex_shrink_0().rounded_full().bg(dot))
                .child(div().min_w_0().truncate().child(text)),
        )
        .dropdown_menu(move |m, window, cx| menu(m, &id, window, cx))
        .into_any_element()
}
