//! Habit stories of the Year in review: the marathon, the longest break,
//! the weekday × hour grid of "When you play" and the playtime comparisons.

use chrono::{Days, NaiveDate};
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, relative, rems,
};
use irori_ui::i18n::{t, t_args};

use super::hero::{between, col_grow, row_mid, sm, text_tip, trunc};
use super::text;
use super::year_habits::WeekClock;
use super::year_primitives::{chart_header, display, glass_card, glass_pill, lede};
use super::year_stories::{StoryCtx, WEEKDAYS, hours};
use super::year_view::YearReviewView;

/// A feature film, for "that's N films back to back".
const FILM_SECONDS: u64 = 2 * 3600;
/// One orbit of the International Space Station, about 92 minutes and 40 seconds.
const ISS_ORBIT_SECONDS: u64 = 5_560;
/// Comparing with the average session only reads well from twice as long.
const MIN_AVERAGE_TIMES: u64 = 2;
const GRID_CELL_REM: f32 = 1.5;
const STRIP_REM: f32 = 4.5;

/// The comparisons under the yearly total, skipping any that round to zero.
pub(super) fn equivalences(seconds: u64) -> Vec<SharedString> {
    [
        (
            seconds / FILM_SECONDS,
            "library.year.numbers.films_one",
            "library.year.numbers.films_other",
        ),
        (
            seconds / ISS_ORBIT_SECONDS,
            "library.year.numbers.orbits_one",
            "library.year.numbers.orbits_other",
        ),
    ]
    .into_iter()
    .filter(|(n, _, _)| *n > 0)
    .map(|(n, one, other)| {
        t_args(
            if n == 1 { one } else { other },
            &[("count", &irori_ui::i18n::format_int(n))],
        )
    })
    .collect()
}

fn days_text(days: u64) -> SharedString {
    text::count(
        "library.year.records.streak_days_one",
        "library.year.records.streak_days_other",
        days,
    )
}

/// Weekday labels from Monday, read off a known week (5 January 2026 is a Monday).
pub(super) fn weekday_short_labels() -> Vec<SharedString> {
    (0..7)
        .map(|d| {
            NaiveDate::from_ymd_opt(2026, 1, 5 + d)
                .map(text::weekday_short)
                .unwrap_or_default()
        })
        .collect()
}

