use irori_services::play_status::UncountedStatusRecord;

use super::super::tests::{Device, rfc, t};
use super::*;

fn define(d: &mut Device, id: &str, name: &str, base: Option<PlayStatus>) {
    d.data.custom_statuses.insert(
        id.into(),
        CustomStatus {
            name: name.into(),
            base,
            colour: Some("green".into()),
            icon: None,
        },
    );
}

/// Put `game` in a play status, and in `custom` on top of it, as picking it
/// in a menu does.
fn pick(d: &mut Device, game: &str, status: Option<PlayStatus>, custom: Option<&str>, minute: i64) {
    let (since, custom) = (rfc(t(minute)), custom.map(String::from));
    d.data.play_status.remove(game);
    d.data.uncounted_status.remove(game);
    match (status, custom) {
        (Some(status), custom) => {
            let record = PlayStatusRecord {
                status,
                since,
                custom,
            };
            d.data.play_status.insert(game.into(), record);
        }
        (None, Some(custom)) => {
            let record = UncountedStatusRecord { custom, since };
            d.data.uncounted_status.insert(game.into(), record);
        }
        (None, None) => {}
    }
}

fn name<'a>(d: &'a Device, game: &str) -> Option<&'a str> {
    d.data.custom_status(game).map(|(_, s)| s.name.as_str())
}

fn assert_same(a: &Device, b: &Device) {
    assert_eq!(a.data.custom_statuses, b.data.custom_statuses);
    assert_eq!(a.data.play_status, b.data.play_status);
    assert_eq!(a.data.uncounted_status, b.data.uncounted_status);
}

/// Make `d` forget what an Irori without custom statuses never read: it
/// keeps and publishes the rest as it is.
fn sync_as_older(d: &mut Device, minute: i64, others: &[&Device]) {
    d.sync(t(minute), others);
    for regs in [&mut d.registers, &mut d.published.registers] {
        regs.custom_statuses.clear();
        regs.custom_status_games.clear();
    }
    d.data.custom_statuses.clear();
    d.data.uncounted_status.clear();
    for record in d.data.play_status.values_mut() {
        record.custom = None;
    }
}

/// Two synced computers, with game 1 in "100%" (Beaten) and game 2 in
/// "Rounds", which counts as none.
fn pair() -> (Device, Device) {
    let (mut a, mut b) = (Device::new("a"), Device::new("b"));
    define(&mut a, "done", "100%", Some(PlayStatus::Beaten));
    define(&mut a, "rounds", "Rounds", None);
    pick(&mut a, "gog:1", Some(PlayStatus::Beaten), Some("done"), 1);
    pick(&mut a, "gog:2", None, Some("rounds"), 1);
    a.sync(t(10), &[&b]);
    b.sync(t(11), &[&a]);
    a.sync(t(12), &[&b]);
    (a, b)
}

#[test]
fn statuses_their_games_and_every_change_reach_other_computers() {
    let (mut a, mut b) = pair();
    assert_same(&a, &b);
    assert_eq!(name(&b, "gog:1"), Some("100%"));
    assert_eq!(b.status("gog:1"), Some(PlayStatus::Beaten));
    assert_eq!(name(&b, "gog:2"), Some("Rounds"));
    assert_eq!(b.status("gog:2"), None);
    // Nothing to send when nothing changed.
    assert_eq!(a.sync(t(13), &[&b]).changed, 0);

    define(&mut b, "done", "Everything", Some(PlayStatus::Beaten));
    pick(&mut b, "gog:2", Some(PlayStatus::Beaten), Some("done"), 20);
    b.sync(t(21), &[&a]);
    a.sync(t(22), &[&b]);
    assert_eq!(name(&a, "gog:1"), Some("Everything"));
    assert_eq!(name(&a, "gog:2"), Some("Everything"));
    assert!(a.data.uncounted_status.is_empty());

    // Back to one that counts as none, then to none at all.
    pick(&mut a, "gog:1", None, Some("rounds"), 30);
    a.sync(t(31), &[&b]);
    b.sync(t(32), &[&a]);
    assert_eq!(name(&b, "gog:1"), Some("Rounds"));
    assert_eq!(b.status("gog:1"), None);
    pick(&mut b, "gog:1", None, None, 40);
    b.sync(t(41), &[&a]);
    a.sync(t(42), &[&b]);
    assert_eq!(name(&a, "gog:1"), None);
    assert!(a.data.uncounted_status.is_empty());
    assert_same(&a, &b);
}

#[test]
fn a_deleted_status_is_gone_everywhere_and_its_games_keep_the_base() {
    let (mut a, mut b) = pair();
    a.data.custom_statuses.clear();
    a.data.uncounted_status.clear();
    a.data.play_status.get_mut("gog:1").unwrap().custom = None;
    for minute in [20, 30] {
        a.sync(t(minute), &[&b]);
        b.sync(t(minute + 1), &[&a]);
    }
    for d in [&a, &b] {
        assert!(d.data.custom_statuses.is_empty());
        assert!(d.data.uncounted_status.is_empty());
        assert_eq!(d.data.play_status["gog:1"].custom, None);
        assert_eq!(d.status("gog:1"), Some(PlayStatus::Beaten));
    }
}

