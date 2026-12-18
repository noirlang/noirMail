//! Settings: Mail's settings window, holding the settings that
//! noirMail has (appearance, accounts, reading, composing) and its own
//! (encryption). Preferences apply at once (`prefs`); account changes are
//! saved to noirMail's registry with `accounts.save`, never anywhere else.

use std::time::Duration;

use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, FontWeight,
    Global, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, TitlebarOptions, WeakEntity, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowHandle, WindowOptions, actions,
    base::input::{InputState, Textarea, TextareaState},
    div, prelude::FluentBuilder, px, size,
};
use noir_ui::{
    ButtonKind, PushButton, Segmented, Switch, TextField, Theme, ToolButton, Tween, WindowFrame, avatar_or_photo,
    drag_region, icon, motion, spinner, traffic_lights,
};
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::mail_window::MailWindow;
use crate::model::{Account, BodyMode, MAX_SIGNATURE, clean_signature};
use crate::prefs::{self, Look};
use crate::tr;

actions!(settings, [CloseSettings, NextPane, PreviousPane]);

const KEY_CONTEXT: &str = "Settings";

pub fn bind_keys(cx: &mut App) {
    let close: &'static str = if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" };
    cx.bind_keys([
        KeyBinding::new(close, CloseSettings, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", CloseSettings, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-tab", NextPane, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousPane, Some(KEY_CONTEXT)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    General,
    Accounts,
    Reading,
    Composing,
    Encryption,
    Shortcuts,
}

const PANES: [(Pane, &str, &str); 6] = [
    (Pane::General, "icons/settings.svg", tr::PANE_GENERAL),
    (Pane::Accounts, "icons/at-sign.svg", tr::PANE_ACCOUNTS),
    (Pane::Reading, "icons/book-open-text.svg", tr::PANE_READING),
    (Pane::Composing, "icons/pen-line.svg", tr::PANE_COMPOSING),
    (Pane::Encryption, "icons/lock-keyhole.svg", tr::PANE_ENCRYPTION),
    (Pane::Shortcuts, "icons/keyboard.svg", tr::PANE_SHORTCUTS),
];

/// The one Settings window, brought forward when asked for again.
struct Open(WindowHandle<SettingsWindow>);
impl Global for Open {}

pub fn open(mail: WeakEntity<MailWindow>, mail_window: AnyWindowHandle, accounts: Vec<Account>, cx: &mut App) {
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0)
        && handle
            .update(cx, |this, window, cx| {
                this.set_accounts(accounts.clone(), window, cx);
                window.activate_window();
            })
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(720.), px(600.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(tr::SETTINGS.into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui_kit::point(px(16.), px(14.))),
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(620.), px(460.))),
        app_id: Some("tr.noirlang.noirmail".into()),
        kind: gpui_kit::WindowKind::Floating,
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| SettingsWindow::new(mail, mail_window, accounts, window, cx))
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => {
            cx.update(|cx| cx.set_global(Open(handle)));
        }
        Err(error) => log::warn!("settings window: {error:#}"),
    })
    .detach();
}

/// One account's own key in the keyring.
#[derive(Clone)]
struct OwnKey {
    email: SharedString,
    /// (user id, fingerprint, verified) when there is one.
    key: Option<(SharedString, SharedString, bool)>,
}

pub struct SettingsWindow {
    focus: FocusHandle,
    mail: WeakEntity<MailWindow>,
    mail_window: AnyWindowHandle,
    pane: Pane,
    pane_anim: Tween,
    tab_anim: Tween,
    accounts: Vec<Account>,
    selected: usize,
    label: Entity<InputState>,
    name: Entity<InputState>,
    signature: Entity<TextareaState>,
    saving: bool,
    /// (ok, text) after a save or removal.
    status: Option<(bool, SharedString)>,
    status_anim: Tween,
    confirm_remove: bool,
    confirm_anim: Tween,
    removing: bool,
    /// Server names per account id, from the registry.
    servers: Vec<(SharedString, SharedString, SharedString)>,
    gpg: Option<bool>,
    keys: Vec<OwnKey>,
    keys_loading: bool,
    look_anim: Tween,
    mode_anim: Tween,
    encrypt_anim: Tween,
}

