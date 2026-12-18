use gpui_kit::{
    AnyElement, App, Decorations, Hsla, InteractiveElement, IntoElement, MouseButton,
    StatefulInteractiveElement,
    ParentElement, RenderOnce, ResizeEdge, Styled, Window, black, div, prelude::FluentBuilder, px,
};

use crate::Theme;

/// The three window controls, drawn where the window has client-side
/// decorations (Linux, Windows). Their glyphs show while the pointer is over
/// the group, as on macOS. A press never starts a window drag.
pub fn traffic_lights(active: bool, cx: &App) -> impl IntoElement {
    let theme = Theme::get(cx);
    let light = |id: &'static str, color: Hsla, glyph: &'static str| {
        let fill = if active { color } else { theme.traffic_inactive };
        div()
            .id(id)
            .size(px(12.))
            .rounded_full()
            .bg(fill)
            .border_1()
            .border_color(black().opacity(0.12))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(10.))
                    .line_height(px(10.))
                    .text_color(black().opacity(0.55))
                    .invisible()
                    .group_hover("traffic", |s| s.visible())
                    .child(glyph),
            )
    };
    div()
        .group("traffic")
        .flex()
        .gap(px(8.))
        .items_center()
        .child(light("tl-close", theme.traffic_close, "×").on_click(|_, window, _| window.remove_window()))
        .child(light("tl-min", theme.traffic_minimize, "−").on_click(|_, window, _| window.minimize_window()))
        .child(light("tl-zoom", theme.traffic_zoom, "+").on_click(|_, window, _| window.zoom_window()))
}

/// Makes `element` a title-bar drag area: a press on empty space moves the
/// window, a double-click zooms it. Controls inside stop their own presses.
pub fn drag_region<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count >= 2 {
            window.zoom_window();
        } else {
            window.start_window_move();
        }
    })
}

/// The outer frame of a client-decorated window: rounded corners and a
/// hairline while floating, resize edges, the window background.
#[derive(IntoElement)]
pub struct WindowFrame {
    child: AnyElement,
}

impl WindowFrame {
    pub fn new(child: impl IntoElement) -> Self {
        Self {
            child: child.into_any_element(),
        }
    }
}

fn floating(window: &Window) -> bool {
    match window.window_decorations() {
        Decorations::Client { tiling } => {
            !(tiling.top || tiling.left || tiling.right || tiling.bottom) && !window.is_maximized()
        }
        Decorations::Server => false,
    }
}

impl RenderOnce for WindowFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let floating = floating(window);
        let edge = |id: &'static str, edge: ResizeEdge| {
            div()
                .id(id)
                .absolute()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge)
                })
        };
        let t = px(5.);
        div()
            .size_full()
            .relative()
            .font_family(theme.font)
            .text_color(theme.label)
            .bg(theme.window)
            .when(floating, |s| {
                s.rounded(px(14.)).border_1().border_color(theme.separator)
            })
            .overflow_hidden()
            .child(self.child)
            .when(floating, |s| {
                s.child(edge("re-t", ResizeEdge::Top).top_0().left(t).right(t).h(t))
                    .child(edge("re-b", ResizeEdge::Bottom).bottom_0().left(t).right(t).h(t))
                    .child(edge("re-l", ResizeEdge::Left).left_0().top(t).bottom(t).w(t))
                    .child(edge("re-r", ResizeEdge::Right).right_0().top(t).bottom(t).w(t))
                    .child(edge("re-tl", ResizeEdge::TopLeft).top_0().left_0().size(t * 2.))
                    .child(edge("re-tr", ResizeEdge::TopRight).top_0().right_0().size(t * 2.))
                    .child(edge("re-bl", ResizeEdge::BottomLeft).bottom_0().left_0().size(t * 2.))
                    .child(edge("re-br", ResizeEdge::BottomRight).bottom_0().right_0().size(t * 2.))
            })
    }
}
