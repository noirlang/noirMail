use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{Theme, icon};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One icon button inside a toolbar capsule. A press never starts a window
/// drag: the button stops the mouse-down before the toolbar sees it.
pub struct ToolButton {
    id: ElementId,
    icon: &'static str,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    disabled: bool,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl ToolButton {
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            label: None,
            tooltip: None,
            disabled: false,
            active: false,
            on_click: None,
        }
    }

    /// The help tag shown on hover, which also names an icon-only button.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Text drawn beside the icon (e.g. a Send Later menu's chevron label).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let theme = Theme::get(cx);
        let color = if self.disabled {
            theme.tertiary_label
        } else if self.active {
            theme.accent
        } else {
            theme.label
        };
        let hover = theme.control_hover;
        let pressed = theme.control_pressed;
        let mut button = div()
            .id(self.id)
            .h(px(32.))
            .min_w(px(36.))
            .px(px(9.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .rounded_full()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon(self.icon, px(17.), color))
            .when_some(self.label, |b, label| {
                b.child(div().text_size(px(13.)).text_color(color).child(label))
            })
            .when_some(self.tooltip, |b, text| b.tooltip(crate::Tooltip::text(text)));
        if !self.disabled {
            button = button
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed));
            if let Some(handler) = self.on_click {
                button = button.on_click(move |e, w, cx| handler(e, w, cx));
            }
        }
        button.into_any_element()
    }
}

/// A Liquid Glass capsule grouping toolbar buttons, as Tahoe's toolbars do.
pub fn capsule(theme: &Theme, children: Vec<AnyElement>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h(px(36.))
        .px(px(2.))
        .rounded_full()
        .bg(theme.toolbar_glass)
        .border_1()
        .border_color(theme.toolbar_glass_border)
        .shadow_sm()
        .children(children)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The default button of a sheet or window: accent fill, white text.
    Default,
    /// An ordinary push button.
    Normal,
    /// A destructive confirmation.
    Destructive,
}

/// A macOS push button (rounded capsule, 28 pt tall in Tahoe).
pub struct PushButton {
    id: ElementId,
    label: SharedString,
    kind: ButtonKind,
    disabled: bool,
    wide: bool,
    on_click: Option<ClickHandler>,
}

impl PushButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: ButtonKind::Normal,
            disabled: false,
            wide: false,
            on_click: None,
        }
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Fills the width it is given (sheet footers on narrow layouts).
    pub fn wide(mut self, wide: bool) -> Self {
        self.wide = wide;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let theme = Theme::get(cx);
        let (bg, fg) = match self.kind {
            ButtonKind::Default => (theme.accent, theme.on_accent),
            ButtonKind::Destructive => (theme.destructive, theme.on_accent),
            ButtonKind::Normal => (theme.control_strong, theme.label),
        };
        let (bg, fg) = if self.disabled {
            (theme.control, theme.tertiary_label)
        } else {
            (bg, fg)
        };
        let mut button = div()
            .id(self.id)
            .h(px(30.))
            .px(px(16.))
            .min_w(px(80.))
            .when(self.wide, |b| b.w_full())
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(bg)
            .text_size(px(13.))
            .font_weight(if self.kind == ButtonKind::Default {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(fg)
            .shadow_xs()
            .child(self.label);
        if !self.disabled {
            button = button
                .cursor_pointer()
                .active(|s| s.opacity(0.8));
            if let Some(handler) = self.on_click {
                button = button.on_click(move |e, w, cx| handler(e, w, cx));
            }
        }
        button.into_any_element()
    }
}
