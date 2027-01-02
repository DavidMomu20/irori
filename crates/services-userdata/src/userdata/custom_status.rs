//! Play statuses the user made ([`CustomStatus`]): creating one, putting
//! games in it and reading it back. A game in one also holds its base status,
//! which is all the rest of Irori needs to know, or none when the status
//! has no base.

use std::collections::BTreeMap;

use irori_core::{GameId, util};

use super::{UserData, UserDataService, apply_play_status};
use crate::play_status::{CustomStatus, StatusPick, UncountedStatusRecord};

/// A deleted status and the games it had, to undo the deletion.
#[derive(Debug, Clone)]
pub struct DeletedStatus {
    pub id: String,
    pub status: CustomStatus,
    games: BTreeMap<String, DeletedStatusGame>,
}

#[derive(Debug, Clone)]
struct DeletedStatusGame {
    since: String,
    /// When its built-in status last changed. Another time means that the
    /// user has picked a status for it since.
    last_change: Option<String>,
}

fn last_change(d: &UserData, key: &str) -> Option<String> {
    Some(d.status_history.get(key)?.last()?.at.clone())
}

impl UserData {
    /// The user's own status a game is in and its id. `None` when it has
    /// none, or one that isn't defined here (an older backup, another
    /// computer): the game then shows its base status.
    pub fn custom_status(&self, key: &str) -> Option<(&str, &CustomStatus)> {
        let (id, base) = match self.play_status.get(key) {
            Some(record) => (record.custom.as_ref()?, Some(record.status)),
            None => (&self.uncounted_status.get(key)?.custom, None),
        };
        let (id, status) = self.custom_statuses.get_key_value(id)?;
        (status.base == base).then_some((id.as_str(), status))
    }

    /// The user's own statuses with their ids, by name.
    pub fn custom_statuses_by_name(&self) -> Vec<(&str, &CustomStatus)> {
        let mut statuses: Vec<_> = self
            .custom_statuses
            .iter()
            .map(|(id, status)| (id.as_str(), status))
            .collect();
        util::sort_by_cached_key(&mut statuses, |(_, status)| status.name.to_lowercase());
        statuses
    }

    /// The status the user picked for a game, as menus mark it.
    pub fn status_pick(&self, key: &str) -> Option<StatusPick> {
        match self.custom_status(key) {
            Some((id, _)) => Some(StatusPick::Custom(id.to_string())),
            None => self.play_status(key).map(StatusPick::BuiltIn),
        }
    }

    /// The status `id` with the games in it, kept to undo its deletion.
    pub fn capture_custom_status(&self, id: &str) -> Option<DeletedStatus> {
        let status = self.custom_statuses.get(id)?.clone();
        let counted = self
            .play_status
            .iter()
            .filter(|(_, r)| r.custom.as_deref() == Some(id))
            .map(|(key, r)| (key, &r.since));
        let uncounted = self
            .uncounted_status
            .iter()
            .filter(|(_, r)| r.custom == id)
            .map(|(key, r)| (key, &r.since));
        let games = counted
            .chain(uncounted)
            .map(|(key, since)| {
                let game = DeletedStatusGame {
                    since: since.clone(),
                    last_change: last_change(self, key),
                };
                (key.clone(), game)
            })
            .collect();
        Some(DeletedStatus {
            id: id.to_string(),
            status,
            games,
        })
    }

    /// Delete the status `id`: its games go back to its base status, set when
    /// they were, or to none when it has no base.
    fn delete_custom_status(&mut self, id: &str) -> bool {
        if self.custom_statuses.remove(id).is_none() {
            return false;
        }
        for record in self.play_status.values_mut() {
            if record.custom.as_deref() == Some(id) {
                record.custom = None;
            }
        }
        self.uncounted_status.retain(|_, r| r.custom != id);
        true
    }

