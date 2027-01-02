use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Modifiers, TestAppContext, VisualTestContext,
    WindowBounds, WindowOptions, px, size,
};
use irori_core::{GameId, Runner};
use irori_services::PlayStatus;

use super::*;
use crate::LibraryView;

/// A library window with the dialog open for `game`.
fn open(cx: &mut TestAppContext, game: &GameId) -> AnyWindowHandle {
    let (window, _) = cx
        .update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        Default::default(),
                        size(px(1280.), px(800.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| LibraryView::new(window, cx)),
            )
        })
        .expect("window opens");
    reopen(cx, window, game);
    window
}

fn reopen(cx: &mut TestAppContext, window: AnyWindowHandle, game: &GameId) {
    cx.update_window(window, |_, window, cx| {
        open_new_play_status_dialog(vec![game.clone()], window, cx);
    })
    .unwrap();
    settle(cx, window);
}

/// Run until the saved user data is as `is` says: edits run off the UI
/// thread.
fn wait_for(cx: &mut TestAppContext, what: &str, is: impl Fn(&irori_services::UserData) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let backend = cx.read(irori_ui::backend);
    while !is(&backend.userdata.snapshot()) {
        assert!(std::time::Instant::now() < deadline, "{what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    cx.run_until_parked();
}

fn settle(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..3 {
        cx.update_window(window, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, selector: &'static str) {
    let mut vcx = VisualTestContext::from_window(window, cx);
    let bounds = vcx.debug_bounds(selector).expect("drawn");
    vcx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx, window);
}

fn dialog_open(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    cx.update_window(window, |_, window, cx| window.has_active_dialog(cx))
        .unwrap()
}

#[gpui_kit::test]
fn making_a_status_needs_a_free_name_and_a_base(cx: &mut TestAppContext) {
    let backend = crate::ui_tests::start(cx);
    let game = GameId::new(Runner::Gog, "3");
    let window = open(cx, &game);

    // No base yet: Enter makes nothing.
    cx.simulate_input(window, "100%");
    cx.simulate_keystrokes(window, "enter");
    settle(cx, window);
    assert!(dialog_open(cx, window));
    assert!(backend.userdata.snapshot().custom_statuses.is_empty());

    let beaten = PlayStatus::ALL
        .iter()
        .position(|s| *s == PlayStatus::Beaten)
        .unwrap();
    assert_eq!(beaten, 4, "the pill clicked below");
    click(cx, window, "new-status-base-4");
    click(cx, window, "new-status-create");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while backend.userdata.snapshot().custom_statuses.is_empty() {
        assert!(std::time::Instant::now() < deadline, "never created");
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    settle(cx, window);
    assert!(!dialog_open(cx, window));
    let user = backend.userdata.snapshot();
    let (_, status) = user.custom_status(&game.key()).expect("game in the status");
    assert_eq!(
        (status.name.as_str(), status.base),
        ("100%", Some(PlayStatus::Beaten))
    );
    let look = cx
        .read(|cx| {
            let pick = models(cx).library.read(cx).user.status_pick(&game.key());
            irori_ui::play_status::look(pick, cx)
        })
        .expect("a status shows");
    assert_eq!(look.label.as_ref(), "100%");

    // A name too long for the menus isn't taken in.
    reopen(cx, window, &game);
    cx.simulate_input(window, &"a".repeat(MAX_NAME_CHARS + 20));
    click(cx, window, "new-status-base-4");
    click(cx, window, "new-status-create");
    settle(cx, window);
    let names = || {
        let user = backend.userdata.snapshot();
        let longest = user
            .custom_statuses
            .values()
            .map(|s| s.name.chars().count());
        longest.max()
    };
    while names() == Some(4) {
        assert!(std::time::Instant::now() < deadline, "never created");
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert_eq!(names(), Some(MAX_NAME_CHARS));
    settle(cx, window);

    // Neither that name nor a built-in one is free, whatever its case.
    for name in ["100%", "beaten"] {
        reopen(cx, window, &game);
        cx.simulate_input(window, name);
        click(cx, window, "new-status-base-4");
        click(cx, window, "new-status-create");
        assert!(dialog_open(cx, window), "{name} is taken");
        cx.update_window(window, |_, window, cx| window.close_dialog(cx))
            .unwrap();
        settle(cx, window);
    }
    assert_eq!(backend.userdata.snapshot().custom_statuses.len(), 2);

    // The pill after the built-in ones makes one that counts as none.
    reopen(cx, window, &game);
    cx.simulate_input(window, "A few rounds");
    click(cx, window, "new-status-base-6");
    click(cx, window, "new-status-create");
    while backend.userdata.snapshot().custom_statuses.len() == 2 {
        assert!(std::time::Instant::now() < deadline, "never created");
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    let user = backend.userdata.snapshot();
    let (_, status) = user.custom_status(&game.key()).expect("game in the status");
    assert_eq!((status.name.as_str(), status.base), ("A few rounds", None));
    assert_eq!(user.play_status(&game.key()), None);
}

#[gpui_kit::test]
fn a_status_for_several_games_is_edited_deleted_and_brought_back(cx: &mut TestAppContext) {
    crate::ui_tests::start(cx);
    let games = [GameId::new(Runner::Gog, "3"), GameId::new(Runner::Gog, "4")];
    let window = open(cx, &games[0]);
    cx.update_window(window, |_, window, cx| {
        window.close_dialog(cx);
        open_new_play_status_dialog(games.to_vec(), window, cx);
    })
    .unwrap();
    settle(cx, window);
    let all_in = |name: &'static str| {
        let keys = games.each_ref().map(GameId::key);
        move |user: &irori_services::UserData| {
            keys.iter()
                .all(|key| user.custom_status(key).is_some_and(|(_, s)| s.name == name))
        }
    };

    cx.simulate_input(window, "Co-op");
    click(cx, window, "new-status-base-2");
    click(cx, window, "new-status-create");
    wait_for(cx, "never created", all_in("Co-op"));

    // Editing keeps its own name free and its base out of reach.
    cx.update_window(window, |_, window, cx| {
        crate::open_manage_play_statuses_dialog(window, cx);
    })
    .unwrap();
    settle(cx, window);
    click(cx, window, "status-edit");
    let mut vcx = VisualTestContext::from_window(window, cx);
    assert!(vcx.debug_bounds("new-status-dialog").is_some());
    assert!(vcx.debug_bounds("new-status-base-2").is_none());
    cx.simulate_keystrokes(window, "end");
    cx.simulate_input(window, " nights");
    cx.simulate_keystrokes(window, "enter");
    wait_for(cx, "never edited", all_in("Co-op nights"));
    settle(cx, window);

    click(cx, window, "status-delete");
    let key = games[1].key();
    wait_for(cx, "never deleted", |user| {
        user.custom_statuses.is_empty() && user.play_status(&key) == Some(PlayStatus::Playing)
    });
    settle(cx, window);
    click(cx, window, "status-undo");
    wait_for(cx, "never brought back", all_in("Co-op nights"));
}