#[test]
fn a_game_changed_on_two_computers_keeps_the_last_and_says_so_once() {
    // Both orders: a status that counts as none against one that counts.
    for none_last in [true, false] {
        let (mut a, mut b) = pair();
        let (none_at, playing_at) = if none_last { (21, 20) } else { (20, 21) };
        pick(&mut a, "gog:1", None, Some("rounds"), none_at);
        a.tick(t(none_at));
        pick(&mut b, "gog:1", Some(PlayStatus::Playing), None, playing_at);
        b.tick(t(playing_at));
        let first = a.sync(t(30), &[&b]);
        let second = b.sync(t(31), &[&a]);
        let third = a.sync(t(32), &[&b]);

        assert_same(&a, &b);
        let (shown, status) = match none_last {
            true => (Some("Rounds"), None),
            false => (None, Some(PlayStatus::Playing)),
        };
        assert_eq!((name(&a, "gog:1"), a.status("gog:1")), (shown, status));
        let conflicts = [first, second, third].map(|m| m.conflicts.len());
        assert_eq!(conflicts.iter().sum::<usize>(), 1, "none last: {none_last}");
    }
}

#[test]
fn an_older_irori_between_two_newer_ones_loses_nothing() {
    let (mut a, mut c) = (Device::new("a"), Device::new("c"));
    // Its id wins every tie.
    let mut old = Device::new("z");
    define(&mut a, "done", "100%", Some(PlayStatus::Beaten));
    define(&mut a, "rounds", "Rounds", None);
    for game in ["gog:1", "gog:3"] {
        pick(&mut a, game, Some(PlayStatus::Beaten), Some("done"), 1);
    }
    pick(&mut a, "gog:2", None, Some("rounds"), 1);
    a.sync(t(10), &[&old]);
    for minute in [11, 21] {
        sync_as_older(&mut old, minute, &[&a]);
        a.sync(t(minute + 1), &[&old]);
        // The last one meets the older computer's file first.
        c.sync(t(minute + 2), &[&old, &a]);
    }
    assert_eq!(old.status("gog:1"), Some(PlayStatus::Beaten));
    for d in [&a, &c] {
        assert_eq!(name(d, "gog:1"), Some("100%"));
        assert_eq!(name(d, "gog:2"), Some("Rounds"));
    }

    // What the user changes there does count.
    pick(&mut old, "gog:1", Some(PlayStatus::Playing), None, 30);
    pick(&mut old, "gog:2", Some(PlayStatus::Playing), None, 30);
    sync_as_older(&mut old, 31, &[&a]);
    a.sync(t(32), &[&old]);
    c.sync(t(33), &[&old, &a]);
    for d in [&a, &c] {
        for game in ["gog:1", "gog:2"] {
            assert_eq!(name(d, game), None);
            assert_eq!(d.status(game), Some(PlayStatus::Playing));
        }
        assert_eq!(name(d, "gog:3"), Some("100%"));
        assert!(d.data.uncounted_status.is_empty());
    }
}

#[test]
fn statuses_with_the_same_name_made_apart_are_both_kept() {
    let (mut a, mut b) = (Device::new("a"), Device::new("b"));
    define(&mut a, "one", "Rounds", None);
    pick(&mut a, "gog:1", None, Some("one"), 1);
    define(&mut b, "two", "Rounds", Some(PlayStatus::Playing));
    pick(&mut b, "gog:2", Some(PlayStatus::Playing), Some("two"), 2);
    a.sync(t(10), &[&b]);
    b.sync(t(11), &[&a]);
    a.sync(t(12), &[&b]);
    assert_same(&a, &b);
    assert_eq!(a.data.custom_statuses.len(), 2);
    assert_eq!(a.status("gog:1"), None);
    assert_eq!(a.status("gog:2"), Some(PlayStatus::Playing));
}

#[test]
fn a_computer_that_only_sends_playtime_neither_sends_nor_takes_them() {
    let (a, _) = pair();
    let mut only = Device::new("p");
    only.scope = super::super::Scope::PlaytimeOnly;
    define(&mut only, "mine", "Mine", None);
    only.sync(t(20), &[&a]);
    assert_eq!(only.data.custom_statuses.len(), 1);
    assert!(only.published.registers.custom_statuses.is_empty());
    assert!(only.published.registers.custom_status_games.is_empty());
}

#[test]
fn a_status_set_and_cleared_on_an_older_irori_stays_cleared() {
    let (mut a, _) = pair();
    let mut old = Device::new("z");
    sync_as_older(&mut old, 20, &[&a]);
    pick(&mut old, "gog:2", Some(PlayStatus::Playing), None, 30);
    sync_as_older(&mut old, 31, &[&a]);
    a.sync(t(32), &[&old]);
    pick(&mut old, "gog:2", None, None, 40);
    sync_as_older(&mut old, 41, &[&a]);
    a.sync(t(42), &[&old]);
    assert_eq!(a.status("gog:2"), None);
    assert!(a.data.uncounted_status.is_empty());
}

#[test]
fn files_that_arrive_in_any_order_lose_no_change() {
    let (mut a, _) = pair();
    let mut old = Device::new("z");
    let mut c = Device::new("c");
    sync_as_older(&mut old, 20, &[&a]);
    c.sync(t(21), &[&a]);
    define(&mut a, "now", "Now", Some(PlayStatus::Playing));
    pick(&mut a, "gog:1", Some(PlayStatus::Playing), Some("now"), 30);
    pick(&mut a, "gog:2", Some(PlayStatus::Playing), Some("now"), 30);
    a.sync(t(31), &[]);
    sync_as_older(&mut old, 32, &[&a]);
    // What the older one passes on comes before the file with the picks.
    c.sync(t(33), &[&old]);
    assert_eq!(c.status("gog:1"), Some(PlayStatus::Playing));
    assert_eq!((name(&c, "gog:1"), name(&c, "gog:2")), (None, None));
    c.sync(t(34), &[&a]);
    a.sync(t(35), &[&c, &old]);
    assert_same(&a, &c);
    for game in ["gog:1", "gog:2"] {
        assert_eq!(name(&c, game), Some("Now"));
    }
}