    /// Undo a deletion, leaving alone the games whose status the user has
    /// changed since.
    fn restore_custom_status(&mut self, deleted: &DeletedStatus) -> bool {
        if self.custom_statuses.contains_key(&deleted.id) {
            return false;
        }
        self.custom_statuses
            .insert(deleted.id.clone(), deleted.status.clone());
        for (key, game) in &deleted.games {
            if self.play_status(key) != deleted.status.base
                || self.custom_status(key).is_some()
                || last_change(self, key) != game.last_change
            {
                continue;
            }
            match self.play_status.get_mut(key) {
                Some(record) => record.custom = Some(deleted.id.clone()),
                None => {
                    self.uncounted_status.insert(
                        key.clone(),
                        UncountedStatusRecord {
                            custom: deleted.id.clone(),
                            since: game.since.clone(),
                        },
                    );
                }
            }
        }
        true
    }

    /// Move the status of `from` to `to`, unless that one has its own.
    pub(super) fn carry_over_status(&mut self, from: &str, to: &str) {
        let record = self.play_status.remove(from);
        let uncounted = self.uncounted_status.remove(from);
        if self.play_status.contains_key(to) || self.uncounted_status.contains_key(to) {
            return;
        }
        if let Some(record) = record {
            self.play_status.insert(to.to_string(), record);
        } else if let Some(uncounted) = uncounted {
            self.uncounted_status.insert(to.to_string(), uncounted);
        }
    }

    /// Give every copy in `keys` the status set last in any of them.
    pub(super) fn share_latest_status(&mut self, keys: &[String]) {
        let time = |since: &str| util::parse_rfc3339(since).unwrap_or(i64::MIN);
        let counted = keys
            .iter()
            .filter_map(|k| self.play_status.get(k))
            .max_by_key(|r| time(&r.since))
            .cloned();
        let uncounted = keys
            .iter()
            .filter(|k| !self.play_status.contains_key(*k))
            .filter_map(|k| self.uncounted_status.get(k))
            .max_by_key(|r| time(&r.since))
            .cloned();
        match (counted, uncounted) {
            (Some(record), uncounted)
                if uncounted
                    .as_ref()
                    .is_none_or(|u| time(&record.since) >= time(&u.since)) =>
            {
                for key in keys {
                    self.uncounted_status.remove(key);
                    self.play_status.insert(key.clone(), record.clone());
                }
            }
            (_, Some(record)) => {
                for key in keys {
                    self.play_status.remove(key);
                    self.uncounted_status.insert(key.clone(), record.clone());
                }
            }
            (_, None) => {}
        }
    }
}

/// Put `keys` in the custom status `id`, dated `now`. A game that was already
/// in its base status keeps that date and gets no new history entry, so
/// going from Beaten to a status based on it isn't beating it again. Without
/// a base the game's built-in status is cleared, keeping its history.
/// Returns whether that status exists.
fn apply_custom_status(d: &mut UserData, keys: &[String], id: &str, now: &str) -> bool {
    let Some(base) = d.custom_statuses.get(id).map(|status| status.base) else {
        return false;
    };
    if base.is_none() {
        for key in keys {
            if d.custom_status(key)
                .is_some_and(|(current, _)| current == id)
            {
                continue;
            }
            apply_play_status(d, std::slice::from_ref(key), None, now);
            d.uncounted_status.insert(
                key.clone(),
                UncountedStatusRecord {
                    custom: id.to_string(),
                    since: now.to_string(),
                },
            );
        }
        return true;
    }
    apply_play_status(d, keys, base, now);
    for key in keys {
        if let Some(record) = d.play_status.get_mut(key) {
            record.custom = Some(id.to_string());
        }
    }
    true
}

/// The one game an edit is about, to announce just that one.
fn only(games: &[GameId]) -> Option<&GameId> {
    match games {
        [game] => Some(game),
        _ => None,
    }
}

impl UserDataService {
    /// Put games, and every other copy of them, in one of the user's own
    /// statuses, in one change.
    pub fn set_custom_status(&self, games: &[GameId], id: &str) {
        let now = util::now_rfc3339();
        let keys = self.keys_with_copies(games);
        self.update_if(only(games), |d| apply_custom_status(d, &keys, id, &now));
    }

    /// Create a status and put `games` in it, in one change. Returns its id.
    pub fn create_custom_status(&self, status: CustomStatus, games: &[GameId]) -> String {
        let id = format!("p-{}", uuid::Uuid::new_v4().simple());
        let now = util::now_rfc3339();
        let keys = self.keys_with_copies(games);
        self.update_if(only(games), |d| {
            d.custom_statuses.insert(id.clone(), status);
            apply_custom_status(d, &keys, &id, &now)
        });
        id
    }