impl SettingsWindow {
    fn new(
        mail: WeakEntity<MailWindow>,
        mail_window: AnyWindowHandle,
        accounts: Vec<Account>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let first = accounts.first().cloned();
        let label = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr::ACCOUNT_DESCRIPTION_HINT)
                .default_value(first.as_ref().map(|a| a.label.clone()).unwrap_or_default())
        });
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr::ACCOUNT_NAME_HINT)
                .default_value(first.as_ref().map(|a| a.sender_name.clone()).unwrap_or_default())
        });
        let signature = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(true)
                .default_value(first.as_ref().map(|a| a.signature.clone()).unwrap_or_default())
        });
        for state in [&label, &name] {
            cx.observe(state, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&signature, |_, _, cx| cx.notify()).detach();
        let prefs = prefs::get(cx).clone();
        let mut this = Self {
            focus,
            mail,
            mail_window,
            pane: Pane::General,
            pane_anim: Tween::play(motion::PANEL),
            tab_anim: Tween::new(0.),
            accounts,
            selected: 0,
            label,
            name,
            signature,
            saving: false,
            status: None,
            status_anim: Tween::new(1.),
            confirm_remove: false,
            confirm_anim: Tween::new(0.),
            removing: false,
            servers: Vec::new(),
            gpg: None,
            keys: Vec::new(),
            keys_loading: false,
            look_anim: Tween::new(look_index(prefs.look)),
            mode_anim: Tween::new(mode_index(prefs.body_mode)),
            encrypt_anim: Tween::new(if prefs.encrypt_by_default { 1. } else { 0. }),
        };
        this.load_servers(cx);
        this
    }

    fn set_accounts(&mut self, accounts: Vec<Account>, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.accounts.get(self.selected).map(|a| a.id.clone());
        self.accounts = accounts;
        let index = id.and_then(|id| self.accounts.iter().position(|a| a.id == id)).unwrap_or(0);
        self.select_account(index, window, cx);
        self.load_servers(cx);
        if self.pane == Pane::Encryption {
            self.check_keys(cx);
        }
    }

    fn show(&mut self, pane: Pane, cx: &mut Context<Self>) {
        if self.pane == pane {
            return;
        }
        let from = PANES.iter().position(|(p, ..)| *p == self.pane).unwrap_or(0) as f32;
        let to = PANES.iter().position(|(p, ..)| *p == pane).unwrap_or(0) as f32;
        self.tab_anim.jump(from);
        self.tab_anim.set(to, Duration::from_millis(200));
        self.pane = pane;
        self.pane_anim = Tween::play(motion::PANEL);
        self.confirm_remove = false;
        self.status = None;
        if pane == Pane::Encryption && self.keys.is_empty() {
            self.check_keys(cx);
        }
        cx.notify();
    }

    fn select_account(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = index.min(self.accounts.len().saturating_sub(1));
        self.confirm_remove = false;
        self.status = None;
        let account = self.accounts.get(self.selected).cloned();
        let (label, name, signature) = account
            .map(|a| (a.label, a.sender_name, a.signature))
            .unwrap_or_default();
        self.label.update(cx, |s, cx| s.set_value(label, window, cx));
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.signature.update(cx, |s, cx| s.set_value(signature, window, cx));
        cx.notify();
    }

    // ----- what the fields hold ----------------------------------------------

    fn edited(&self, cx: &App) -> Option<(String, String, String)> {
        let account = self.accounts.get(self.selected)?;
        let label = clean_line(&self.label.read(cx).value());
        let name = clean_line(&self.name.read(cx).value());
        let signature = clean_signature(&self.signature.read(cx).value());
        let changed = label != clean_line(&account.label)
            || name != clean_line(&account.sender_name)
            || signature != account.signature.as_ref();
        changed.then_some((label, name, signature))
    }

    fn set_status(&mut self, ok: bool, text: impl Into<SharedString>) {
        self.status = Some((ok, text.into()));
        self.status_anim = Tween::play(motion::POPOVER);
    }

    /// Tells the main window its accounts changed.
    fn accounts_changed(&self, cx: &mut App) {
        let mail = self.mail.clone();
        let _ = self.mail_window.update(cx, |_, window, cx| {
            let _ = mail.update(cx, |mail, cx| mail.accounts_changed(window, cx));
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some((label, name, signature)) = self.edited(cx) else { return };
        let Some(account) = self.accounts.get(self.selected).cloned() else { return };
        self.saving = true;
        self.status = None;
        cx.notify();
        let backend = Backend::global(cx);
        let id = account.id.to_string();
        let (l, n, s) = (label.clone(), name.clone(), signature.clone());
        cx.spawn(async move |this, cx| {
            let result = edit_registry(&backend, false, |accounts| {
                let entry = accounts.iter_mut().find(|a| a["id"] == id.as_str()).ok_or(tr::SAVE_FAILED)?;
                entry["label"] = json!(l);
                entry["senderName"] = json!(n);
                entry["signature"] = json!(s);
                Ok(())
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(()) => {
                        if let Some(a) = this.accounts.iter_mut().find(|a| a.id == account.id) {
                            a.label = label.into();
                            a.sender_name = name.into();
                            a.signature = signature.into();
                        }
                        this.set_status(true, tr::SAVED);
                        this.accounts_changed(cx);
                    }
                    Err(error) => this.set_status(false, error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_remove(&mut self, cx: &mut Context<Self>) {
        if self.accounts.get(self.selected).is_none() {
            return;
        }
        self.confirm_remove = true;
        self.confirm_anim = Tween::play(motion::SHEET);
        self.status = None;
        cx.notify();
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.accounts.get(self.selected).cloned() else { return };
        if self.removing {
            return;
        }
        self.removing = true;
        cx.notify();
        let backend = Backend::global(cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let id = account.id.to_string();
            // The saved sign-in goes first: a keyring that cannot be reached
            // keeps the account, to try again (as omamail did).
            let forgotten = backend
                .request("credentials.delete", json!({"kind": credential_kind(&account.provider), "accountId": id}))
                .await;
            let result = match forgotten {
                Err(_) => Err(tr::REMOVE_FAILED_KEYRING.to_owned()),
                Ok(_) => {
                    edit_registry(&backend, true, |accounts| {
                        accounts.retain(|a| a["id"] != id.as_str());
                        Ok(())
                    })
                    .await
                }
            };
            if result.is_ok() {
                crate::cache::forget(&id);
            }
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.removing = false;
                    this.confirm_remove = false;
                    match result {
                        Ok(()) => {
                            this.accounts.retain(|a| a.id != account.id);
                            this.select_account(0, window, cx);
                            this.servers.retain(|(id, ..)| *id != account.id);
                            this.keys.retain(|k| k.email != account.email);
                            this.accounts_changed(cx);
                        }
                        Err(error) => this.set_status(false, error),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn load_servers(&mut self, cx: &mut Context<Self>) {
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let Ok(read) = backend.request("accounts.read", json!({})).await else { return };
            let servers = servers_of(&read["registry"]);
            let _ = this.update(cx, |this, cx| {
                this.servers = servers;
                cx.notify();
            });
        })
        .detach();
    }

    fn check_keys(&mut self, cx: &mut Context<Self>) {
        let emails: Vec<String> = self.accounts.iter().map(|a| a.email.to_string()).collect();
        if emails.is_empty() || self.keys_loading {
            return;
        }
        self.keys_loading = true;
        cx.notify();
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let result = backend.request("pgp.lookup", json!({"emails": emails})).await;
            let _ = this.update(cx, |this, cx| {
                this.keys_loading = false;
                match result {
                    Ok(value) => {
                        this.gpg = Some(value["available"] == true);
                        this.keys = own_keys(&value);
                    }
                    Err(_) => this.gpg = Some(false),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn step_pane(&mut self, by: isize, cx: &mut Context<Self>) {
        let at = PANES.iter().position(|(p, ..)| *p == self.pane).unwrap_or(0) as isize;
        let next = (at + by).rem_euclid(PANES.len() as isize) as usize;
        self.show(PANES[next].0, cx);
    }

    fn close(&mut self, _: &CloseSettings, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

// ----- pure helpers ---------------------------------------------------------

fn look_index(look: Look) -> f32 {
    match look {
        Look::System => 0.,
        Look::Light => 1.,
        Look::Dark => 2.,
    }
}

fn mode_index(mode: BodyMode) -> f32 {
    match mode {
        BodyMode::Reader => 0.,
        BodyMode::Original => 1.,
        BodyMode::Plain => 2.,
    }
}

/// One header-safe line: control characters become spaces, runs of space
/// collapse, at most 200 characters.
fn clean_line(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
}

/// The keyring secret an account's sign-in is saved under.
fn credential_kind(provider: &str) -> &'static str {
    match provider {
        "jmap" => "jmap-secret",
        "gmail" => "google-refresh-token",
        "outlook" => "outlook-refresh-token",
        _ => "imap-password",
    }
}

/// `host:port` of each account's servers, from the registry.
fn servers_of(registry: &Value) -> Vec<(SharedString, SharedString, SharedString)> {
    let server = |host: &Value, port: &Value| -> SharedString {
        match (host.as_str().map(clean_line).filter(|h| !h.is_empty()), port.as_u64()) {
            (Some(host), Some(port)) => format!("{host}:{port}").into(),
            (Some(host), None) => host.into(),
            _ => "—".into(),
        }
    };
    registry["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let id = a["id"].as_str()?;
            let imap = &a["imap"];
            Some((id.to_owned().into(), server(&imap["imapHost"], &imap["imapPort"]), server(&imap["smtpHost"], &imap["smtpPort"])))
        })
        .collect()
}

fn own_keys(value: &Value) -> Vec<OwnKey> {
    value["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| OwnKey {
            email: clean_line(k["email"].as_str().unwrap_or("")).into(),
            key: (k["found"] == true).then(|| {
                (
                    clean_line(k["userId"].as_str().unwrap_or("")).into(),
                    grouped_fingerprint(k["fingerprint"].as_str().unwrap_or("")).into(),
                    k["verified"] == true,
                )
            }),
        })
        .collect()
}

/// `0123 4567 89AB …`: a fingerprint as people compare it.
fn grouped_fingerprint(fingerprint: &str) -> String {
    let hex: Vec<char> = fingerprint.chars().filter(char::is_ascii_hexdigit).map(|c| c.to_ascii_uppercase()).collect();
    hex.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// A shortcut as the keyboard shows it: `Ctrl+Shift+N` (modifiers in the
/// usual order, whatever order the binding names them).
fn key_label(mac: &str) -> String {
    let keys = crate::mail_window::keys(mac);
    // "cmd--" is Ctrl and the minus key.
    let (mods, key) = match keys.strip_suffix("--") {
        Some(mods) => (mods.split('-').collect::<Vec<_>>(), "-"),
        None => {
            let mut parts: Vec<&str> = keys.split('-').collect();
            let key = parts.pop().unwrap_or("");
            (parts, key)
        }
    };
    let rank = |m: &&str| ["ctrl", "alt", "shift", "cmd"].iter().position(|x| x == m).unwrap_or(9);
    let mut mods = mods;
    mods.sort_by_key(rank);
    mods.into_iter()
        .chain(std::iter::once(key))
        .map(|part| match part {
            "ctrl" => "Ctrl".to_owned(),
            "alt" => "Alt".to_owned(),
            "shift" => "Shift".to_owned(),
            "cmd" => "⌘".to_owned(),
            "delete" => "Delete".to_owned(),
            "backspace" => "Geri Silme".to_owned(),
            "escape" => "Esc".to_owned(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Reads the registry, lets `change` edit its accounts, and saves it under
/// the revision it read (a concurrent change makes the save fail rather
/// than be overwritten).
async fn edit_registry(
    backend: &Backend,
    allow_drop: bool,
    change: impl FnOnce(&mut Vec<Value>) -> Result<(), &'static str>,
) -> Result<(), String> {
    let current = backend.request("accounts.read", json!({})).await.map_err(|_| tr::SAVE_FAILED.to_owned())?;
    let revision = current["revision"].as_str().unwrap_or("").to_owned();
    let mut registry = current["registry"].clone();
    if registry["version"] != 1 {
        return Err(tr::SAVE_FAILED.into());
    }
    let accounts = registry["accounts"].as_array_mut().ok_or(tr::SAVE_FAILED)?;
    change(accounts)?;
    let remaining: Vec<String> = accounts.iter().filter_map(|a| a["id"].as_str().map(str::to_owned)).collect();
    let active = registry["activeId"].as_str().unwrap_or("");
    if !remaining.iter().any(|id| id == active) {
        registry["activeId"] = json!(remaining.first().cloned().unwrap_or_default());
    }
    backend
        .request(
            "accounts.save",
            json!({"registry": registry, "revision": revision, "allowDrop": allow_drop, "releasedIds": []}),
        )
        .await
        .map(|_| ())
        .map_err(|e| format!("{} ({})", tr::SAVE_FAILED, e.0))
}

// ----- drawing --------------------------------------------------------------

/// A grouped box of rows, as System Settings draws them.
fn group(theme: &Theme, rows: Vec<AnyElement>) -> AnyElement {
    let count = rows.len();
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .bg(theme.content)
        .border_1()
        .border_color(theme.separator)
        .children(rows.into_iter().enumerate().map(|(i, row)| {
            div()
                .when(i + 1 < count, |s| s.border_b_1().border_color(theme.separator))
                .child(row)
        }))
        .into_any_element()
}

/// One row: a title (and an optional note under it) and a control.
fn row(theme: &Theme, title: &str, note: Option<&str>, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(14.))
        .py(px(10.))
        .min_h(px(44.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).text_color(theme.label).child(title.to_owned()))
                .when_some(note, |s, note| {
                    s.child(div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.secondary_label).child(note.to_owned()))
                }),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// A labelled field in a form (accounts).
fn field(theme: &Theme, title: &str, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .w(px(150.))
                .flex_none()
                .text_align(gpui_kit::TextAlign::Right)
                .text_size(px(13.))
                .text_color(theme.secondary_label)
                .child(title.to_owned()),
        )
        .child(div().flex_1().min_w_0().child(control))
        .into_any_element()
}

fn read_only(theme: &Theme, text: impl Into<SharedString>) -> AnyElement {
    div()
        .h(px(30.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .text_color(theme.label)
        .truncate()
        .child(text.into())
        .into_any_element()
}

fn heading(theme: &Theme, text: &str) -> AnyElement {
    div()
        .px(px(4.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.secondary_label)
        .child(text.to_owned())
        .into_any_element()
}

fn note(theme: &Theme, text: &str) -> AnyElement {
    div()
        .px(px(4.))
        .text_size(px(11.5))
        .line_height(px(16.))
        .text_color(theme.secondary_label)
        .child(text.to_owned())
        .into_any_element()
}

impl SettingsWindow {
    fn render_general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let look = prefs::get(cx).look;
        let weak = cx.entity().downgrade();
        let looks = Segmented::new("look", [tr::LOOK_SYSTEM, tr::LOOK_LIGHT, tr::LOOK_DARK])
            .selected(look_index(look) as usize)
            .position(self.look_anim.get(window))
            .segment_width(72.)
            .on_select(move |i, _, cx| {
                let next = [Look::System, Look::Light, Look::Dark][i];
                let _ = weak.update(cx, |this, cx| {
                    this.look_anim.jump(look_index(prefs::get(cx).look));
                    this.look_anim.set(i as f32, Duration::from_millis(200));
                    cx.notify();
                });
                prefs::update(cx, |p| p.look = next);
            })
            .render(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(group(&theme, vec![row(&theme, tr::APPEARANCE, Some(tr::APPEARANCE_NOTE), looks)]))
            .child(group(
                &theme,
                vec![
                    row(&theme, tr::NEW_MAIL_CHECK, None, div().text_size(px(13.)).text_color(theme.secondary_label).child(tr::NEW_MAIL_EVERY)),
                    row(
                        &theme,
                        tr::VERSION,
                        None,
                        div().text_size(px(13.)).text_color(theme.secondary_label).child(format!("{} {}", tr::APP_NAME, env!("CARGO_PKG_VERSION"))),
                    ),
                ],
            ))
            .child(group(&theme, vec![row(&theme, tr::DATA_FOLDER, Some(tr::DATA_FOLDER_NOTE), div())]))
            .into_any_element()
    }

    fn render_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let list = div()
            .id("settings-accounts")
            .w(px(210.))
            .flex_none()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(theme.content)
            .border_1()
            .border_color(theme.separator)
            .overflow_hidden()
            .child(
                div()
                    .id("settings-account-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when(self.accounts.is_empty(), |s| {
                        s.child(div().p(px(10.)).text_size(px(12.)).text_color(theme.secondary_label).child(tr::NO_ACCOUNTS))
                    })
                    .children(self.accounts.iter().enumerate().map(|(i, account)| {
                        let selected = i == self.selected;
                        div()
                            .id(("settings-account", i))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(7.))
                            .cursor_pointer()
                            .when(selected, |s| s.bg(theme.selection))
                            .when(!selected, |s| s.hover(|s| s.bg(theme.hover)))
                            .child(avatar_or_photo(initials(account), None, px(28.)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if selected { gpui_kit::white() } else { theme.label })
                                            .child(if account.label.is_empty() { account.email.clone() } else { account.label.clone() }),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(if selected { gpui_kit::white().opacity(0.8) } else { theme.secondary_label })
                                            .child(account.email.clone()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| this.select_account(i, window, cx)))
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .px(px(4.))
                    .py(px(4.))
                    .border_t_1()
                    .border_color(theme.separator)
                    .child(
                        ToolButton::new("settings-add-account", "icons/plus.svg")
                            .tooltip(tr::ADD_ACCOUNT_ELLIPSIS)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mail = this.mail.clone();
                                let _ = this.mail_window.update(cx, |_, window, cx| {
                                    let _ = mail.update(cx, |mail, cx| mail.add_account(window, cx));
                                });
                            }))
                            .render(cx),
                    )
                    .child(
                        ToolButton::new("settings-remove-account", "icons/minus.svg")
                            .tooltip(tr::REMOVE_ACCOUNT_ELLIPSIS)
                            .disabled(self.accounts.is_empty() || self.removing)
                            .on_click(cx.listener(|this, _, _, cx| this.ask_remove(cx)))
                            .render(cx),
                    ),
            );
        let details = match self.accounts.get(self.selected) {
            None => div().into_any_element(),
            Some(account) => {
                let (incoming, outgoing) = self
                    .servers
                    .iter()
                    .find(|(id, ..)| *id == account.id)
                    .map(|(_, i, o)| (i.clone(), o.clone()))
                    .unwrap_or_else(|| ("—".into(), "—".into()));
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(field(&theme, tr::ACCOUNT_DESCRIPTION, TextField::new(&self.label)))
                    .child(field(&theme, tr::ACCOUNT_NAME, TextField::new(&self.name)))
                    .child(field(&theme, tr::ACCOUNT_ADDRESS, read_only(&theme, account.email.clone())))
                    .child(field(&theme, tr::ACCOUNT_TYPE, read_only(&theme, provider_title(&account.provider))))
                    .child(field(&theme, tr::ACCOUNT_INCOMING, read_only(&theme, incoming)))
                    .child(field(&theme, tr::ACCOUNT_OUTGOING, read_only(&theme, outgoing)))
                    .child(self.render_save_row(window, cx))
                    .into_any_element()
            }
        };
        div()
            .flex()
            .gap(px(18.))
            .h(px(420.))
            .child(list)
            .child(details)
            .into_any_element()
    }

    /// "Kaydet" and what the last save said.
    fn render_save_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let dirty = self.edited(cx).is_some();
        let t = self.status_anim.get(window);
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .pt(px(6.))
            .when_some(self.status.clone(), |s, (ok, text)| {
                s.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .opacity(t)
                        .text_size(px(12.))
                        .text_color(if ok { theme.secondary_label } else { theme.destructive })
                        .child(icon(
                            if ok { "icons/circle-check.svg" } else { "icons/circle-alert.svg" },
                            px(14.),
                            if ok { theme.secondary_label } else { theme.destructive },
                        ))
                        .child(text),
                )
            })
            .when(self.saving, |s| s.child(spinner(px(14.), theme.secondary_label)))
            .child(
                PushButton::new("settings-save", tr::SAVE)
                    .kind(ButtonKind::Default)
                    .disabled(!dirty || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                    .render(cx),
            )
            .into_any_element()
    }

    fn render_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let prefs = prefs::get(cx).clone();
        let weak = cx.entity().downgrade();
        let modes = Segmented::new("default-view", [tr::MODE_READER, tr::MODE_ORIGINAL, tr::MODE_PLAIN])
            .selected(mode_index(prefs.body_mode) as usize)
            .position(self.mode_anim.get(window))
            .segment_width(84.)
            .on_select(move |i, _, cx| {
                let mode = [BodyMode::Reader, BodyMode::Original, BodyMode::Plain][i];
                let _ = weak.update(cx, |this, cx| {
                    this.mode_anim.jump(mode_index(prefs::get(cx).body_mode));
                    this.mode_anim.set(i as f32, Duration::from_millis(200));
                    cx.notify();
                });
                prefs::update(cx, |p| p.body_mode = mode);
            })
            .render(cx);
        let zoom = prefs.zoom;
        let sizes = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                ToolButton::new("text-smaller", "icons/minus.svg")
                    .tooltip(tr::TEXT_SMALLER)
                    .disabled(zoom <= prefs::ZOOM_MIN + 0.001)
                    .on_click(|_, _, cx| prefs::update(cx, |p| p.zoom -= prefs::ZOOM_STEP))
                    .render(cx),
            )
            .child(
                div()
                    .w(px(48.))
                    .text_align(gpui_kit::TextAlign::Center)
                    .text_size(px(13.))
                    .text_color(theme.label)
                    .child(format!("%{}", (zoom * 100.).round() as i32)),
            )
            .child(
                ToolButton::new("text-bigger", "icons/plus.svg")
                    .tooltip(tr::TEXT_BIGGER)
                    .disabled(zoom >= prefs::ZOOM_MAX - 0.001)
                    .on_click(|_, _, cx| prefs::update(cx, |p| p.zoom += prefs::ZOOM_STEP))
                    .render(cx),
            )
            .child(
                PushButton::new("text-reset", tr::RESET)
                    .disabled((zoom - 1.).abs() < 0.001)
                    .on_click(|_, _, cx| prefs::update(cx, |p| p.zoom = 1.))
                    .render(cx),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(group(
                &theme,
                vec![
                    row(&theme, tr::DEFAULT_VIEW, Some(tr::DEFAULT_VIEW_NOTE), modes),
                    row(&theme, tr::TEXT_SIZE, None, sizes),
                ],
            ))
            .child(
                div()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(theme.separator)
                    .bg(theme.content)
                    .px(px(16.))
                    .py(px(14.))
                    .text_size(px(14. * zoom))
                    .line_height(px(20. * zoom))
                    .text_color(theme.label)
                    .child(tr::TEXT_SAMPLE),
            )
            .child(group(
                &theme,
                vec![row(
                    &theme,
                    tr::REMOTE_CONTENT,
                    Some(tr::REMOTE_CONTENT_NOTE),
                    div().text_size(px(13.)).text_color(theme.secondary_label).child(tr::REMOTE_CONTENT_ALWAYS_ASK),
                )],
            ))
            .into_any_element()
    }

    fn render_composing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        if self.accounts.is_empty() {
            return note(&theme, tr::NO_ACCOUNTS);
        }
        let chooser = div().flex().flex_wrap().gap(px(6.)).children(self.accounts.iter().enumerate().map(|(i, a)| {
            let on = i == self.selected;
            div()
                .id(("signature-account", i))
                .px(px(10.))
                .py(px(4.))
                .rounded_full()
                .cursor_pointer()
                .text_size(px(12.))
                .border_1()
                .border_color(if on { theme.accent } else { theme.separator })
                .when(on, |s| s.bg(theme.accent).text_color(gpui_kit::white()))
                .when(!on, |s| s.text_color(theme.label).hover(|s| s.bg(theme.hover)))
                .child(a.email.clone())
                .on_click(cx.listener(move |this, _, window, cx| this.select_account(i, window, cx)))
        }));
        let used = self.signature.read(cx).value().chars().count();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(heading(&theme, tr::SIGNATURE))
            .child(chooser)
            .child(
                div()
                    .h(px(150.))
                    .rounded(px(8.))
                    .bg(theme.field)
                    .border_1()
                    .border_color(theme.field_border)
                    .px(px(10.))
                    .py(px(8.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(theme.label)
                    .child(div().size_full().child(Textarea::new(&self.signature))),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(note(&theme, tr::SIGNATURE_NOTE))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(if used > MAX_SIGNATURE { theme.destructive } else { theme.tertiary_label })
                            .child(format!("{used}/{MAX_SIGNATURE}")),
                    ),
            )
            .child(self.render_save_row(window, cx))
            .child(div().h(px(8.)))
            .child(group(
                &theme,
                vec![row(
                    &theme,
                    tr::SEND_SHORTCUT,
                    None,
                    div().text_size(px(13.)).text_color(theme.secondary_label).child(key_label("cmd-shift-d")),
                )],
            ))
            .into_any_element()
    }

    fn render_encryption(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let on = prefs::get(cx).encrypt_by_default;
        let weak = cx.entity().downgrade();
        let switch = Switch::new("encrypt-default", on)
            .position(self.encrypt_anim.get(window))
            .disabled(self.gpg == Some(false))
            .on_toggle(move |next, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.encrypt_anim.set(if next { 1. } else { 0. }, Duration::from_millis(180));
                    cx.notify();
                });
                prefs::update(cx, |p| p.encrypt_by_default = next);
            })
            .render(cx);
        let keys: Vec<AnyElement> = self
            .keys
            .iter()
            .map(|k| {
                let (title, detail, badge) = match &k.key {
                    Some((user, fingerprint, verified)) => (
                        user.clone(),
                        fingerprint.clone(),
                        Some(if *verified { tr::KEY_VERIFIED } else { tr::KEY_UNVERIFIED }),
                    ),
                    None => (k.email.clone(), SharedString::from(tr::KEY_MISSING), None),
                };
                let found = k.key.is_some();
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .py(px(10.))
                    .child(icon(
                        if found { "icons/key-round.svg" } else { "icons/circle-alert.svg" },
                        px(16.),
                        if found { theme.accent } else { theme.secondary_label },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().truncate().text_size(px(13.)).text_color(theme.label).child(title))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .font_family(noir_ui::MONO_FAMILIES[0])
                                    .text_color(theme.secondary_label)
                                    .child(detail),
                            ),
                    )
                    .when_some(badge, |s, badge| {
                        s.child(
                            div()
                                .flex_none()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(theme.control)
                                .text_size(px(11.))
                                .text_color(theme.secondary_label)
                                .child(badge),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .when(self.gpg == Some(false), |s| {
                s.child(crate::mail_window::banner(&theme, "icons/circle-alert.svg", tr::KEYRING_UNAVAILABLE))
            })
            .child(group(&theme, vec![row(&theme, tr::ENCRYPT_BY_DEFAULT, Some(tr::ENCRYPT_BY_DEFAULT_NOTE), switch)]))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading(&theme, tr::YOUR_KEYS))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .when(self.keys_loading, |s| {
                                        s.child(spinner(px(12.), theme.secondary_label)).child(
                                            div().text_size(px(12.)).text_color(theme.secondary_label).child(tr::KEYS_CHECKING),
                                        )
                                    })
                                    .child(
                                        PushButton::new("check-keys", tr::CHECK_AGAIN)
                                            .disabled(self.keys_loading)
                                            .on_click(cx.listener(|this, _, _, cx| this.check_keys(cx)))
                                            .render(cx),
                                    ),
                            ),
                    )
                    .when(!keys.is_empty(), |s| s.child(group(&theme, keys)))
                    .child(note(&theme, tr::YOUR_KEYS_NOTE)),
            )
            .child(group(&theme, vec![row(&theme, tr::KEYRING, Some(tr::KEYRING_NOTE), div())]))
            .into_any_element()
    }

    fn render_shortcuts(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let list: [(&str, String); 20] = [
            (tr::KEY_NEW_MESSAGE, key_label("cmd-n")),
            (tr::KEY_REPLY, key_label("cmd-r")),
            (tr::KEY_REPLY_ALL, key_label("shift-cmd-r")),
            (tr::KEY_FORWARD, key_label("shift-cmd-f")),
            (tr::KEY_ARCHIVE, key_label("ctrl-cmd-a")),
            (tr::KEY_DELETE, format!("{} / {}", key_label("delete"), key_label("backspace"))),
            (tr::KEY_JUNK, key_label("shift-cmd-j")),
            (tr::KEY_READ, key_label("shift-cmd-u")),
            (tr::KEY_FLAG, key_label("shift-cmd-l")),
            (tr::KEY_GET_MAIL, key_label("shift-cmd-n")),
            (tr::KEY_FIND, key_label("alt-cmd-f")),
            (tr::KEY_SIDEBAR, key_label("ctrl-cmd-s")),
            (tr::KEY_MOVE, "↑ / ↓".into()),
            (tr::KEY_OPEN, key_label("cmd-o")),
            (tr::KEY_TEXT_SIZE, format!("{} / {} / {}", key_label("cmd-+"), key_label("cmd--"), key_label("cmd-0"))),
            (tr::KEY_SETTINGS, key_label("cmd-,")),
            (tr::KEY_PANES, "Ctrl+Tab / Ctrl+Shift+Tab".into()),
            (tr::KEY_SEND, key_label("cmd-shift-d")),
            (tr::KEY_UNDO_SEND, key_label("cmd-z")),
            (tr::KEY_CLOSE_WHERE, key_label("cmd-w")),
        ];
        let rows = list
            .into_iter()
            .map(|(what, keys)| {
                row(
                    &theme,
                    what,
                    None,
                    div()
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .bg(theme.control)
                        .text_size(px(12.))
                        .text_color(theme.label)
                        .child(keys),
                )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(note(&theme, tr::SHORTCUTS_NOTE))
            .child(group(&theme, rows))
            .into_any_element()
    }

    fn render_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let t = self.confirm_anim.get(window);
        let email = self.accounts.get(self.selected).map(|a| a.email.to_string()).unwrap_or_default();
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .child(div().absolute().inset_0().bg(theme.shadow.opacity(0.25 * t)))
            .child(
                div()
                    .id("remove-sheet")
                    .relative()
                    .mt(px(-20. + 64. * t))
                    .opacity(t)
                    .w(px(380.))
                    .h_auto()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(20.))
                    .rounded(px(14.))
                    .bg(theme.window)
                    .border_1()
                    .border_color(theme.separator)
                    .shadow_lg()
                    .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child(tr::remove_question(&email)))
                    .child(div().text_size(px(12.5)).line_height(px(18.)).text_color(theme.secondary_label).child(tr::REMOVE_EXPLAIN))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .items_center()
                            .gap(px(8.))
                            .pt(px(6.))
                            .when(self.removing, |s| s.child(spinner(px(14.), theme.secondary_label)))
                            .child(
                                PushButton::new("remove-cancel", tr::CANCEL)
                                    .disabled(self.removing)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_remove = false;
                                        cx.notify();
                                    }))
                                    .render(cx),
                            )
                            .child(
                                PushButton::new("remove-confirm", tr::REMOVE_ACCOUNT)
                                    .kind(ButtonKind::Destructive)
                                    .disabled(self.removing)
                                    .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx)))
                                    .render(cx),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn initials(account: &Account) -> SharedString {
    let source = if account.sender_name.trim().is_empty() { &account.email } else { &account.sender_name };
    source
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect::<String>()
        .into()
}

fn provider_title(provider: &str) -> &'static str {
    match provider {
        "imap" => "IMAP",
        "jmap" => "JMAP",
        "gmail" => "Gmail",
        "outlook" => "Outlook",
        "m365" => "Microsoft 365",
        "hey" => "HEY",
        _ => "—",
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let title = PANES.iter().find(|(p, ..)| *p == self.pane).map(|(.., t)| *t).unwrap_or(tr::SETTINGS);
        window.set_window_title(&format!("{} — {title}", tr::SETTINGS));
        let tab_width = 84.;
        let tab_at = self.tab_anim.get(window);
        let tabs = div()
            .relative()
            .flex()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(tab_at * tab_width))
                    .w(px(tab_width))
                    .rounded(px(8.))
                    .bg(theme.control),
            )
            .children(PANES.iter().enumerate().map(|(i, (pane, path, label))| {
                let on = *pane == self.pane;
                let pane = *pane;
                div()
                    .id(("settings-tab", i))
                    .relative()
                    .w(px(tab_width))
                    .py(px(6.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(!on, |s| s.hover(|s| s.bg(theme.hover)))
                    .child(icon(path, px(20.), if on { theme.accent } else { theme.secondary_label }))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .text_color(if on { theme.label } else { theme.secondary_label })
                            .child(*label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show(pane, cx)))
            }));
        // The first time a pane shows its own state is wanted.
        if self.pane == Pane::Accounts || self.pane == Pane::Composing {
            self.selected = self.selected.min(self.accounts.len().saturating_sub(1));
        }
        let body = match self.pane {
            Pane::General => self.render_general(window, cx),
            Pane::Accounts => self.render_accounts(window, cx),
            Pane::Reading => self.render_reading(window, cx),
            Pane::Composing => self.render_composing(window, cx),
            Pane::Encryption => self.render_encryption(window, cx),
            Pane::Shortcuts => self.render_shortcuts(cx),
        };
        let t = self.pane_anim.get(window);
        let content = div()
            .id("settings-window")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(|this, _: &NextPane, _, cx| this.step_pane(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousPane, _, cx| this.step_pane(-1, cx)))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(
                drag_region(
                    div()
                        .id("settings-toolbar")
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .pt(px(10.))
                        .pb(px(8.))
                        .border_b_1()
                        .border_color(theme.separator),
                )
                .child(
                    div()
                        .w_full()
                        .relative()
                        .h(px(20.))
                        .flex()
                        .justify_center()
                        .child(div().absolute().left(px(14.)).top(px(-2.)).child(traffic_lights(window.is_window_active(), cx)))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title)),
                )
                .child(tabs),
            )
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(theme.window)
                    .child(
                        div()
                            .px(px(28.))
                            .py(px(22.))
                            .relative()
                            .top(px(6. * (1. - t)))
                            .opacity(t)
                            .child(body),
                    ),
            )
            .when(self.confirm_remove, |s| s.child(self.render_confirm(window, cx)));
        WindowFrame::new(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_safe_line() {
        assert_eq!(clean_line("  Ada\r\nBcc: x@y \t Lovelace "), "Ada Bcc: x@y Lovelace");
        assert_eq!(clean_line(&"a".repeat(300)).len(), 200);
    }

    #[test]
    fn fingerprints_read_in_groups() {
        assert_eq!(grouped_fingerprint("0123456789abcdef01234567"), "0123 4567 89AB CDEF 0123 4567");
        assert_eq!(grouped_fingerprint("<b>12</b>"), "B12B", "only hex digits");
    }

    #[test]
    fn keys_and_servers_come_from_untrusted_json_safely() {
        let keys = own_keys(&json!({"available": true, "keys": [
            {"email": "a@x.org", "found": true, "userId": "Ada\n<a@x.org>", "fingerprint": "ABCD", "verified": false},
            {"email": "b@x.org", "found": false},
            {"email": 3},
        ]}));
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0].key.as_ref().map(|k| k.0.to_string()), Some("Ada <a@x.org>".into()));
        assert!(keys[1].key.is_none());
        let servers = servers_of(&json!({"accounts": [
            {"id": "imap:a@x.org", "imap": {"imapHost": "imap.x.org", "imapPort": 993, "smtpHost": "smtp.x.org\n", "smtpPort": 465}},
            {"id": "imap:b@x.org"},
            {"noid": true},
        ]}));
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].1.as_ref(), "imap.x.org:993");
        assert_eq!(servers[0].2.as_ref(), "smtp.x.org:465");
        assert_eq!(servers[1].1.as_ref(), "—");
    }

    #[test]
    fn shortcuts_read_the_usual_way() {
        if !cfg!(target_os = "macos") {
            assert_eq!(key_label("shift-cmd-r"), "Ctrl+Shift+R");
            assert_eq!(key_label("ctrl-cmd-a"), "Ctrl+Alt+A");
            assert_eq!(key_label("cmd--"), "Ctrl+-");
            assert_eq!(key_label("cmd-,"), "Ctrl+,");
            assert_eq!(key_label("delete"), "Delete");
        }
    }

    #[test]
    fn sign_ins_are_forgotten_under_their_own_kind() {
        assert_eq!(credential_kind("imap"), "imap-password");
        assert_eq!(credential_kind("jmap"), "jmap-secret");
        assert_eq!(credential_kind("gmail"), "google-refresh-token");
    }
}
