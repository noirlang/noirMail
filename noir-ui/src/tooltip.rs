//! Mail's small help tag: a rounded popover label under the pointer.

use gpui_kit::{
    Animation, AnimationExt, AnyView, App, AppContext, Context, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, px,
};

use crate::Theme;

pub struct Tooltip {
    text: SharedString,
}

impl Tooltip {
    /// A builder for `.tooltip(..)` on any stateful element.
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip { text: text.clone() }).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        div()
            .mt(px(6.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.separator)
            .shadow_md()
            .font_family(theme.font)
            .text_size(px(11.5))
            .text_color(theme.label)
            .child(self.text.clone())
            // macOS help tags fade in rather than pop.
            .with_animation(
                "tooltip-in",
                Animation::new(crate::motion::QUICK).with_easing(crate::motion::ease_out),
                |tag, t| tag.opacity(t),
            )
    }
}