    /// Change the name, colour and icon of a status. It keeps its base (see
    /// [`CustomStatus`]).
    pub fn edit_custom_status(&self, id: &str, edited: CustomStatus) {
        self.update_if(None, |d| {
            let Some(status) = d.custom_statuses.get_mut(id) else {
                return false;
            };
            *status = CustomStatus {
                base: status.base,
                ..edited
            };
            true
        });
    }

    /// Delete a status. Its games go back to its base status, or to none.
    pub fn delete_custom_status(&self, id: &str) {
        self.update_if(None, |d| d.delete_custom_status(id));
    }

    /// Undo [`Self::delete_custom_status`].
    pub fn restore_custom_status(&self, deleted: &DeletedStatus) {
        self.update_if(None, |d| d.restore_custom_status(deleted));
    }
}

#[cfg(test)]
mod tests {
    use irori_core::{EventBus, Runner};

    use super::*;
    use crate::play_status::{PlayStatus, times_set};

    fn status(name: &str, base: impl Into<Option<PlayStatus>>) -> CustomStatus {
        CustomStatus {
            name: name.into(),
            base: base.into(),
            colour: Some("green".into()),
            icon: None,
        }
    }

    /// A library with the status `done` ("100%", based on Beaten).
    fn library() -> UserData {
        let mut d = UserData::default();
        d.custom_statuses
            .insert("done".into(), status("100%", PlayStatus::Beaten));
        d
    }

    #[test]
    fn a_status_on_the_same_base_is_not_beating_the_game_again() {
        let (mut d, keys) = (library(), ["gog:1".to_string()]);
        apply_play_status(
            &mut d,
            &keys,
            Some(PlayStatus::Beaten),
            "2026-03-01T10:00:00Z",
        );
        assert!(apply_custom_status(
            &mut d,
            &keys,
            "done",
            "2026-05-01T10:00:00Z"
        ));
        assert_eq!(d.custom_status("gog:1").map(|(id, _)| id), Some("done"));
        assert_eq!(d.play_status("gog:1"), Some(PlayStatus::Beaten));
        assert_eq!(
            times_set(
                &d.status_history["gog:1"],
                d.play_status.get("gog:1"),
                PlayStatus::Beaten
            ),
            ["2026-03-01T10:00:00Z"]
        );

        // Picking Beaten itself leaves the custom status and keeps the date.
        apply_play_status(
            &mut d,
            &keys,
            Some(PlayStatus::Beaten),
            "2026-06-01T10:00:00Z",
        );
        assert_eq!(d.custom_status("gog:1"), None);
        assert_eq!(d.play_status["gog:1"].since, "2026-03-01T10:00:00Z");
        assert_eq!(d.status_history["gog:1"].len(), 1);
    }

    #[test]
    fn a_status_on_another_base_is_a_real_change() {
        let (mut d, keys) = (library(), ["gog:1".to_string()]);
        apply_play_status(
            &mut d,
            &keys,
            Some(PlayStatus::Playing),
            "2026-03-01T10:00:00Z",
        );
        apply_custom_status(&mut d, &keys, "done", "2026-05-01T10:00:00Z");
        assert_eq!(d.play_status["gog:1"].since, "2026-05-01T10:00:00Z");
        assert_eq!(d.status_history["gog:1"].len(), 2);
        // Clearing the status clears both.
        apply_play_status(&mut d, &keys, None, "2026-06-01T10:00:00Z");
        assert_eq!(d.custom_status("gog:1"), None);
        assert!(!d.play_status.contains_key("gog:1"));
    }

    #[test]
    fn an_unknown_status_changes_nothing_and_shows_the_base() {
        let (mut d, keys) = (library(), ["gog:1".to_string()]);
        assert!(!apply_custom_status(
            &mut d,
            &keys,
            "gone",
            "2026-05-01T10:00:00Z"
        ));
        assert!(d.play_status.is_empty());

        apply_custom_status(&mut d, &keys, "done", "2026-05-01T10:00:00Z");
        d.custom_statuses.clear();
        assert_eq!(d.custom_status("gog:1"), None);
        assert_eq!(d.play_status("gog:1"), Some(PlayStatus::Beaten));
    }

