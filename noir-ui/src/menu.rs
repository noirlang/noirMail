//! A Mail-style menu: a rounded, shadowed popover of rows. The caller places
//! it (absolutely, at its trigger's edge) and closes it on `on_dismiss`.

use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{Theme, icon};

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub struct MenuItem {
    label: SharedString,
    icon: Option<&'static str>,
    destructive: bool,
    on_click: Handler,
}

impl MenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            destructive: false,
            on_click: Box::new(on_click),
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }
}

pub struct Menu {
    id: ElementId,
    items: Vec<MenuItem>,
    on_dismiss: Option<Handler>,
}

impl Menu {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            on_dismiss: None,
        }
    }

    pub fn item(mut self, item: MenuItem) -> Self {
        self.items.push(item);
        self
    }

    /// Called for a press anywhere outside the menu.
    pub fn on_dismiss(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let dismiss = self.on_dismiss.map(std::rc::Rc::new);
        div()
            .id(self.id)
            .occlude()
            .min_w(px(180.))
            .p(px(5.))
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.separator)
            .shadow_lg()
            .font_family(theme.font)
            .when_some(dismiss, |menu, dismiss| {
                menu.on_mouse_down_out(move |_, window, cx| {
                    dismiss(&ClickEvent::default(), window, cx)
                })
            })
            .children(self.items.into_iter().enumerate().map(|(i, item)| {
                let color = if item.destructive { theme.destructive } else { theme.label };
                let on_click = item.on_click;
                div()
                    .id(("menu-item", i))
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(5.))
                    .text_size(px(13.))
                    .text_color(color)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.accent).text_color(theme.on_accent))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when_some(item.icon, |row, path| row.child(icon(path, px(14.), color)))
                    .child(item.label)
                    .on_click(move |event, window, cx| on_click(event, window, cx))
            }))
            .into_any_element()
    }
}
