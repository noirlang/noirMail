//! noir-ui: macOS 26/27 ("Liquid Glass") controls and design tokens for GPUI.
//!
//! Behaviour comes from GPUI Kit's `gpui-base`; presentation is ours. Every
//! colour a control draws comes from [`Theme`]. Labels are passed in, so the
//! crate carries no language of its own.
//!
//! ```ignore
//! gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(|cx| {
//!     gpui_kit::init(cx);
//!     noir_ui::init(cx);
//!     // open windows; draw with noir_ui::{Theme, ToolButton, TextField, ...}
//! });
//! ```

mod avatar;
mod button;
mod field;
mod menu;
pub mod motion;
mod segmented;
mod sidebar;
mod spinner;
mod switch;
mod theme;
mod tooltip;
mod window;

pub use avatar::{avatar, avatar_or_photo};
pub use motion::Tween;
pub use menu::{Menu, MenuItem};
pub use button::{ButtonKind, PushButton, ToolButton, capsule};
pub use field::{FieldStyle, TextField};
pub use segmented::Segmented;
pub use sidebar::{SidebarItem, section_header};
pub use spinner::spinner;
pub use switch::Switch;
pub use theme::{Appearance, FONT_FAMILIES, FlagColors, MONO_FAMILIES, Theme};
pub use tooltip::Tooltip;
pub use window::{WindowFrame, drag_region, traffic_lights};

use gpui_kit::{App, Hsla, IntoElement, Pixels, Styled, svg};

/// Initializes the theme. Call after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    theme::init(cx);
}

/// A monochrome icon from the registered asset source (`icons/<name>.svg`).
pub fn icon(path: &'static str, size: Pixels, color: Hsla) -> impl IntoElement {
    svg().path(path).size(size).flex_none().text_color(color)
}
