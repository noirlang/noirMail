//! A switch whose knob slides and whose track fills with the accent, as
//! AppKit's `NSSwitch` does. The knob's side says the state as well as the
//! colour.

use gpui_kit::{
    App, BoxShadow, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, point, prelude::FluentBuilder, px,
};

use crate::Theme;

type ToggleHandler = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;

const WIDTH: f32 = 34.;
const HEIGHT: f32 = 20.;
const KNOB: f32 = 16.;

pub struct Switch {
    id: ElementId,
    on: bool,
    /// 0 off – 1 on; a fraction while it slides (from a [`crate::Tween`]).
    position: f32,
    disabled: bool,
    on_toggle: Option<ToggleHandler>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self { id: id.into(), on, position: if on { 1. } else { 0. }, disabled: false, on_toggle: None }
    }

    pub fn position(mut self, position: f32) -> Self {
        self.position = position.clamp(0., 1.);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new state.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let t = self.position;
        let on = self.on;
        let enabled = !self.disabled;
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .rounded_full()
            .bg(theme.control_strong)
            .border_1()
            .border_color(theme.field_border)
            .when(!enabled, |s| s.opacity(0.45))
            .when(enabled, |s| s.cursor_pointer())
            .child(div().absolute().inset_0().rounded_full().bg(theme.accent).opacity(t))
            .child(
                div()
                    .absolute()
                    .top(px((HEIGHT - 2. - KNOB) / 2.))
                    .left(px(1. + t * (WIDTH - 4. - KNOB)))
                    .size(px(KNOB))
                    .rounded_full()
                    .bg(gpui_kit::white())
                    .shadow(vec![BoxShadow {
                        color: theme.shadow.opacity(0.4),
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(2.),
                        spread_radius: px(0.),
                        inset: false,
                    }]),
            )
            .when_some(self.on_toggle.filter(|_| enabled), |s, f| {
                s.on_click(move |_, window, cx| f(!on, window, cx))
            })
    }
}
