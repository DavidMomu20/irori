//! What the year left in the library for the year in review: the backlog
//! goal, the captures taken and the achievements unlocked.

use std::sync::Arc;

use chrono::{Datelike as _, NaiveDate};
use irori_core::GameId;
use irori_services::{AchievementIndex, LibrarySnapshot, ScreenshotIndex, Unlock, UserData};

use super::album::{self, Shot};
use super::backlog;
use super::deduplicated_library_keys;
use super::model::{History, game_id, rfc3339_day};
use super::period::{Period, Span};

/// How many captures the story shows as thumbnails.
pub const CAPTURE_THUMBS: usize = 6;

/// The yearly goal of games beaten, set in Activity > Backlog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    pub target: u32,
    pub beaten: u32,
}

impl Goal {
    pub fn reached(&self) -> bool {
        self.beaten >= self.target
    }

    pub fn missing(&self) -> u32 {
        self.target.saturating_sub(self.beaten)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captures {
    pub total: usize,
    pub clips: usize,
    /// The game with the most captures, and how many.
    pub top: (GameId, usize),
    pub first: NaiveDate,
    pub last: NaiveDate,
    /// Pictures first, newest first, then clips.
    pub thumbs: Vec<Shot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct YearAchievements {
    pub unlocked: usize,
    /// Games whose last missing achievement fell this year.
    pub perfect: Vec<GameId>,
    /// The rarest unlock of the year that has a rarity, with its game.
    pub rarest: Option<(GameId, Unlock)>,
}

/// The library side of the review. Each part is `None` when the year has
/// nothing to show for it, so its story is skipped.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct YearLibrary {
    pub goal: Option<Goal>,
    pub captures: Option<Captures>,
    pub achievements: Option<YearAchievements>,
}

/// What the library stories are read from, loaded once per visit.
pub struct LibrarySources {
    pub history: History,
    pub screenshots: ScreenshotIndex,
    pub achievements: Arc<AchievementIndex>,
}

impl LibrarySources {
    pub fn year(
        &self,
        year: i32,
        user: &UserData,
        snapshot: &LibrarySnapshot,
        today: NaiveDate,
    ) -> YearLibrary {
        let is_game = |id: &GameId| snapshot.get(id).is_some();
        // The goal counts games beaten the way Activity > Backlog does.
        let keys = deduplicated_library_keys(snapshot, user, &self.history);
        let marks = backlog::compute(
            &self.history,
            user,
            keys.iter().map(String::as_str),
            year,
            today,
        );
        YearLibrary {
            goal: goal(marks.goal, marks.beaten.len()),
            captures: captures(&self.screenshots, year, is_game, album::local_day),
            achievements: achievements(&self.achievements, year, is_game),
        }
    }
}

pub fn goal(target: Option<u32>, beaten: usize) -> Option<Goal> {
    let target = target.filter(|t| *t > 0)?;
    Some(Goal {
        target,
        beaten: u32::try_from(beaten).unwrap_or(u32::MAX),
    })
}

pub fn captures(
    index: &ScreenshotIndex,
    year: i32,
    is_game: impl Fn(&GameId) -> bool,
    day_of: impl Fn(i64) -> Option<NaiveDate>,
) -> Option<Captures> {
    let jan1 = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let dec31 = NaiveDate::from_ymd_opt(year, 12, 31)?;
    let period = Period {
        span: Span::Year,
        start: jan1,
    };
    let album = album::compute(index, period, is_game, day_of, dec31);
    let top = album.games.first()?.clone();
    let first = album.shots.iter().map(|s| s.day).min()?;
    let last = album.shots.iter().map(|s| s.day).max()?;
    let mut thumbs: Vec<Shot> = album.shots.iter().filter(|s| !s.video).cloned().collect();
    thumbs.extend(album.shots.iter().filter(|s| s.video).cloned());
    thumbs.truncate(CAPTURE_THUMBS);
    Some(Captures {
        total: album.shots.len(),
        clips: album.clips(),
        top,
        first,
        last,
        thumbs,
    })
}

/// Unlocks of the year across the games Irori has already read; nothing is
/// fetched for this.
pub fn achievements(
    index: &AchievementIndex,
    year: i32,
    is_game: impl Fn(&GameId) -> bool,
) -> Option<YearAchievements> {
    let mut unlocked = 0;
    let mut perfect = Vec::new();
    let mut rarest: Option<(GameId, Unlock)> = None;
    for (key, game) in &index.games {
        let Some(id) = game_id(key).filter(&is_game) else {
            continue;
        };
        let days: Vec<(NaiveDate, &Unlock)> = game
            .history
            .iter()
            .filter_map(|u| Some((rfc3339_day(&u.at)?, u)))
            .collect();
        for (_, u) in days.iter().filter(|(d, _)| d.year() == year) {
            unlocked += 1;
            if u.rarity > 0. && rarest.as_ref().is_none_or(|(_, r)| u.rarity < r.rarity) {
                rarest = Some((id.clone(), (*u).clone()));
            }
        }
        let completed_on = days.iter().map(|(d, _)| *d).max();
        if game.total > 0
            && game.unlocked >= game.total
            && completed_on.is_some_and(|d| d.year() == year)
        {
            perfect.push(id);
        }
    }
    (unlocked > 0).then_some(YearAchievements {
        unlocked,
        perfect,
        rarest,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use irori_services::{GameAchievements, Screenshot};

    use super::*;
    use crate::stats::model::tests::day;

    fn unlock(id: &str, at: &str, rarity: f32) -> Unlock {
        Unlock {
            id: id.into(),
            name: id.into(),
            icon: String::new(),
            at: at.into(),
            rarity,
            points: 0,
            hardcore: false,
        }
    }

    fn game(total: usize, history: Vec<Unlock>) -> GameAchievements {
        GameAchievements {
            total,
            unlocked: history.len(),
            history,
            ..Default::default()
        }
    }

    #[test]
    fn a_goal_needs_a_target_and_knows_what_was_missing() {
        assert_eq!(goal(None, 3), None);
        assert_eq!(goal(Some(0), 3), None);
        let short = goal(Some(12), 9).unwrap();
        assert!(!short.reached());
        assert_eq!(short.missing(), 3);
        let done = goal(Some(12), 14).unwrap();
        assert!(done.reached());
        assert_eq!(done.missing(), 0);
    }

    #[test]
    fn captures_keep_the_year_and_put_pictures_first() {
        let shot = |game: &str, taken: i64, video: bool| Screenshot {
            path: PathBuf::from(format!("/shots/{game}-{taken}")),
            taken,
            game: game.into(),
            video,
        };
        // `taken` here is a day number of 2026, read by `day_of`.
        let index = ScreenshotIndex {
            shots: vec![
                shot("gog:b", 400, false),
                shot("gog:a", 300, true),
                shot("gog:a", 200, false),
                shot("gog:a", 100, false),
                shot("gog:a", 5, false),
                shot("gog:gone", 150, false),
            ],
            folders: Vec::new(),
        };
        let day_of = |n: i64| {
            NaiveDate::from_ymd_opt(2025, 12, 31)?.checked_add_days(chrono::Days::new(n as u64))
        };
        let c = captures(&index, 2026, |id| id.key() != "gog:gone", day_of).unwrap();
        // Day 400 is in 2027.
        assert_eq!((c.total, c.clips), (4, 1));
        assert_eq!(c.top, (game_id("gog:a").unwrap(), 4));
        assert_eq!((c.first, c.last), (day("2026-01-05"), day("2026-10-27")));
        let order: Vec<i64> = c.thumbs.iter().map(|s| s.taken).collect();
        assert_eq!(order, [200, 100, 5, 300]);
        assert_eq!(captures(&index, 2024, |_| true, day_of), None);
    }

    #[test]
    fn achievements_count_the_year_and_only_complete_sets_finished_in_it() {
        let mut index = AchievementIndex::default();
        index.games.insert(
            "gog:a".into(),
            game(
                2,
                vec![
                    unlock("a2", "2026-03-01T10:00:00Z", 4.5),
                    unlock("a1", "2025-11-01T10:00:00Z", 1.0),
                ],
            ),
        );
        index.games.insert(
            "gog:b".into(),
            game(
                3,
                vec![
                    unlock("b2", "2026-05-01T10:00:00Z", 2.0),
                    unlock("b1", "2026-04-01T10:00:00Z", 0.),
                    unlock("undated", "", 0.5),
                ],
            ),
        );
        // Completed in 2025: not this year's.
        index.games.insert(
            "gog:c".into(),
            game(1, vec![unlock("c1", "2025-06-01T10:00:00Z", 0.2)]),
        );
        let a = achievements(&index, 2026, |_| true).unwrap();
        assert_eq!(a.unlocked, 3);
        assert_eq!(
            a.perfect,
            [game_id("gog:a").unwrap(), game_id("gog:b").unwrap()]
        );
        let (rare_game, rare) = a.rarest.unwrap();
        assert_eq!(
            (rare_game.key().as_str(), rare.id.as_str()),
            ("gog:b", "b2")
        );
        assert_eq!(achievements(&index, 2024, |_| true), None);
    }
}
