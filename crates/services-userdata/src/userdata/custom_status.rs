//! Play statuses the user made ([`CustomStatus`]): creating one, putting
//! games in it and reading it back. A game in one also holds its base status,
//! which is all the rest of Irori needs to know, or none when the status
//! has no base.

use irori_core::{GameId, util};

use super::{UserData, UserDataService, apply_play_status};
use crate::play_status::{CustomStatus, UncountedStatusRecord};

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

impl UserDataService {
    /// Put a game, and every other copy of it, in one of the user's own
    /// statuses.
    pub fn set_custom_status(&self, game: &GameId, id: &str) {
        let now = util::now_rfc3339();
        let keys = self.keys_with_copies(std::slice::from_ref(game));
        self.update_if(Some(game), |d| apply_custom_status(d, &keys, id, &now));
    }

    /// Create a status and put `game` in it, in one change. Returns its id.
    pub fn create_custom_status(&self, status: CustomStatus, game: &GameId) -> String {
        let id = format!("p-{}", uuid::Uuid::new_v4().simple());
        let now = util::now_rfc3339();
        let keys = self.keys_with_copies(std::slice::from_ref(game));
        self.update_if(Some(game), |d| {
            d.custom_statuses.insert(id.clone(), status);
            apply_custom_status(d, &keys, &id, &now)
        });
        id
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
        let id = service.create_custom_status(status("100%", PlayStatus::Beaten), &gog);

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
        let id = service.create_custom_status(status("A few rounds", None), &game);
        assert!(service.auto_mark_playing(&game).is_none());
        let user = service.snapshot();
        assert_eq!(in_status(&user, &game.key()), Some(id.as_str()));
        assert_eq!(user.play_status(&game.key()), None);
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