impl YearReviewView {
    pub(super) fn story_marathon(&self, c: StoryCtx<'_>) -> AnyElement {
        let Some(top) = c.r.marathons.first() else {
            return div().into_any_element();
        };
        let average = c.r.seconds / u64::from(c.r.sessions.max(1));
        let times = top.seconds.checked_div(average).unwrap_or(0);
        let col = c.col("library.year.marathon.eyebrow", None);
        let figure = c.slot();
        let left = col
            .child(figure.rise(display(figure.count(top.seconds, text::duration), 6.)))
            .child(c.rise(lede(
                t_args(
                    "library.year.records.session_detail",
                    &[
                        ("title", &c.title(&top.game)),
                        ("date", &text::long_date(top.start.date())),
                    ],
                ),
                c.ink,
            )))
            .when(times >= MIN_AVERAGE_TIMES, |col| {
                col.child(
                    c.rise(h_flex().child(glass_pill(c.ink).text_sm().child(t_args(
                        "library.year.marathon.versus_average",
                        &[
                            ("count", &times.to_string()),
                            ("average", &text::duration(average)),
                        ],
                    )))),
                )
            });
        let rows = c.r.marathons.iter().map(|s| {
            c.rise(
                row_mid(0.75)
                    .w_full()
                    .children(c.cover(&s.game, 2.25))
                    .child(
                        col_grow(0.125)
                            .child(trunc(c.title(&s.game)).font_semibold())
                            .child(sm(text::long_date(s.start.date()), c.ink.panel_muted)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_semibold()
                            .child(text::duration(s.seconds)),
                    ),
            )
        });
        let list = glass_card(c.ink)
            .w(rems(26.))
            .flex_shrink_0()
            .p_5()
            .gap_3()
            .child(c.rise(sm(t("library.year.marathon.list"), c.ink.panel_muted).font_semibold()))
            .children(rows);
        h_flex()
            .w_full()
            .gap_10()
            .items_center()
            .child(left.flex_1().min_w_0())
            .child(list)
            .into_any_element()
    }

    pub(super) fn story_break(&self, c: StoryCtx<'_>) -> AnyElement {
        let Some(b) = c.r.longest_break.as_ref() else {
            return div().into_any_element();
        };
        let days = u64::try_from(b.days).unwrap_or(0);
        let first_off = b.last + Days::new(1);
        let last_off = b.back - Days::new(1);
        let col = c.col("library.year.break.eyebrow", None);
        let figure = c.slot();
        let col = col
            .child(figure.rise(display(figure.count(days, days_text), 7.)))
            .child(c.rise(lede(
                t_args(
                    "library.year.break.range",
                    &[
                        ("from", &text::long_date(first_off)),
                        ("to", &text::long_date(last_off)),
                    ],
                ),
                c.ink,
            )));
        let strip_slot = c.slot();
        let max = b.strip.iter().copied().max().unwrap_or(0).max(1);
        let quiet = c.ink.text.opacity(0.4);
        let gap = c.ink.text.opacity(0.12);
        let days_of_strip: Vec<(NaiveDate, u64)> = b
            .strip_start
            .iter_days()
            .zip(b.strip.iter().copied())
            .collect();
        let (last, back) = (b.last, b.back);
        let bars = strip_slot.grow(move |p| {
            h_flex()
                .w_full()
                .h(rems(STRIP_REM))
                .gap(px(2.))
                .items_end()
                .children(days_of_strip.iter().map(|&(day, seconds)| {
                    let resting = day > last && day < back;
                    let bar = div().flex_1().min_w_0().rounded(px(2.));
                    if resting || seconds == 0 {
                        bar.h(px(4.))
                            .bg(if resting { gap } else { quiet.opacity(0.3) })
                    } else {
                        let height = (seconds as f32 / max as f32).max(0.08);
                        bar.h(relative(height * p)).bg(quiet)
                    }
                }))
                .into_any_element()
        });
        let strip_end = b.strip_start + Days::new(b.strip.len().saturating_sub(1) as u64);
        let card = glass_card(c.ink).w_full().p_5().gap_3().child(bars).child(
            between(
                sm(text::short_date(b.strip_start), c.ink.panel_muted),
                sm(text::short_date(strip_end), c.ink.panel_muted),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .text_sm()
                    .font_semibold()
                    .text_color(c.primary)
                    .child(days_text(days)),
            )
            .relative(),
        );
        col.child(strip_slot.rise(card))
            .child(c.rise(lede(
                t_args(
                    "library.year.break.back",
                    &[
                        ("title", &c.title(&b.back_game)),
                        ("date", &text::long_date(b.back)),
                    ],
                ),
                c.ink,
            )))
            .into_any_element()
    }

    /// The weekday × hour grid: the more was played at that hour of that
    /// weekday, the stronger the accent.
    pub(super) fn rhythm_grid(&self, c: StoryCtx<'_>, labels: &[SharedString]) -> AnyElement {
        let clock = &c.r.clock;
        let peak = peak_cell(clock);
        let max = peak.map_or(1, |(_, _, s)| s.max(1));
        let badge = peak.map(|(d, h, s)| {
            let day = labels.get(d).cloned().unwrap_or_default();
            SharedString::from(format!("{day} {h:02}:00 · {}", hours(s)))
        });
        let cell_color = |seconds: u64| -> Hsla {
            if seconds == 0 {
                c.ink.text.opacity(0.06)
            } else {
                c.primary
                    .opacity(0.18 + 0.82 * (seconds as f32 / max as f32))
            }
        };
        let label = |text: Option<SharedString>| {
            div()
                .w(rems(2.25))
                .flex_shrink_0()
                .text_xs()
                .text_color(c.ink.panel_muted)
                .children(text)
        };
        let rows = clock.iter().enumerate().map(|(d, row)| {
            c.rise(
                h_flex()
                    .w_full()
                    .gap_1()
                    .items_center()
                    .child(label(labels.get(d).cloned()))
                    .children(row.iter().enumerate().map(|(h, &seconds)| {
                        let tip = format!(
                            "{} {h:02}:00 · {}",
                            WEEKDAYS.get(d).map(|k| t(k)).unwrap_or_default(),
                            hours(seconds)
                        );
                        div()
                            .id(("year-clock", d * 24 + h))
                            .flex_1()
                            .min_w_0()
                            .h(rems(GRID_CELL_REM))
                            .rounded(px(4.))
                            .bg(cell_color(seconds))
                            .tooltip(text_tip(tip.into()))
                    })),
            )
        });
        let hour_axis = h_flex()
            .w_full()
            .gap_1()
            .child(label(None))
            .children((0..24).map(|h| {
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(c.ink.panel_muted)
                    .when(h % 3 == 0, |d| d.child(format!("{h:02}")))
            }));
        glass_card(c.ink)
            .w_full()
            .p_5()
            .gap_3()
            .child(chart_header(
                t("library.year.rhythm.hours"),
                badge,
                c.primary,
            ))
            .child(v_flex().w_full().gap_1().children(rows).child(hour_axis))
            .into_any_element()
    }
}

/// The busiest weekday and hour, if anything was played.
fn peak_cell(clock: &WeekClock) -> Option<(usize, usize, u64)> {
    clock
        .iter()
        .enumerate()
        .flat_map(|(d, row)| row.iter().enumerate().map(move |(h, &s)| (d, h, s)))
        .filter(|(_, _, s)| *s > 0)
        // `max_by_key` keeps the last of equal cells; reversed, the first wins.
        .rev()
        .max_by_key(|(_, _, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_peak_cell_is_the_first_of_the_busiest() {
        let mut clock = WeekClock::default();
        assert_eq!(peak_cell(&clock), None);
        clock[2][21] = 3600;
        clock[5][10] = 3600;
        clock[6][1] = 60;
        assert_eq!(peak_cell(&clock), Some((2, 21, 3600)));
    }
}
