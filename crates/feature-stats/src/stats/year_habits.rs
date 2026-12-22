//! Play habits for the year in review: the longest sessions, the longest
//! break between two days played, and when in the week the time went.

use std::collections::BTreeMap;

use chrono::{Datelike as _, Duration, NaiveDate, NaiveDateTime, Timelike as _};
use irori_core::GameId;

use super::year::Timed;

/// How many of the year's longest sessions the marathon story lists.
pub const MARATHON_SESSIONS: usize = 5;
/// The marathon story needs a few sessions to compare against.
pub const MIN_MARATHON_SESSIONS: u32 = 3;
/// Shorter gaps are ordinary weeks, not a break worth a story.
pub const MIN_BREAK_DAYS: i64 = 7;
/// Days of play drawn on each side of the break.
const BREAK_CONTEXT_DAYS: i64 = 14;
/// A session left running for days still counts, but only its first three
/// days are spread across the clock; the rest lands on the hour it reached.
const MAX_SPREAD_SECONDS: u64 = 3 * 24 * 3600;

/// Seconds played per weekday (Monday first) and hour of the day.
pub type WeekClock = [[u64; 24]; 7];

/// The longest run of days without any play between two days played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    /// The last day played before the break.
    pub last: NaiveDate,
    /// The day play started again.
    pub back: NaiveDate,
    /// Days with no play in between.
    pub days: i64,
    /// The first game played on `back`.
    pub back_game: GameId,
    /// The first day drawn in `strip`.
    pub strip_start: NaiveDate,
    /// Seconds played on each day around the break, from `strip_start`.
    pub strip: Vec<u64>,
}

/// The year's longest sessions, longest first; ties go to the earlier one.
pub fn marathons(in_year: &[&Timed]) -> Vec<Timed> {
    let mut list: Vec<&Timed> = in_year.iter().copied().filter(|s| s.seconds > 0).collect();
    irori_core::util::sort_by(&mut list, |a, b| {
        b.seconds.cmp(&a.seconds).then(a.start.cmp(&b.start))
    });
    list.into_iter().take(MARATHON_SESSIONS).cloned().collect()
}

/// Adds a session to the clock hour by hour, from the time it started.
pub fn spread(mut at: NaiveDateTime, seconds: u64, clock: &mut WeekClock) {
    let mut add = |at: NaiveDateTime, s: u64| {
        let day = at.weekday().num_days_from_monday() as usize;
        if let Some(cell) = clock
            .get_mut(day)
            .and_then(|hours| hours.get_mut(at.hour() as usize))
        {
            *cell += s;
        }
    };
    let mut left = seconds.min(MAX_SPREAD_SECONDS);
    while left > 0 {
        let chunk = left.min(3600 - u64::from(at.minute() * 60 + at.second()));
        add(at, chunk);
        left -= chunk;
        at += Duration::seconds(chunk as i64);
    }
    let rest = seconds.saturating_sub(MAX_SPREAD_SECONDS);
    if rest > 0 {
        add(at, rest);
    }
}

/// Totals per hour of the day and per weekday.
pub fn clock_totals(clock: &WeekClock) -> ([u64; 24], [u64; 7]) {
    let mut hours = [0u64; 24];
    let mut weekdays = [0u64; 7];
    for (day, row) in clock.iter().enumerate() {
        for (hour, &s) in row.iter().enumerate() {
            hours[hour] += s;
            weekdays[day] += s;
        }
    }
    (hours, weekdays)
}

