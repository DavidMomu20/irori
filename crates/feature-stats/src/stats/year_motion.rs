//! Entrance motion of the Year in review stories: each story's elements come
//! in one after another, big figures count up to their value and bars grow
//! from zero.
//!
//! Every effect is a one-shot GPUI animation that starts when the story first
//! renders. The delay of an element is part of its own animation (it holds
//! its start state for the first stretch), so no timer is scheduled and
//! nothing redraws once the last element has settled. While the user reduces
//! motion GPUI draws one-shot animations in their end state, so the story
//! appears complete and still.
//!
//! Animation ids are numbered per story. The view gives each story an id of
//! its own (year and index), which scopes these ids, so going back to a story
//! plays its entrance again.

use std::cell::Cell;
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, IntoElement, ParentElement as _, SharedString,
    Styled, div, rems,
};

/// Gap between the start of one element and the next.
const STAGGER: Duration = Duration::from_millis(80);
/// How long an element takes to fade and rise into place.
const ENTER: Duration = Duration::from_millis(600);
/// How long a figure counts up or a bar grows.
const GROW: Duration = Duration::from_millis(1100);
/// How far an element rises while it fades in.
const RISE_REM: f32 = 0.875;

/// Hands out the entrance slots of one story, in reading order.
#[derive(Default)]
pub(super) struct Entrance {
    next: Cell<usize>,
}

impl Entrance {
    /// The next slot: it starts [`STAGGER`] after the previous one.
    pub(super) fn slot(&self) -> Slot {
        let ix = self.next.get();
        self.next.set(ix + 1);
        Slot { ix }
    }
}

/// One element's place in a story's entrance.
#[derive(Debug, Clone, Copy)]
pub(super) struct Slot {
    ix: usize,
}

impl Slot {
    fn delay(self) -> Duration {
        STAGGER.saturating_mul(u32::try_from(self.ix).unwrap_or(u32::MAX))
    }

    /// The slot's own timeline: its delay plus `extra`, then `run`. The
    /// animator gets the eased progress of `run` alone, 0 until the delay is
    /// over.
    fn timeline(self, extra: Duration, run: Duration) -> (Animation, impl Fn(f32) -> f32) {
        let delay = self.delay() + extra;
        let total = delay + run;
        let (delay, run_s, total_s) = (delay.as_secs_f32(), run.as_secs_f32(), total.as_secs_f32());
        let ease = gpui_kit::ease_out_quint();
        let progress = move |t: f32| ease(((t * total_s - delay) / run_s).clamp(0., 1.));
        (Animation::new(total), progress)
    }

    /// Fades `element` in while it rises into place.
    pub(super) fn rise(self, element: impl IntoElement) -> AnyElement {
        self.rise_in(div().child(element))
    }

    /// Like [`Slot::rise`] for a flex item that grows to share its row, such
    /// as a tile beside other tiles.
    pub(super) fn rise_grow(self, element: impl IntoElement) -> AnyElement {
        self.rise_in(div().flex_1().child(element))
    }

    /// Fades a styled `element` in while it rises into place, keeping its own
    /// layout (relative positioning moves it, so its neighbours stay put).
    pub(super) fn rise_in<E: IntoElement + Styled + 'static>(self, element: E) -> AnyElement {
        let (animation, progress) = self.timeline(Duration::ZERO, ENTER);
        element
            .with_animation(("year-enter", self.ix), animation, move |el, t| {
                let p = progress(t);
                el.opacity(p).relative().top(rems(RISE_REM * (1. - p)))
            })
            .into_any_element()
    }

    /// `target` counting up from zero, written by `format` at each frame.
    pub(super) fn count(
        self,
        target: u64,
        format: impl Fn(u64) -> SharedString + 'static,
    ) -> AnyElement {
        self.grow(move |p| format(counted(target, p)).into_any_element())
    }

    /// Builds the element with `draw`, given the eased progress from 0 to 1,
    /// at each frame of the slot's growth. For bars and other values that
    /// grow from nothing.
    pub(super) fn grow(self, draw: impl Fn(f32) -> AnyElement + 'static) -> AnyElement {
        let (animation, progress) = self.timeline(Duration::ZERO, GROW);
        div()
            .with_animation(("year-grow", self.ix), animation, move |el, t| {
                el.child(draw(progress(t)))
            })
            .into_any_element()
    }

    /// Grows a styled `element` such as one bar of a chart: `scale` gets the
    /// eased progress from 0 to 1. `extra` delays it past the slot, so the
    /// bars of one chart can follow each other.
    pub(super) fn grow_in<E: IntoElement + Styled + 'static>(
        self,
        id: impl Into<gpui_kit::ElementId>,
        extra: Duration,
        element: E,
        scale: impl Fn(E, f32) -> E + 'static,
    ) -> AnyElement {
        let (animation, progress) = self.timeline(extra, GROW);
        element
            .with_animation(id, animation, move |el, t| scale(el, progress(t)))
            .into_any_element()
    }
}

/// The value shown at `progress` of a count up to `target`: whole steps, and
/// exactly `target` once the count is over.
fn counted(target: u64, progress: f32) -> u64 {
    if progress >= 1. {
        return target;
    }
    (target as f64 * f64::from(progress.max(0.))).floor() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_reach_the_exact_target() {
        assert_eq!(counted(412, 0.), 0);
        assert_eq!(counted(412, 0.5), 206);
        assert_eq!(counted(412, 0.999), 411);
        assert_eq!(counted(412, 1.), 412);
        assert_eq!(counted(0, 1.), 0);
    }

    #[test]
    fn slots_start_one_after_another() {
        let entrance = Entrance::default();
        let (first, second) = (entrance.slot(), entrance.slot());
        assert_eq!(first.delay(), Duration::ZERO);
        assert_eq!(second.delay(), STAGGER);
    }

    #[test]
    fn a_slot_waits_for_its_delay_then_settles() {
        let entrance = Entrance::default();
        entrance.slot();
        let (_, progress) = entrance.slot().timeline(Duration::ZERO, ENTER);
        assert_eq!(progress(0.), 0.);
        // The delay is 80 ms of 680 ms: still at the start just before it ends.
        assert_eq!(progress(0.1), 0.);
        assert!(progress(0.5) > 0.5);
        assert_eq!(progress(1.), 1.);
    }
}
