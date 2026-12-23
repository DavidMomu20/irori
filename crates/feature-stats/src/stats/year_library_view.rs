//! Library stories of the Year in review: the backlog goal, the captures
//! and the achievements of the year.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, ObjectFit, ParentElement as _, SharedString, Styled as _,
    div, px, rems,
};
use irori_ui::i18n::{t, t_args};

use super::album_view::shot_picture;
use super::hero::{col_grow, progress_bar, row_mid, sm, trunc};
use super::text;
use super::year_primitives::{cover_strip, display, glass_card, lede, story_col};
use super::year_stories::StoryCtx;
use super::year_view::YearReviewView;

/// Thumbnails are decoded at about this width in physical pixels, enough for
/// a tile of the grid without holding full-size screenshots in memory.
const THUMB_PHYSICAL: u32 = 480;
const THUMB_W_REM: f32 = 12.;
const THUMB_H_REM: f32 = 6.75;
const PERFECT_COVERS: usize = 6;

impl YearReviewView {
    pub(super) fn story_goal(&self, c: StoryCtx<'_>) -> AnyElement {
        let Some(goal) = c.r.library.goal.as_ref() else {
            return div().into_any_element();
        };
        let headline = if goal.reached() {
            t("library.year.goal.reached")
        } else {
            text::count(
                "library.year.goal.missed_one",
                "library.year.goal.missed_other",
                goal.missing(),
            )
        };
        let col = story_col(
            t_args(
                "library.year.goal.eyebrow",
                &[("year", &c.r.year.to_string())],
            ),
            Some((headline, 3.5)),
            (c.primary, c.ink),
            c.entrance,
        );
        let figure = c.slot();
        let target = goal.target;
        let count = figure.count(u64::from(goal.beaten), move |n| {
            SharedString::from(format!("{n} / {target}"))
        });
        let fraction = (goal.beaten as f32 / goal.target.max(1) as f32).min(1.);
        let (primary, track) = (c.primary, c.ink.text.opacity(0.14));
        let bar = figure.grow(move |p| {
            progress_bar(fraction * p, 0.75, 0.01, primary, track).into_any_element()
        });
        col.child(
            figure.rise(
                glass_card(c.ink)
                    .w(rems(36.))
                    .max_w_full()
                    .p_6()
                    .gap_4()
                    .child(display(count, 4.5))
                    .child(sm(
                        text::count_word(
                            "library.year.word.beaten_one",
                            "library.year.word.beaten_other",
                            u64::from(goal.beaten),
                        ),
                        c.ink.panel_muted,
                    ))
                    .child(bar),
            ),
        )
        .into_any_element()
    }

    pub(super) fn story_captures(&self, c: StoryCtx<'_>, cx: &mut Context<Self>) -> AnyElement {
        let Some(caps) = c.r.library.captures.as_ref() else {
            return div().into_any_element();
        };
        let thumbs: Vec<AnyElement> = caps
            .thumbs
            .iter()
            .map(|shot| {
                let picture = shot_picture(
                    shot,
                    c.snapshot,
                    THUMB_PHYSICAL,
                    ObjectFit::Cover,
                    false,
                    cx,
                );
                c.rise(
                    div()
                        .w(rems(THUMB_W_REM))
                        .h(rems(THUMB_H_REM))
                        .rounded(px(10.))
                        .overflow_hidden()
                        .bg(c.ink.text.opacity(0.08))
                        .child(picture),
                )
            })
            .collect();
        let col = c.col("library.year.captures.eyebrow", None);
        let figure = c.slot();
        let total = caps.total as u64;
        let mostly = t_args(
            if total == 1 {
                "library.year.captures.mostly_one"
            } else {
                "library.year.captures.mostly_other"
            },
            &[("title", &c.title(&caps.top.0))],
        );
        let range = (caps.first != caps.last).then(|| {
            t_args(
                "library.year.captures.range",
                &[
                    ("first", &text::long_date(caps.first)),
                    ("last", &text::long_date(caps.last)),
                ],
            )
        });
        let col = col
            .child(figure.rise(display(
                figure.count(total, |n| irori_ui::i18n::format_int(n).into()),
                7.,
            )))
            .child(c.rise(lede(mostly, c.ink)))
            .children(range.map(|r| c.rise(sm(r, c.ink.panel_muted).text_lg())));
        h_flex()
            .w_full()
            .gap_10()
            .items_center()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .w(rems(THUMB_W_REM * 3. + 1.5))
                    .flex_wrap()
                    .gap(rems(0.75))
                    .children(thumbs),
            )
            .child(col.flex_1().min_w_0())
            .into_any_element()
    }

    pub(super) fn story_achievements(&self, c: StoryCtx<'_>) -> AnyElement {
        let Some(a) = c.r.library.achievements.as_ref() else {
            return div().into_any_element();
        };
        let col = c.col("library.year.achievements.eyebrow", None);
        let figure = c.slot();
        let unlocked = a.unlocked as u64;
        let col = col
            .child(figure.rise(display(
                figure.count(unlocked, |n| irori_ui::i18n::format_int(n).into()),
                7.,
            )))
            .child(c.rise(lede(
                text::count_word(
                    "library.year.achievements.unlocked_one",
                    "library.year.achievements.unlocked_other",
                    unlocked,
                ),
                c.ink,
            )));
        let perfect = (!a.perfect.is_empty()).then(|| {
            let count = a.perfect.len() as u64;
            c.rise(
                glass_card(c.ink)
                    .min_w(rems(16.))
                    .p_5()
                    .gap_2()
                    .child(display(count.to_string(), 2.75))
                    .child(sm(
                        text::count_word(
                            "library.stats.achievements.perfect_one",
                            "library.stats.achievements.perfect_other",
                            count,
                        ),
                        c.ink.panel_muted,
                    ))
                    .child(h_flex().pt_1().gap_1p5().children(cover_strip(
                        &a.perfect,
                        2.25,
                        PERFECT_COVERS,
                        c.snapshot,
                    ))),
            )
        });
        let rarest = a.rarest.as_ref().map(|(game, unlock)| {
            let share = t_args(
                "library.stats.achievements.rarity",
                &[("percent", &format!("{:.1}", unlock.rarity))],
            );
            c.rise(
                glass_card(c.ink)
                    .flex_1()
                    .min_w(rems(20.))
                    .max_w(rems(30.))
                    .p_5()
                    .gap_3()
                    .child(
                        sm(t("library.year.achievements.rarest"), c.ink.panel_muted)
                            .font_semibold(),
                    )
                    .child(
                        row_mid(0.875)
                            .child(Icon::new(IconName::Trophy).large().text_color(c.primary))
                            .child(
                                col_grow(0.125)
                                    .child(trunc(unlock.name.clone()).text_lg().font_bold())
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .text_sm()
                                            .text_color(c.ink.panel_muted)
                                            .child(trunc(c.title(game)))
                                            .child("·")
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_color(c.primary)
                                                    .font_semibold()
                                                    .child(share),
                                            ),
                                    ),
                            ),
                    ),
            )
        });
        col.when(perfect.is_some() || rarest.is_some(), |col| {
            col.child(
                v_flex().pt_2().child(
                    h_flex()
                        .gap_4()
                        .flex_wrap()
                        .items_stretch()
                        .children(perfect)
                        .children(rarest),
                ),
            )
        })
        .into_any_element()
    }
}
