//! noirMail's design tokens: the macOS 26/27 system palette Apple Mail draws
//! with. Features draw only with these roles; nothing else holds a raw colour.

use gpui_kit::{App, BoxShadow, Global, Hsla, Rgba, Window, WindowAppearance, point, px, rgba};

/// Font family chain: SF Pro when the user has it installed locally, else
/// Inter, Segoe UI on Windows, Adwaita Sans (an Inter derivative shipped by
/// GNOME), then families most Linux systems carry. A family is only taken when
/// it has a real bold face (see [`pick_font`]).
pub const FONT_FAMILIES: &[&str] = &[
    "SF Pro Text",
    "SF Pro",
    "Inter",
    "Segoe UI",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    "Open Sans",
    "DejaVu Sans",
    "Liberation Sans",
];
pub const MONO_FAMILIES: &[&str] = &["SF Mono", "JetBrains Mono", "Adwaita Mono"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug)]
pub struct FlagColors {
    pub red: Hsla,
    pub orange: Hsla,
    pub yellow: Hsla,
    pub green: Hsla,
    pub blue: Hsla,
    pub purple: Hsla,
    pub gray: Hsla,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub appearance: Appearance,
    pub font: &'static str,
    // Surfaces
    pub window: Hsla,
    pub sidebar: Hsla,
    pub sidebar_border: Hsla,
    pub content: Hsla,
    pub toolbar_glass: Hsla,
    pub toolbar_glass_border: Hsla,
    pub popover: Hsla,
    pub control: Hsla,
    pub control_hover: Hsla,
    pub control_pressed: Hsla,
    /// Push-button fill.
    pub control_strong: Hsla,
    pub field: Hsla,
    pub field_border: Hsla,
    pub link: Hsla,
    // Text
    pub label: Hsla,
    pub secondary_label: Hsla,
    pub tertiary_label: Hsla,
    pub quaternary_label: Hsla,
    pub on_accent: Hsla,
    // Lines
    pub separator: Hsla,
    pub grid: Hsla,
    // Accent and selection
    pub accent: Hsla,
    pub selection: Hsla,
    pub selection_unfocused: Hsla,
    pub sidebar_selection: Hsla,
    pub hover: Hsla,
    pub unread: Hsla,
    pub vip: Hsla,
    pub flags: FlagColors,
    pub destructive: Hsla,
    pub junk_banner: Hsla,
    pub quote_bar: Hsla,
    // Window controls
    pub traffic_close: Hsla,
    pub traffic_minimize: Hsla,
    pub traffic_zoom: Hsla,
    pub traffic_inactive: Hsla,
    pub shadow: Hsla,
}

impl Global for Theme {}

fn c(value: u32) -> Hsla {
    let rgba: Rgba = rgba(value);
    rgba.into()
}

impl Theme {
    pub fn light() -> Self {
        Self {
            appearance: Appearance::Light,
            font: FONT_FAMILIES[0],
            window: c(0xffffffff),
            sidebar: c(0xf3f3f5ff),
            sidebar_border: c(0x0000000f),
            content: c(0xffffffff),
            toolbar_glass: c(0xffffffcc),
            toolbar_glass_border: c(0x0000001a),
            popover: c(0xf6f6f8f2),
            control: c(0x0000000a),
            control_hover: c(0x00000012),
            control_pressed: c(0x0000001f),
            control_strong: c(0xffffffff),
            field: c(0xffffffff),
            field_border: c(0x00000026),
            link: c(0x0068daff),
            label: c(0x000000d9),
            secondary_label: c(0x00000080),
            tertiary_label: c(0x00000042),
            quaternary_label: c(0x0000001a),
            on_accent: c(0xffffffff),
            separator: c(0x0000001a),
            grid: c(0x0000000d),
            accent: c(0x0088ffff),
            selection: c(0x0064e1ff),
            selection_unfocused: c(0x0000001c),
            sidebar_selection: c(0x00000014),
            hover: c(0x0000000a),
            unread: c(0x0088ffff),
            vip: c(0x8e8e93ff),
            flags: FlagColors {
                red: c(0xff383cff),
                orange: c(0xff8d28ff),
                yellow: c(0xffcc00ff),
                green: c(0x34c759ff),
                blue: c(0x0088ffff),
                purple: c(0xcb30e0ff),
                gray: c(0x8e8e93ff),
            },
            destructive: c(0xff383cff),
            junk_banner: c(0xfdf2d0ff),
            quote_bar: c(0x0088ff99),
            traffic_close: c(0xff5f57ff),
            traffic_minimize: c(0xfebc2eff),
            traffic_zoom: c(0x28c840ff),
            traffic_inactive: c(0xd1d1d6ff),
            shadow: c(0x00000040),
        }
    }

