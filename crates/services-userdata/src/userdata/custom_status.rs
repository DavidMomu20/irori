//! Play statuses the user made ([`CustomStatus`]): creating one, putting
//! games in it and reading it back. A game in one also holds its base status,
//! which is all the rest of Irori needs to know.

use irori_core::{GameId, util};

use super::{UserData, UserDataService, apply_play_status};
use crate::play_status::CustomStatus;

impl UserData {
    /// The user's own status a game is in and its id. `None` when it has
    /// none, or one that isn't defined here (an older backup, another
    /// computer): the game then shows its base status.
    pub fn custom_status(&self, key: &str) -> Option<(&str, &CustomStatus)> {
        let record = self.play_status.get(key)?;
        let (id, status) = self
            .custom_statuses
            .get_key_value(record.custom.as_ref()?)?;
        (status.base == record.status).then_some((id.as_str(), status))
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
}

/// Put `keys` in the custom status `id`, dated `now`. A game that was already
/// in its base status keeps that date and gets no new history entry, so
/// going from Beaten to a status based on it isn't beating it again.
/// Returns whether that status exists.
fn apply_custom_status(d: &mut UserData, keys: &[String], id: &str, now: &str) -> bool {
    let Some(base) = d.custom_statuses.get(id).map(|status| status.base) else {
        return false;
    };
    apply_play_status(d, keys, Some(base), now);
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

    fn status(name: &str, base: PlayStatus) -> CustomStatus {
        CustomStatus {
            name: name.into(),
            base,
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
