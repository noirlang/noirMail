//! A segmented control whose selection pill slides between segments, as
//! AppKit's `NSSegmentedControl` does.

use gpui_kit::{
    App, BoxShadow, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};

use crate::Theme;

type SelectHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;

pub struct Segmented {
    id: ElementId,
    labels: Vec<SharedString>,
    selected: usize,
    /// Where the pill is drawn, in segments: the selected index once it has
    /// settled, a fraction while it slides (from a [`crate::Tween`]).
    position: f32,
    segment_width: f32,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>, labels: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            id: id.into(),
            labels: labels.into_iter().map(Into::into).collect(),
            selected: 0,
            position: 0.,
            segment_width: 78.,
            on_select: None,
        }
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = index;
        self.position = index as f32;
        self
    }

    /// The pill's animated position (defaults to the selected index).
    pub fn position(mut self, position: f32) -> Self {
        self.position = position;
        self
    }

    pub fn segment_width(mut self, width: f32) -> Self {
        self.segment_width = width;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let width = self.segment_width;
        let on_select = self.on_select.map(std::rc::Rc::new);
        let selected = self.selected;
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .p(px(2.))
            .rounded(px(7.))
            .bg(theme.control)
            .child(
                div()
                    .absolute()
                    .top(px(2.))
                    .bottom(px(2.))
                    .left(px(2. + self.position * width))
                    .w(px(width))
                    .rounded(px(5.))
                    .bg(theme.control_strong)
                    .shadow(vec![BoxShadow {
                        color: theme.shadow.opacity(0.35),
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(2.),
                        spread_radius: px(0.),
                        inset: false,
                    }]),
            )
            .children(self.labels.into_iter().enumerate().map(|(i, label)| {
                let on = i == selected;
                div()
                    .id(i)
                    .relative()
                    .w(px(width))
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(if on { theme.label } else { theme.secondary_label })
                    .when(!on, |s| s.hover(|s| s.text_color(theme.label)))
                    .when_some(on_select.clone(), |s, f| {
                        s.on_click(move |_, window, cx| f(i, window, cx))
                    })
                    .child(label)
            }))
    }
}
