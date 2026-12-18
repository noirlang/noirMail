//! Motion: the timings and curves Mail uses, and two ways to animate.
//!
//! * [`Tween`] — a value that glides to a new target (a sidebar's width, a
//!   segmented control's pill, a disclosure's height). Keep it in the view,
//!   call [`Tween::set`] when the target changes, and read it with
//!   [`Tween::get`] while rendering: that keeps frames coming until it settles.
//! * [`appear`] and friends — one-shot entrances (a sheet, a menu, a message
//!   body). Give them a key that changes when the content does and they play
//!   again.
//!
//! Durations follow macOS: hover and press feedback is instant, small
//! popovers 120–150 ms, sheets and panels 200–250 ms, all ease-out.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt, ElementId, IntoElement, ParentElement, Styled, Window, div, px,
};

pub const QUICK: Duration = Duration::from_millis(120);
pub const POPOVER: Duration = Duration::from_millis(150);
pub const PANEL: Duration = Duration::from_millis(220);
pub const SHEET: Duration = Duration::from_millis(250);

/// macOS's standard ease-out, cubic-bezier(0.25, 0.1, 0.25, 1) ≈ this.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// A gentler ease-in-out for things that move across the screen.
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    if t < 0.5 {
        4. * t * t * t
    } else {
        1. - (-2. * t + 2.).powi(3) / 2.
    }
}

/// A spring with a little settle, as Mail's sidebar and sheets have.
pub fn spring(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    if t >= 1. {
        return 1.;
    }
    let damping = 6.5;
    let frequency = 9.0;
    1. - (-damping * t).exp() * (frequency * t).cos()
}

/// A value that animates toward its target.
#[derive(Clone, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
    curve: fn(f32) -> f32,
}

impl Tween {
    /// Settled at `value`.
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now() - Duration::from_secs(60),
            duration: PANEL,
            curve: ease_out,
        }
    }

    /// Runs 0 → 1 once, starting now: a timeline for an entrance.
    pub fn play(duration: Duration) -> Self {
        Self {
            from: 0.,
            to: 1.,
            start: Instant::now(),
            duration,
            curve: ease_out,
        }
    }

    /// Progress of `delay`..`delay + span` within this timeline, eased: for
    /// staggering several things off one clock.
    pub fn window(&self, delay: Duration, span: Duration, window: &Window) -> f32 {
        let elapsed = self.start.elapsed();
        if elapsed < delay + span {
            window.request_animation_frame();
        }
        let local = elapsed.saturating_sub(delay).as_secs_f32() / span.as_secs_f32().max(1e-3);
        ease_out(local.min(1.))
    }

    pub fn with_curve(mut self, curve: fn(f32) -> f32) -> Self {
        self.curve = curve;
        self
    }

    /// Glide from wherever it is now to `to` over `duration`.
    pub fn set(&mut self, to: f32, duration: Duration) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        self.from = self.value();
        self.to = to;
        self.start = Instant::now();
        self.duration = duration;
    }

    /// Jump without animating (first layout, reduced motion).
    pub fn jump(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.start = Instant::now() - Duration::from_secs(60);
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    fn progress(&self) -> f32 {
        if self.duration.is_zero() {
            return 1.;
        }
        (self.start.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.)
    }

    pub fn is_running(&self) -> bool {
        self.progress() < 1.
    }

    /// The current value, without asking for frames.
    pub fn value(&self) -> f32 {
        let p = self.progress();
        if p >= 1. {
            return self.to;
        }
        self.from + (self.to - self.from) * (self.curve)(p)
    }

    /// The current value; asks the window for the next frame while moving.
    pub fn get(&self, window: &Window) -> f32 {
        if self.is_running() {
            window.request_animation_frame();
        }
        self.value()
    }
}

/// Fades `element` in and lifts it `rise` px into place, once per `key`.
pub fn appear(
    key: impl Into<ElementId>,
    element: impl IntoElement,
    duration: Duration,
    rise: f32,
) -> impl IntoElement {
    div()
        .relative()
        .child(element)
        .with_animation(
            key,
            Animation::new(duration).with_easing(ease_out),
            move |el, t| el.opacity(t).top(px(rise * (1. - t))),
        )
}

/// A plain fade-in, once per `key`.
pub fn fade_in(key: impl Into<ElementId>, element: impl IntoElement, duration: Duration) -> impl IntoElement {
    div()
        .size_full()
        .child(element)
        .with_animation(key, Animation::new(duration).with_easing(ease_out), |el, t| el.opacity(t))
}

/// Slides in from `dx` px to the side while fading, once per `key`.
pub fn slide_in(
    key: impl Into<ElementId>,
    element: impl IntoElement,
    duration: Duration,
    dx: f32,
) -> impl IntoElement {
    div()
        .relative()
        .child(element)
        .with_animation(
            key,
            Animation::new(duration).with_easing(ease_out),
            move |el, t| el.opacity(t).left(px(dx * (1. - t))),
        )
}

/// Pops a popover in: a quick fade with a short drop from its anchor.
pub fn pop(key: impl Into<ElementId>, element: impl IntoElement) -> impl IntoElement {
    appear(key, element, POPOVER, -6.)
}

/// For a dimmed backdrop behind a sheet.
pub fn backdrop(key: impl Into<ElementId>, opacity: f32) -> gpui_kit::AnimationElement<gpui_kit::Div> {
    div()
        .absolute()
        .inset_0()
        .bg(gpui_kit::black())
        .with_animation(key, Animation::new(SHEET).with_easing(ease_out), move |el, t| {
            el.opacity(opacity * t)
        })
}

/// Staggers children's entrance: the `index`th starts `step` later.
pub fn stagger(
    key: impl Into<ElementId>,
    index: usize,
    element: impl IntoElement,
    step: Duration,
) -> impl IntoElement {
    let delay = step.as_secs_f32() * index as f32;
    let total = PANEL.as_secs_f32() + delay;
    div()
        .relative()
        .child(element)
        .with_animation(
            key,
            Animation::new(Duration::from_secs_f32(total)).with_easing(ease_out_identity),
            move |el, t| {
                let elapsed = t * total;
                let local = ((elapsed - delay) / PANEL.as_secs_f32()).clamp(0., 1.);
                let e = ease_out(local);
                el.opacity(e).top(px(8. * (1. - e)))
            },
        )
}

fn ease_out_identity(t: f32) -> f32 {
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_zero_and_end_at_one() {
        for curve in [ease_out, ease_in_out, spring] {
            assert!(curve(0.).abs() < 1e-4);
            assert!((curve(1.) - 1.).abs() < 1e-4);
        }
    }

    #[test]
    fn tween_settles_on_its_target() {
        let mut t = Tween::new(0.);
        assert_eq!(t.value(), 0.);
        t.set(10., Duration::ZERO);
        assert_eq!(t.value(), 10.);
        assert!(!t.is_running());
        t.jump(3.);
        assert_eq!(t.value(), 3.);
    }
}