    /// What an Irori without custom statuses reads of a game's status.
    #[derive(serde::Deserialize)]
    struct OldRecord {
        status: PlayStatus,
    }

    #[derive(serde::Deserialize)]
    struct OldLibrary {
        play_status: std::collections::BTreeMap<String, OldRecord>,
    }

    #[test]
    fn older_and_newer_versions_read_each_other() {
        let mut d = library();
        d.favourites.insert("gog:1".into());
        apply_custom_status(
            &mut d,
            &["gog:1".to_string()],
            "done",
            "2026-05-01T10:00:00Z",
        );
        let json = serde_json::to_string(&d).unwrap();
        let old: OldLibrary = serde_json::from_str(&json).unwrap();
        assert_eq!(old.play_status["gog:1"].status, PlayStatus::Beaten);

        let back: UserData = serde_json::from_str(&json).unwrap();
        assert_eq!(back.custom_status("gog:1"), d.custom_status("gog:1"));

        // A library saved before custom statuses, and one that uses none.
        let before =
            r#"{"play_status":{"gog:1":{"status":"beaten","since":"2026-05-01T10:00:00Z"}}}"#;
        let read: UserData = serde_json::from_str(before).unwrap();
        assert_eq!(read.play_status("gog:1"), Some(PlayStatus::Beaten));
        assert!(!serde_json::to_string(&read).unwrap().contains("custom"));
    }

    #[test]
    fn a_created_status_reaches_every_copy_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let _ = irori_core::Paths::init(irori_core::Paths::under(dir.path()));
        let (gog, steam) = (
            GameId::new(Runner::Gog, "1"),
            GameId::new(Runner::Steam, "2"),
        );
        let service = UserDataService::load(EventBus::new());
        service.set_copy_groups(&[vec![gog.clone(), steam.clone()].into()]);
        let id = service.create_custom_status(
            status("100%", PlayStatus::Beaten),
            std::slice::from_ref(&gog),
        );

