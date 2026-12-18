//! noirMail's own preferences, in its configuration folder
//! (`<config>/noirmail/window.json`, owner-only, replaced atomically by
//! core's `app_config`). Every value is checked when read: the file is
//! user-editable and is never trusted as it stands.

use gpui_kit::{App, AppContext, Global, WindowAppearance};
use noir_ui::Theme;
use serde_json::{Map, Value, json};

use crate::model::BodyMode;

const FILE: &str = "window.json";
pub const ZOOM_MIN: f32 = 0.8;
pub const ZOOM_MAX: f32 = 2.5;
pub const ZOOM_STEP: f32 = 0.1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub look: Look,
    /// The view a message opens in.
    pub body_mode: BodyMode,
    /// The message text's size, 0.8–2.5.
    pub zoom: f32,
    /// Encrypt when every recipient has a key, unless the user says no.
    pub encrypt_by_default: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { look: Look::System, body_mode: BodyMode::default(), zoom: 1., encrypt_by_default: true }
    }
}

impl Global for Prefs {}

/// A zoom on the 5% grid inside the bounds; anything else is 100%.
pub fn clamp_zoom(zoom: f64) -> f32 {
    if !zoom.is_finite() {
        return 1.;
    }
    ((zoom.clamp(ZOOM_MIN as f64, ZOOM_MAX as f64) * 20.).round() / 20.) as f32
}

impl Prefs {
    pub fn parse(value: &Value) -> Self {
        let d = Self::default();
        Self {
            look: match value["appearance"].as_str() {
                Some("light") => Look::Light,
                Some("dark") => Look::Dark,
                _ => Look::System,
            },
            body_mode: match value["bodyMode"].as_str() {
                Some("reader") => BodyMode::Reader,
                Some("plain") => BodyMode::Plain,
                Some("original") => BodyMode::Original,
                _ => d.body_mode,
            },
            zoom: value["bodyZoom"].as_f64().map(clamp_zoom).unwrap_or(d.zoom),
            encrypt_by_default: value["encryptByDefault"].as_bool().unwrap_or(d.encrypt_by_default),
        }
    }

    /// The file's new text: these values over what it held (keys this
    /// version does not know are kept).
    pub fn merge(&self, existing: &Value) -> Value {
        let mut out = existing.as_object().cloned().unwrap_or_else(Map::new);
        out.insert(
            "appearance".into(),
            json!(match self.look {
                Look::System => "system",
                Look::Light => "light",
                Look::Dark => "dark",
            }),
        );
        out.insert(
            "bodyMode".into(),
            json!(match self.body_mode {
                BodyMode::Reader => "reader",
                BodyMode::Original => "original",
                BodyMode::Plain => "plain",
            }),
        );
        out.insert("bodyZoom".into(), json!(self.zoom));
        out.insert("encryptByDefault".into(), json!(self.encrypt_by_default));
        Value::Object(out)
    }
}

fn read_file() -> Value {
    match noirmail_core::platform::app_config::read(FILE) {
        Ok(Some(text)) => serde_json::from_str(&text).unwrap_or(Value::Null),
        Ok(None) => Value::Null,
        Err(error) => {
            log::warn!("preferences unreadable: {error}");
            Value::Null
        }
    }
}

pub fn init(cx: &mut App) {
    cx.set_global(Prefs::parse(&read_file()));
    apply_theme(cx);
}

pub fn get(cx: &App) -> &Prefs {
    cx.global::<Prefs>()
}

/// Changes the preferences, applies them to every window and saves them.
pub fn update(cx: &mut App, change: impl FnOnce(&mut Prefs)) {
    let before = get(cx).clone();
    let mut next = before.clone();
    change(&mut next);
    next.zoom = clamp_zoom(next.zoom as f64);
    if next == before {
        return;
    }
    let look_changed = next.look != before.look;
    cx.set_global(next.clone());
    if look_changed {
        apply_theme(cx);
    }
    cx.refresh_windows();
    cx.background_spawn(async move {
        let text = next.merge(&read_file()).to_string();
        if let Err(error) = noirmail_core::platform::app_config::write(FILE, &text) {
            log::warn!("preferences not saved: {error}");
        }
    })
    .detach();
}

/// The theme the preference asks for (the system's unless one is chosen).
pub fn apply_theme(cx: &mut App) {
    let appearance = match get(cx).look {
        Look::System => cx.window_appearance(),
        Look::Light => WindowAppearance::Light,
        Look::Dark => WindowAppearance::Dark,
    };
    let current = Theme::get(cx);
    let font = current.font;
    if current.appearance == Theme::for_appearance(appearance).appearance {
        return;
    }
    let mut theme = Theme::for_appearance(appearance);
    theme.font = font;
    theme.install(cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_or_hostile_file_gives_safe_values() {
        assert_eq!(Prefs::parse(&Value::Null), Prefs::default());
        let p = Prefs::parse(&json!({"appearance": "dark", "bodyMode": "plain", "bodyZoom": 1.23, "encryptByDefault": false}));
        assert_eq!((p.look, p.body_mode, p.zoom, p.encrypt_by_default), (Look::Dark, BodyMode::Plain, 1.25, false));
        let p = Prefs::parse(&json!({"appearance": 7, "bodyMode": "<script>", "bodyZoom": 1e9, "encryptByDefault": "yes"}));
        assert_eq!((p.look, p.body_mode, p.zoom, p.encrypt_by_default), (Look::System, BodyMode::Original, ZOOM_MAX, true));
        assert_eq!(Prefs::parse(&json!({"bodyZoom": -3})).zoom, ZOOM_MIN);
        assert_eq!(clamp_zoom(f64::NAN), 1.);
    }

    #[test]
    fn saving_keeps_what_it_does_not_know_and_reads_back_the_same() {
        let prefs = Prefs { look: Look::Light, body_mode: BodyMode::Reader, zoom: 1.5, encrypt_by_default: false };
        let merged = prefs.merge(&json!({"sidebarWidth": 240, "bodyMode": "plain"}));
        assert_eq!(merged["sidebarWidth"], 240);
        assert_eq!(Prefs::parse(&merged), prefs);
        assert_eq!(Prefs::parse(&prefs.merge(&json!("not an object"))), prefs);
    }
}
