use gpui_kit::{
    App, Entity, Focusable, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    base::input::{Input, InputState},
    div, prelude::FluentBuilder, px,
};

use crate::{Theme, icon};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldStyle {
    /// A bordered text field with a focus ring (forms, sheets).
    Bordered,
    /// The toolbar search field: a glass capsule with a magnifying glass.
    Search,
    /// No chrome at all (compose header rows).
    Plain,
}

/// A macOS text field over `gpui-base`'s unstyled single-line input.
#[derive(IntoElement)]
pub struct TextField {
    state: Entity<InputState>,
    style: FieldStyle,
    prefix: Option<SharedString>,
}

impl TextField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            style: FieldStyle::Bordered,
            prefix: None,
        }
    }

    pub fn style(mut self, style: FieldStyle) -> Self {
        self.style = style;
        self
    }

    /// A label drawn before the text in secondary colour ("To:", "Subject:").
    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let focused = self.state.read(cx).focus_handle(cx).is_focused(window);
        let input = div()
            .flex_1()
            .min_w_0()
            .text_size(px(13.))
            .text_color(theme.label)
            .child(Input::new(&self.state));
        let base = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .when_some(self.prefix, |s, prefix| {
                s.child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme.secondary_label)
                        .child(prefix),
                )
            });
        match self.style {
            FieldStyle::Bordered => base
                .h(px(30.))
                .px(px(9.))
                .rounded(px(8.))
                .bg(theme.field)
                .border_1()
                .border_color(if focused { theme.accent } else { theme.field_border })
                .when(focused, |s| s.shadow(vec![theme.focus_ring_shadow()]))
                .child(input),
            FieldStyle::Search => base
                .h(px(36.))
                .px(px(12.))
                .rounded_full()
                .bg(theme.toolbar_glass)
                .border_1()
                .border_color(if focused { theme.accent } else { theme.toolbar_glass_border })
                .shadow_sm()
                .child(icon("icons/search.svg", px(15.), theme.secondary_label))
                .child(input),
            FieldStyle::Plain => base.min_h(px(28.)).child(input),
        }
    }
}
