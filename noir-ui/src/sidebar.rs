use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{Theme, icon};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A sidebar row: accent-tinted icon, label, optional count badge.
pub struct SidebarItem {
    id: ElementId,
    icon: &'static str,
    label: SharedString,
    count: Option<u64>,
    selected: bool,
    indent: u8,
    on_click: Option<ClickHandler>,
}

impl SidebarItem {
    pub fn new(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            count: None,
            selected: false,
            indent: 0,
            on_click: None,
        }
    }

    pub fn count(mut self, count: Option<u64>) -> Self {
        self.count = count.filter(|c| *c > 0);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Nesting depth for sub-mailboxes.
    pub fn indent(mut self, indent: u8) -> Self {
        self.indent = indent;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    pub fn render(self, cx: &App) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let hover = theme.hover;
        let mut row = div()
            .id(self.id)
            .h(px(28.))
            .pl(px(8. + 16. * self.indent as f32))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .when(self.selected, |s| s.bg(theme.sidebar_selection))
            .when(!self.selected, |s| s.hover(move |s| s.bg(hover)))
            .child(icon(self.icon, px(16.), theme.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(theme.label)
                    .child(self.label),
            )
            .when_some(self.count, |row, count| {
                row.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.secondary_label)
                        .child(count.to_string()),
                )
            });
        if let Some(handler) = self.on_click {
            row = row.on_click(move |e, w, cx| handler(e, w, cx));
        }
        row.into_any_element()
    }
}

/// A sidebar section heading ("Favourites", an account name) with the
/// disclosure chevron Mail reveals on hover.
pub fn section_header(
    id: impl Into<ElementId>,
    title: SharedString,
    collapsed: bool,
    cx: &App,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = Theme::get(cx);
    div()
        .id(id)
        .group("section-header")
        .h(px(22.))
        .mt(px(12.))
        .px(px(6.))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.tertiary_label)
        .child(div().truncate().child(title))
        .child(
            div()
                .invisible()
                .group_hover("section-header", |s| s.visible())
                .child(icon(
                    if collapsed {
                        "icons/chevron-right.svg"
                    } else {
                        "icons/chevron-down.svg"
                    },
                    px(12.),
                    theme.tertiary_label,
                )),
        )
        .on_click(on_toggle)
        .into_any_element()
}