/// The longest break inside the year. Only gaps between two days played
/// count, so neither the months before someone started using Irori nor the
/// days that have not happened yet look like a break.
pub fn longest_break(in_year: &[&Timed], by_day: &BTreeMap<NaiveDate, u64>) -> Option<Break> {
    let played: Vec<NaiveDate> = by_day
        .iter()
        .filter(|(_, s)| **s > 0)
        .map(|(&d, _)| d)
        .collect();
    let (last, back, days) = played
        .windows(2)
        .filter_map(|pair| match pair {
            [last, back] => Some((*last, *back, (*back - *last).num_days() - 1)),
            _ => None,
        })
        .filter(|(_, _, days)| *days >= MIN_BREAK_DAYS)
        // `max_by_key` keeps the last of equal gaps; reversed, the first wins.
        .rev()
        .max_by_key(|(_, _, days)| *days)?;
    let back_game = in_year
        .iter()
        .find(|s| s.start.date() == back && s.seconds > 0)?
        .game
        .clone();
    let first = played.first().copied().unwrap_or(last);
    let end = played.last().copied().unwrap_or(back);
    let strip_start = (last - Duration::days(BREAK_CONTEXT_DAYS)).max(first);
    let strip_end = (back + Duration::days(BREAK_CONTEXT_DAYS)).min(end);
    let strip = strip_start
        .iter_days()
        .take_while(|d| *d <= strip_end)
        .map(|d| by_day.get(&d).copied().unwrap_or(0))
        .collect();
    Some(Break {
        last,
        back,
        days,
        back_game,
        strip_start,
        strip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::model::game_id;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn play(game: &str, start: &str, minutes: u64) -> Timed {
        Timed {
            game: game_id(game).unwrap(),
            start: at(start),
            seconds: minutes * 60,
        }
    }

    fn by_day(list: &[&Timed]) -> BTreeMap<NaiveDate, u64> {
        let mut map = BTreeMap::new();
        for s in list {
            *map.entry(s.start.date()).or_default() += s.seconds;
        }
        map
    }

    #[test]
    fn marathons_keep_the_five_longest_with_the_earlier_first_on_ties() {
        let list = [
            play("gog:a", "2026-01-01 10:00", 30),
            play("gog:b", "2026-01-02 10:00", 300),
            play("gog:c", "2026-01-03 10:00", 120),
            play("gog:d", "2026-01-04 10:00", 120),
            play("gog:e", "2026-01-05 10:00", 90),
            play("gog:f", "2026-01-06 10:00", 60),
            play("gog:g", "2026-01-07 10:00", 0),
        ];
        let refs: Vec<&Timed> = list.iter().collect();
        let games: Vec<String> = marathons(&refs).iter().map(|s| s.game.key()).collect();
        assert_eq!(games, ["gog:b", "gog:c", "gog:d", "gog:e", "gog:f"]);
    }

    #[test]
    fn a_session_past_midnight_lands_on_both_days() {
        let mut clock = WeekClock::default();
        // Sunday 2026-01-04 23:30, for one hour.
        spread(at("2026-01-04 23:30"), 3600, &mut clock);
        assert_eq!(clock[6][23], 1800);
        assert_eq!(clock[0][0], 1800);
        let (hours, weekdays) = clock_totals(&clock);
        assert_eq!((hours[23], hours[0]), (1800, 1800));
        assert_eq!((weekdays[6], weekdays[0]), (1800, 1800));
    }

    #[test]
    fn a_runaway_session_stops_spreading_after_three_days() {
        let mut clock = WeekClock::default();
        spread(at("2026-01-05 00:00"), 10 * 24 * 3600, &mut clock);
        let total: u64 = clock.iter().flatten().sum();
        assert_eq!(total, 10 * 24 * 3600);
        // Three days later it is Thursday 00:00, where the rest piles up.
        assert_eq!(clock[3][0], 7 * 24 * 3600);
    }

    #[test]
    fn the_longest_break_sits_between_two_days_played() {
        let list = [
            play("gog:a", "2026-03-01 20:00", 60),
            play("gog:a", "2026-03-10 20:00", 60),
            // Ten days without play.
            play("gog:b", "2026-03-21 09:00", 5),
            play("gog:a", "2026-03-21 20:00", 60),
            // Ten again: the first one wins.
            play("gog:a", "2026-04-01 20:00", 60),
        ];
        let refs: Vec<&Timed> = list.iter().collect();
        let b = longest_break(&refs, &by_day(&refs)).unwrap();
        assert_eq!(
            (b.last, b.back, b.days),
            (day("2026-03-10"), day("2026-03-21"), 10)
        );
        assert_eq!(b.back_game.key(), "gog:b");
        // The strip starts at the first day played and runs 14 days past the return.
        assert_eq!(b.strip_start, day("2026-03-01"));
        assert_eq!(b.strip.len(), 32);
        assert_eq!(b.strip.first(), Some(&3600));
        assert_eq!(b.strip.get(20), Some(&3900));
    }

    #[test]
    fn short_gaps_are_not_a_break() {
        let list = [
            play("gog:a", "2026-03-01 20:00", 60),
            play("gog:a", "2026-03-07 20:00", 60),
        ];
        let refs: Vec<&Timed> = list.iter().collect();
        assert_eq!(longest_break(&refs, &by_day(&refs)), None);
    }
}