    pub fn dark() -> Self {
        Self {
            appearance: Appearance::Dark,
            font: FONT_FAMILIES[0],
            window: c(0x1e1e1eff),
            sidebar: c(0x2a2a2cff),
            sidebar_border: c(0xffffff14),
            content: c(0x1e1e1eff),
            toolbar_glass: c(0x2c2c2ecc),
            toolbar_glass_border: c(0xffffff1f),
            popover: c(0x2c2c2ef2),
            control: c(0xffffff14),
            control_hover: c(0xffffff1f),
            control_pressed: c(0xffffff2e),
            control_strong: c(0xffffff33),
            field: c(0xffffff0d),
            field_border: c(0xffffff26),
            link: c(0x4aa3ffff),
            label: c(0xffffffd9),
            secondary_label: c(0xffffff8c),
            tertiary_label: c(0xffffff40),
            quaternary_label: c(0xffffff1a),
            on_accent: c(0xffffffff),
            separator: c(0xffffff1a),
            grid: c(0xffffff0d),
            accent: c(0x0091ffff),
            selection: c(0x0059d1ff),
            selection_unfocused: c(0xffffff1f),
            sidebar_selection: c(0xffffff1a),
            hover: c(0xffffff0f),
            unread: c(0x0091ffff),
            vip: c(0x98989dff),
            flags: FlagColors {
                red: c(0xff4245ff),
                orange: c(0xff9230ff),
                yellow: c(0xffd600ff),
                green: c(0x30d158ff),
                blue: c(0x0091ffff),
                purple: c(0xdb34f2ff),
                gray: c(0x98989dff),
            },
            destructive: c(0xff4245ff),
            junk_banner: c(0x3d3520ff),
            quote_bar: c(0x0091ff99),
            traffic_close: c(0xff5f57ff),
            traffic_minimize: c(0xfebc2eff),
            traffic_zoom: c(0x28c840ff),
            traffic_inactive: c(0xffffff26),
            shadow: c(0x00000080),
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            _ => Self::light(),
        }
    }

    /// The accent focus ring around a focused field.
    pub fn focus_ring_shadow(&self) -> BoxShadow {
        BoxShadow {
            color: self.accent.opacity(0.35),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(3.),
            inset: false,
        }
    }

    pub fn get(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }

    pub fn sync(window: &Window, cx: &mut App) {
        let mut next = Self::for_appearance(window.appearance());
        let current = cx.try_global::<Theme>();
        let changed = current.is_none_or(|t| t.appearance != next.appearance);
        if let Some(current) = current {
            next.font = current.font;
        }
        if changed {
            next.install(cx);
        }
    }

    /// Makes this the theme, for noir-ui's own controls and for the text
    /// fields Base draws: their caret, selection and placeholder take its
    /// colours (Base's default palette is light, so a dark window would get
    /// a near-black caret it cannot show).
    pub fn install(self, cx: &mut App) {
        let base = gpui_kit::base::Theme::global_mut(cx);
        base.appearance = match self.appearance {
            Appearance::Dark => gpui_kit::base::ThemeAppearance::Dark,
            Appearance::Light => gpui_kit::base::ThemeAppearance::Light,
        };
        let colors = &mut base.tokens.colors;
        colors.foreground = self.label;
        colors.surface_foreground = self.label;
        colors.muted_foreground = self.tertiary_label;
        colors.selection = self.selection;
        colors.ring = self.accent;
        colors.destructive = self.destructive;
        cx.set_global(self);
    }
}

pub fn init(cx: &mut App) {
    let font = pick_font(cx);
    let mut theme = Theme::for_appearance(cx.window_appearance());
    theme.font = font;
    theme.install(cx);
}

/// Chooses the first family in [`FONT_FAMILIES`] that the system has with a
/// bold face of its own.
///
/// A family installed as a single variable font (Adwaita Sans, Cantarell and
/// often Inter on Linux) resolves every weight to that one face, and GPUI
/// does not draw its bold instance: headings, `<b>` and the interface's bold
/// labels would all come out regular. Such a family is used only when no
/// family on the list has a separate bold face.
fn pick_font(cx: &App) -> &'static str {
    let system = cx.text_system();
    let names = system.all_font_names();
    let installed: Vec<&'static str> = FONT_FAMILIES
        .iter()
        .copied()
        .filter(|family| names.iter().any(|name| name == family))
        .collect();
    let has_bold = |family: &str| {
        let regular = gpui_kit::font(family.to_owned());
        system.resolve_font(&regular) != system.resolve_font(&regular.clone().bold())
    };
    first_with_bold(&installed, has_bold).unwrap_or("Adwaita Sans")
}

/// The first family with a bold face, else the first family at all.
fn first_with_bold(
    installed: &[&'static str],
    has_bold: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    installed
        .iter()
        .copied()
        .find(|family| has_bold(family))
        .or_else(|| installed.first().copied())
}

#[cfg(test)]
mod tests {
    use super::first_with_bold;

    #[test]
    fn a_family_without_its_own_bold_face_gives_way() {
        let picked = first_with_bold(&["Adwaita Sans", "Noto Sans"], |family| family == "Noto Sans");
        assert_eq!(picked, Some("Noto Sans"));
    }

    #[test]
    fn without_any_bold_face_the_first_installed_family_stays() {
        assert_eq!(first_with_bold(&["Adwaita Sans", "Cantarell"], |_| false), Some("Adwaita Sans"));
        assert_eq!(first_with_bold(&[], |_| true), None);
    }
}