        let user = UserDataService::load(EventBus::new()).snapshot();
        for copy in [&gog, &steam] {
            let (in_id, custom) = user.custom_status(&copy.key()).expect("in the status");
            assert_eq!((in_id, custom.name.as_str()), (id.as_str(), "100%"));
        }
    }

    /// [`library`] with the status `rounds`, which has no base.
    fn library_with_uncounted() -> UserData {
        let mut d = library();
        d.custom_statuses
            .insert("rounds".into(), status("A few rounds", None));
        d
    }

    fn in_status<'a>(d: &'a UserData, key: &str) -> Option<&'a str> {
        d.custom_status(key).map(|(id, _)| id)
    }

    #[test]
    fn a_status_without_a_base_counts_as_no_status() {
        let (mut d, keys) = (library_with_uncounted(), ["gog:1".to_string()]);
        apply_custom_status(&mut d, &keys, "done", "2026-03-01T10:00:00Z");
        apply_custom_status(&mut d, &keys, "rounds", "2026-05-01T10:00:00Z");
        assert_eq!(in_status(&d, "gog:1"), Some("rounds"));
        assert_eq!(d.play_status("gog:1"), None);
        // The day it was beaten stays.
        assert_eq!(
            times_set(&d.status_history["gog:1"], None, PlayStatus::Beaten),
            ["2026-03-01T10:00:00Z"]
        );

        // Picking it again keeps its date.
        apply_custom_status(&mut d, &keys, "rounds", "2026-06-01T10:00:00Z");
        assert_eq!(d.uncounted_status["gog:1"].since, "2026-05-01T10:00:00Z");
        assert_eq!(d.status_history["gog:1"].len(), 2);

        // Any other status, or none, takes its place.
        apply_custom_status(&mut d, &keys, "done", "2026-07-01T10:00:00Z");
        assert_eq!(in_status(&d, "gog:1"), Some("done"));
        assert!(d.uncounted_status.is_empty());
        apply_custom_status(&mut d, &keys, "rounds", "2026-08-01T10:00:00Z");
        apply_play_status(&mut d, &keys, None, "2026-09-01T10:00:00Z");
        assert_eq!(in_status(&d, "gog:1"), None);
    }

    #[test]
    fn a_game_beaten_before_changes_were_kept_stays_beaten_that_day() {
        for id in ["rounds", "replay"] {
            let mut d = library_with_uncounted();
            d.custom_statuses
                .insert("replay".into(), status("Replay", PlayStatus::PlanToPlay));
            let keys = ["gog:1".to_string()];
            let beaten = "2024-03-01T10:00:00Z";
            apply_play_status(&mut d, &keys, Some(PlayStatus::Beaten), beaten);
            d.status_history.clear();
            apply_custom_status(&mut d, &keys, id, "2026-05-01T10:00:00Z");
            assert_eq!(
                times_set(
                    &d.status_history["gog:1"],
                    d.play_status.get("gog:1"),
                    PlayStatus::Beaten
                ),
                [beaten]
            );
        }
    }

    #[test]
    fn a_status_without_a_base_is_saved_apart_from_the_others() {
        let mut d = library_with_uncounted();
        apply_custom_status(
            &mut d,
            &["gog:1".to_string()],
            "rounds",
            "2026-05-01T10:00:00Z",
        );
        let json = serde_json::to_string(&d).unwrap();
        let old: OldLibrary = serde_json::from_str(&json).unwrap();
        assert!(old.play_status.is_empty());
        let back: UserData = serde_json::from_str(&json).unwrap();
        assert_eq!(in_status(&back, "gog:1"), Some("rounds"));
    }

    #[test]
    fn copies_share_the_status_set_last_with_or_without_a_base() {
        let keys = ["gog:1".to_string(), "steam:2".to_string()];
        for (first, last) in [("done", "rounds"), ("rounds", "done")] {
            let mut d = library_with_uncounted();
            apply_custom_status(&mut d, &keys[..1], first, "2026-03-01T10:00:00Z");
            apply_custom_status(&mut d, &keys[1..], last, "2026-05-01T10:00:00Z");
            d.share_between(&keys);
            for key in &keys {
                assert_eq!(in_status(&d, key), Some(last));
                assert!(!(d.play_status.contains_key(key) && d.uncounted_status.contains_key(key)));
            }
        }
    }

    #[test]
    fn a_game_that_changes_id_keeps_its_status_without_a_base() {
        let mut d = library_with_uncounted();
        let at = "2026-03-01T10:00:00Z";
        apply_custom_status(&mut d, &["gog:1".to_string()], "rounds", at);
        d.carry_over_status("gog:1", "gog:2");
        assert_eq!(in_status(&d, "gog:1"), None);
        assert_eq!(in_status(&d, "gog:2"), Some("rounds"));
        // One already in a status keeps it.
        apply_custom_status(&mut d, &["gog:3".to_string()], "done", at);
        d.carry_over_status("gog:3", "gog:2");
        assert_eq!(in_status(&d, "gog:2"), Some("rounds"));
        assert!(!d.play_status.contains_key("gog:3"));
    }

    #[test]
    fn undoing_a_change_brings_back_a_status_without_a_base() {
        let game = GameId::new(Runner::Gog, "1");
        let (mut d, keys) = (library_with_uncounted(), [game.key()]);
        apply_custom_status(&mut d, &keys, "rounds", "2026-03-01T10:00:00Z");
        let before = d.capture(std::slice::from_ref(&game));
        apply_play_status(
            &mut d,
            &keys,
            Some(PlayStatus::Beaten),
            "2026-05-01T10:00:00Z",
        );
        d.restore(&before);
        assert_eq!(in_status(&d, &keys[0]), Some("rounds"));
        assert!(!d.status_history.contains_key(&keys[0]));
    }

    #[test]
    fn launching_a_game_keeps_its_status_without_a_base() {
        let dir = tempfile::tempdir().unwrap();
        let _ = irori_core::Paths::init(irori_core::Paths::under(dir.path()));
        let game = GameId::new(Runner::Gog, "uncounted");
        let service = UserDataService::load(EventBus::new());
        let id =
            service.create_custom_status(status("A few rounds", None), std::slice::from_ref(&game));
        assert!(service.auto_mark_playing(&game).is_none());
        let user = service.snapshot();
        assert_eq!(in_status(&user, &game.key()), Some(id.as_str()));
        assert_eq!(user.play_status(&game.key()), None);
    }

    #[test]
    fn deleting_a_status_leaves_its_games_in_its_base() {
        for (id, base) in [("done", Some(PlayStatus::Beaten)), ("rounds", None)] {
            let (mut d, at) = (library_with_uncounted(), "2026-03-01T10:00:00Z");
            let keys = ["gog:1".to_string()];
            apply_custom_status(&mut d, &keys, id, at);
            let before = serde_json::to_string(&d).unwrap();
            let deleted = d.capture_custom_status(id).expect("it exists");

            assert!(d.delete_custom_status(id));
            assert!(!d.delete_custom_status(id));
            assert_eq!(d.play_status("gog:1"), base);
            assert_eq!(in_status(&d, "gog:1"), None);
            assert!(d.uncounted_status.is_empty());
            assert!(d.play_status.values().all(|r| r.since == at));

            d.restore_custom_status(&deleted);
            assert_eq!(serde_json::to_string(&d).unwrap(), before);
        }
    }

    #[test]
    fn undoing_a_deletion_leaves_alone_the_games_changed_since() {
        let later = "2026-05-01T10:00:00Z";
        for id in ["done", "rounds"] {
            let mut d = library_with_uncounted();
            d.custom_statuses
                .insert("other".into(), status("Other", PlayStatus::Beaten));
            let key = |n: u32| [format!("gog:{n}")];
            for n in 1..=4 {
                apply_custom_status(&mut d, &key(n), id, "2026-03-01T10:00:00Z");
            }
            let deleted = d.capture_custom_status(id).unwrap();
            d.delete_custom_status(id);
            apply_play_status(&mut d, &key(1), Some(PlayStatus::Abandoned), later);
            apply_custom_status(&mut d, &key(2), "other", later);
            // Set and cleared again: back to no status, but by choice.
            apply_play_status(&mut d, &key(3), Some(PlayStatus::Playing), later);
            apply_play_status(&mut d, &key(3), None, "2026-06-01T10:00:00Z");

            d.restore_custom_status(&deleted);
            assert_eq!(d.play_status("gog:1"), Some(PlayStatus::Abandoned));
            assert_eq!(in_status(&d, "gog:1"), None);
            assert_eq!(in_status(&d, "gog:2"), Some("other"));
            assert_eq!(d.status_pick("gog:3"), None);
            assert_eq!(in_status(&d, "gog:4"), Some(id));
        }
    }

    #[test]
    fn many_games_change_status_at_once_and_an_edit_keeps_them_and_the_base() {
        let dir = tempfile::tempdir().unwrap();
        let _ = irori_core::Paths::init(irori_core::Paths::under(dir.path()));
        let games: Vec<GameId> = (0..120)
            .map(|n| GameId::new(Runner::Gog, format!("many-{n}")))
            .collect();
        let service = UserDataService::load(EventBus::new());
        service.set_play_status_many(&games[..60], Some(PlayStatus::Beaten));
        let before = service.capture(&games);
        let id = service.create_custom_status(status("100%", PlayStatus::Beaten), &games);

        service.edit_custom_status(&id, status("Everything", None));
        let user = service.snapshot();
        for game in &games {
            let (_, custom) = user.custom_status(&game.key()).expect("in the status");
            assert_eq!(custom.name, "Everything");
            assert_eq!(custom.base, Some(PlayStatus::Beaten));
            assert_eq!(user.status_history[&game.key()].len(), 1);
        }

        service.restore(&before);
        let user = service.snapshot();
        for (n, game) in games.iter().enumerate() {
            let beaten = (n < 60).then_some(StatusPick::BuiltIn(PlayStatus::Beaten));
            assert_eq!(user.status_pick(&game.key()), beaten);
        }
    }

    #[test]
    fn statuses_are_listed_by_name() {
        let mut d = library();
        d.custom_statuses
            .insert("a".into(), status("replaying", PlayStatus::Playing));
        d.custom_statuses
            .insert("b".into(), status("Co-op", PlayStatus::Playing));
        let names: Vec<_> = d
            .custom_statuses_by_name()
            .into_iter()
            .map(|(_, s)| s.name.as_str())
            .collect();
        assert_eq!(names, ["100%", "Co-op", "replaying"]);
    }
}
