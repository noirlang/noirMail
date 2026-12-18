//! The compose window: Mail's separate New Message window with To, Cc,
//! Subject and From rows over a plain-text body. Sending goes through the
//! backend's durable outbox (`mail.send` with `execute: true`), only when the
//! user presses Send.

use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, actions,
    base::input::{InputState, Textarea, TextareaState},
    div, prelude::FluentBuilder, px, size,
};
use noir_ui::{FieldStyle, TextField, Theme, ToolButton, WindowFrame, drag_region, spinner, traffic_lights};
use serde_json::json;

use crate::backend::Backend;
use crate::model::Account;
use crate::tr;

actions!(compose, [Send, CloseCompose]);

pub fn bind_keys(cx: &mut App) {
    let send: &'static str = if cfg!(target_os = "macos") { "cmd-shift-d" } else { "ctrl-shift-d" };
    let close: &'static str = if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" };
    cx.bind_keys([
        KeyBinding::new(send, Send, Some("Compose")),
        KeyBinding::new(close, CloseCompose, Some("Compose")),
    ]);
}

/// What a new message starts with.
#[derive(Clone, Default)]
pub struct Draft {
    pub account: Option<SharedString>,
    pub to: String,
    pub cc: String,
    /// Blind copies: delivered, never shown to the other recipients.
    pub bcc: String,
    pub subject: String,
    pub body: String,
    /// The body already ends with its signature (a send the user took back).
    pub signed: bool,
    /// The encryption the user chose, when there was a choice.
    pub encrypt: Option<bool>,
}

pub struct ComposeWindow {
    focus: FocusHandle,
    accounts: Vec<Account>,
    account: usize,
    to: Entity<InputState>,
    cc: Entity<InputState>,
    bcc: Entity<InputState>,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    sending: bool,
    error: Option<SharedString>,
    pgp: Pgp,
    /// Motion: the window's entrance, its exit after a send, the lock's
    /// state and the security note's entrance.
    enter: noir_ui::Tween,
    leaving: Option<noir_ui::Tween>,
    lock_anim: noir_ui::Tween,
    note_anim: noir_ui::Tween,
    note_kind: u8,
    _subscriptions: Vec<gpui_kit::Subscription>,
}

/// What the keyring says about the current recipients.
#[derive(Default)]
struct Pgp {
    /// GnuPG answered at all.
    available: bool,
    checking: bool,
    /// Address → (found, verified).
    keys: Vec<(String, bool, bool)>,
    /// The user's choice; `None` until they make one (then `default_on`
    /// decides, whenever every recipient has a key).
    choice: Option<bool>,
    /// Settings' "encrypt by default".
    default_on: bool,
    lookup: Option<gpui_kit::Task<()>>,
}

impl Pgp {
    fn all_found(&self) -> bool {
        !self.keys.is_empty() && self.keys.iter().all(|(_, found, _)| *found)
    }

    fn encrypt(&self) -> bool {
        self.all_found() && self.choice.unwrap_or(self.default_on)
    }
}

/// A new message's text with the account's signature after the caret
/// line and before any quoted message ("-- " is the usual delimiter, so
/// replies can leave it out).
fn with_signature(body: &str, signature: &str) -> String {
    if signature.trim().is_empty() {
        return body.to_owned();
    }
    format!("\n\n-- \n{signature}{body}")
}

/// The address in "Name <address>" or a bare address.
fn email_of(value: &str) -> String {
    let value = value.trim();
    match (value.rfind('<'), value.rfind('>')) {
        (Some(start), Some(end)) if start < end => value[start + 1..end].trim().to_owned(),
        _ => value.to_owned(),
    }
}

pub fn open(accounts: Vec<Account>, draft: Draft, cx: &mut App) {
    if accounts.is_empty() {
        return;
    }
    let bounds = Bounds::centered(None, size(px(680.), px(560.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(tr::NEW_MESSAGE.into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui_kit::point(px(16.), px(14.))),
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(420.), px(300.))),
        app_id: Some("tr.noirlang.noirmail".into()),
        // Parented to the mail window, so tiling compositors float it the
        // way Mail's compose window floats over the viewer.
        kind: gpui_kit::WindowKind::Floating,
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| ComposeWindow::new(accounts, draft, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = opening.await {
            log::warn!("compose window: {error:#}");
        }
    })
    .detach();
}

impl ComposeWindow {
    fn new(accounts: Vec<Account>, draft: Draft, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let account = draft
            .account
            .as_ref()
            .and_then(|id| accounts.iter().position(|a| &a.id == id))
            .unwrap_or(0);
        let line = |value: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let to = line(draft.to.clone(), window, cx);
        let cc = line(draft.cc, window, cx);
        let bcc = line(draft.bcc, window, cx);
        let subject = line(draft.subject, window, cx);
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(true)
                .default_value(if draft.signed {
                    draft.body.clone()
                } else {
                    with_signature(&draft.body, &accounts[account].signature)
                })
        });
        // The caret starts where Mail puts it: To when empty, else the body.
        if draft.to.is_empty() {
            to.update(cx, |s, cx| s.focus(window, cx));
        } else {
            body.update(cx, |s, cx| s.focus(window, cx));
        }
        let mut subscriptions = Vec::new();
        for field in [&to, &cc, &bcc] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, event: &gpui_kit::base::input::InputEvent, _, cx| {
                    if matches!(event, gpui_kit::base::input::InputEvent::Change) {
                        this.check_keys(cx);
                    }
                },
            ));
        }
        let mut this = Self {
            focus: cx.focus_handle(),
            accounts,
            account,
            to,
            cc,
            bcc,
            subject,
            body,
            sending: false,
            error: None,
            pgp: Pgp { default_on: crate::prefs::get(cx).encrypt_by_default, choice: draft.encrypt, ..Pgp::default() },
            enter: noir_ui::Tween::play(noir_ui::motion::PANEL),
            leaving: None,
            lock_anim: noir_ui::Tween::new(0.),
            note_anim: noir_ui::Tween::new(1.),
            note_kind: 0,
            _subscriptions: subscriptions,
        };
        this.check_keys(cx);
        this
    }

    /// Looks the recipients up in the user's keyring a moment after typing
    /// stops, as GPG Mail does.
    fn check_keys(&mut self, cx: &mut Context<Self>) {
        let mut emails: Vec<String> = Vec::new();
        let every = [&self.to, &self.cc, &self.bcc].into_iter().flat_map(|field| Self::addresses(field, cx));
        for value in every.collect::<Vec<_>>() {
            let email = email_of(&value);
            if email.contains('@') && !emails.iter().any(|e| e.eq_ignore_ascii_case(&email)) {
                emails.push(email);
            }
        }
        if emails.is_empty() {
            self.pgp.keys.clear();
            self.pgp.checking = false;
            self.pgp.lookup = None;
            cx.notify();
            return;
        }
        self.pgp.checking = true;
        let backend = Backend::global(cx);
        self.pgp.lookup = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(350)).await;
            let result = backend.request("pgp.lookup", json!({"emails": emails})).await;
            let _ = this.update(cx, |this, cx| {
                this.pgp.checking = false;
                match result {
                    Ok(value) if value["available"] == true => {
                        this.pgp.available = true;
                        this.pgp.keys = value["keys"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|k| {
                                (
                                    k["email"].as_str().unwrap_or("").to_owned(),
                                    k["found"] == true,
                                    k["verified"] == true,
                                )
                            })
                            .collect();
                    }
                    _ => {
                        this.pgp.available = false;
                        this.pgp.keys.clear();
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// What the security note says now: 0 nothing, 1 encrypting,
    /// 2 keys missing for some, 3 sending in the clear by choice.
    fn note_kind(&self) -> u8 {
        let pgp = &self.pgp;
        if !pgp.available || pgp.keys.is_empty() {
            0
        } else if pgp.all_found() {
            if pgp.encrypt() { 1 } else { 3 }
        } else if pgp.keys.iter().any(|(_, found, _)| *found) {
            2
        } else {
            0
        }
    }

    /// Mail's lock beside the subject: closed and tinted when the message
    /// will be encrypted, open otherwise; it only toggles when every
    /// recipient has a key.
    fn render_lock(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let pgp = &self.pgp;
        if pgp.checking && pgp.keys.is_empty() {
            return spinner(px(12.), theme.tertiary_label).into_any_element();
        }
        if !pgp.available || pgp.keys.is_empty() {
            return div().into_any_element();
        }
        let can = pgp.all_found();
        let on = pgp.encrypt();
        let t = self.lock_anim.get(window);
        let tip: SharedString = if !can {
            tr::PGP_LOCK_MISSING.into()
        } else if on {
            tr::PGP_LOCK_ON.into()
        } else {
            tr::PGP_LOCK_OFF.into()
        };
        let color = if on { theme.accent } else if can { theme.secondary_label } else { theme.tertiary_label };
        div()
            .id("pgp-lock")
            .flex_none()
            .h(px(22.))
            .px(px(7.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(11.))
            .bg(theme.accent.opacity(0.14 * t))
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .tooltip(noir_ui::Tooltip::text(tip))
            .when(can, |s| {
                s.cursor_pointer()
                    .hover(|s| s.bg(theme.control_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let on = !this.pgp.encrypt();
                        this.pgp.choice = Some(on);
                        cx.notify();
                    }))
            })
            .child(noir_ui::icon(
                if on { "icons/lock.svg" } else { "icons/lock-open.svg" },
                px(13.),
                color,
            ))
            .when(can, |s| s.child(if on { tr::PGP_ON } else { tr::PGP_OFF }))
            .into_any_element()
    }

    /// One quiet line under the header, only when there is something to
    /// know: encrypting, or why it cannot.
    fn render_note(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = Theme::get(cx).clone();
        let pgp = &self.pgp;
        let (icon, color, text): (&'static str, _, String) = match self.note_kind {
            1 => {
                let unverified = pgp.keys.iter().any(|(_, _, verified)| !verified);
                (
                    "icons/lock.svg",
                    theme.accent,
                    if unverified { tr::PGP_NOTE_ON_UNVERIFIED.into() } else { tr::PGP_NOTE_ON.into() },
                )
            }
            2 => {
                let missing: Vec<&str> = pgp
                    .keys
                    .iter()
                    .filter(|(_, found, _)| !found)
                    .map(|(email, _, _)| email.as_str())
                    .collect();
                ("icons/lock-open.svg", theme.secondary_label, tr::pgp_missing(&missing.join(", ")))
            }
            3 => ("icons/lock-open.svg", theme.secondary_label, tr::PGP_NOTE_OFF.into()),
            _ => return None,
        };
        let t = self.note_anim.get(window);
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(16.))
                .py(px(5.))
                .border_b_1()
                .border_color(theme.separator)
                .text_size(px(11.5))
                .text_color(color)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .relative()
                        .top(px(-4. * (1. - t)))
                        .opacity(t)
                        .child(noir_ui::icon(icon, px(12.), color))
                        .child(text),
                )
                .into_any_element(),
        )
    }

    fn addresses(state: &Entity<InputState>, cx: &App) -> Vec<String> {
        state
            .read(cx)
            .value()
            .split([',', ';'])
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn send(&mut self, _: &Send, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let to = Self::addresses(&self.to, cx);
        let cc = Self::addresses(&self.cc, cx);
        let bcc = Self::addresses(&self.bcc, cx);
        if to.is_empty() && cc.is_empty() && bcc.is_empty() {
            self.error = Some(tr::NEEDS_RECIPIENT.into());
            cx.notify();
            return;
        }
        let account = self.accounts[self.account].clone();
        let subject = self.subject.read(cx).value().to_string();
        let body = self.body.read(cx).value().to_string();
        // The keys must be current: a send never trusts a stale lookup.
        if self.pgp.checking {
            return;
        }
        let encrypt = self.pgp.encrypt();
        let restore = Draft {
            account: Some(account.id.clone()),
            to: self.to.read(cx).value().to_string(),
            cc: self.cc.read(cx).value().to_string(),
            bcc: self.bcc.read(cx).value().to_string(),
            subject: subject.clone(),
            body: body.clone(),
            signed: true,
            encrypt: self.pgp.choice,
        };
        let accounts = self.accounts.clone();
        self.sending = true;
        self.error = None;
        cx.notify();
        let backend = Backend::global(cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let result = backend
                .request(
                    "mail.send",
                    json!({"account": account.id, "to": to, "cc": cc, "bcc": bcc,
                           "subject": subject, "body": body, "attachments": [], "execute": true,
                           "encrypt": encrypt}),
                )
                .await;
            let queued = match &result {
                Ok(value) => crate::outgoing::Queued::parse(value).ok_or_else(|| "outbox_storage_invalid".to_owned()),
                Err(error) => Err(error.0.clone()),
            };
            match queued {
                Ok(queued) => {
                    // The send waits in the outbox; the mail window counts it
                    // down and can take it back.
                    cx.update(|cx| crate::outgoing::track(queued, accounts, restore, cx));
                    // The message lifts away, then the window goes.
                    let _ = this.update(cx, |this, cx| {
                        this.leaving = Some(noir_ui::Tween::play(noir_ui::motion::PANEL));
                        cx.notify();
                    });
                    cx.background_executor().timer(noir_ui::motion::PANEL).await;
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.sending = false;
                        this.error = Some(tr::send_failed(&error).into());
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn close(&mut self, _: &CloseCompose, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn header_row(
        label: &'static str,
        field: impl IntoElement,
        theme: &Theme,
    ) -> gpui_kit::Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(16.))
            .min_h(px(32.))
            .border_b_1()
            .border_color(theme.separator)
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(theme.secondary_label)
                    .child(label),
            )
            .child(div().flex_1().min_w_0().child(field))
    }
}

impl Focusable for ComposeWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ComposeWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let subject = self.subject.read(cx).value();
        let title: SharedString = if subject.trim().is_empty() {
            tr::NEW_MESSAGE.into()
        } else {
            subject.clone()
        };
        window.set_window_title(&title);
        let account = &self.accounts[self.account];
        let from: SharedString = account.sender_line();
        let multiple = self.accounts.len() > 1;
        let active = window.is_window_active();
        // Motion state follows what the keyring said.
        let kind = self.note_kind();
        if kind != self.note_kind {
            self.note_kind = kind;
            self.note_anim = noir_ui::Tween::play(noir_ui::motion::POPOVER);
        }
        self.lock_anim.set(if self.pgp.encrypt() { 1. } else { 0. }, noir_ui::motion::POPOVER);
        let enter = self.enter.get(window);
        let leave = self.leaving.as_ref().map_or(0., |t| t.get(window));
        let lock = self.render_lock(window, cx);
        let note = self.render_note(window, cx);
        let content = div()
            .id("compose")
            .key_context("Compose")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::send))
            .on_action(cx.listener(Self::close))
            .size_full()
            .relative()
            .top(px(10. * (1. - enter) - 40. * leave))
            .opacity(enter * (1. - leave))
            .flex()
            .flex_col()
            .child(
                drag_region(
                    div()
                        .id("compose-toolbar")
                        .h(px(44.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .px(px(14.))
                        .border_b_1()
                        .border_color(theme.separator),
                )
                .child(traffic_lights(active, cx))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .when(self.sending, |s| s.child(spinner(px(14.), theme.secondary_label)))
                .child(
                    ToolButton::new("send", "icons/send.svg")
                        .tooltip(if self.pgp.encrypt() { tr::PGP_SEND_ENCRYPTED } else { tr::SEND })
                        .active(true)
                        .disabled(self.sending || self.pgp.checking)
                        .on_click(cx.listener(|this, _, window, cx| this.send(&Send, window, cx)))
                        .render(cx),
                ),
            )
            .child(Self::header_row(tr::TO, TextField::new(&self.to).style(FieldStyle::Plain), &theme))
            .child(Self::header_row(tr::CC, TextField::new(&self.cc).style(FieldStyle::Plain), &theme))
            .child(Self::header_row(tr::BCC, TextField::new(&self.bcc).style(FieldStyle::Plain), &theme))
            .child(
                Self::header_row(
                    tr::SUBJECT,
                    TextField::new(&self.subject).style(FieldStyle::Plain),
                    &theme,
                )
                .pr(px(10.))
                .child(lock),
            )
            .child(Self::header_row(
                tr::FROM,
                div()
                    .id("from")
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(13.))
                    .when(multiple, |s| s.cursor_pointer())
                    .child(from)
                    .when(multiple, |s| {
                        s.child(noir_ui::icon("icons/chevrons-up-down.svg", px(12.), theme.secondary_label))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.account = (this.account + 1) % this.accounts.len();
                                cx.notify();
                            }))
                    }),
                &theme,
            ))
            .children(note)
            .when_some(self.error.clone(), |s, error| {
                s.child(
                    div()
                        .px(px(16.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .text_color(theme.destructive)
                        .child(error),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(16.))
                    .py(px(12.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .bg(theme.content)
                    .child(div().size_full().child(Textarea::new(&self.body))),
            );
        WindowFrame::new(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_inside_a_display_name() {
        assert_eq!(email_of("Ada Lovelace <ada@example.org>"), "ada@example.org");
        assert_eq!(email_of("  ada@example.org "), "ada@example.org");
        assert_eq!(email_of("\"Smith, J\" <j@example.org>"), "j@example.org");
        assert_eq!(email_of("broken <"), "broken <");
    }

    fn pgp(keys: &[(&str, bool)], choice: Option<bool>) -> Pgp {
        Pgp {
            available: true,
            keys: keys.iter().map(|(e, f)| (e.to_string(), *f, true)).collect(),
            choice,
            default_on: true,
            ..Default::default()
        }
    }

    #[test]
    fn encrypt_only_when_every_recipient_has_a_key_and_the_user_agrees() {
        assert!(pgp(&[("a@x.org", true), ("b@x.org", true)], None).encrypt(), "on by default");
        assert!(!pgp(&[("a@x.org", true), ("b@x.org", true)], Some(false)).encrypt(), "the user said no");
        assert!(!pgp(&[("a@x.org", true), ("b@x.org", false)], None).encrypt(), "one key missing");
        assert!(!pgp(&[("a@x.org", true), ("b@x.org", false)], Some(true)).encrypt(), "a choice cannot force it");
        assert!(!pgp(&[], Some(true)).encrypt(), "no recipients");
        let off = Pgp { default_on: false, ..pgp(&[("a@x.org", true)], None) };
        assert!(!off.encrypt(), "Settings turned the default off");
        assert!(Pgp { choice: Some(true), ..off }.encrypt(), "the user can still turn it on");
    }

    #[test]
    fn the_signature_goes_above_the_quote() {
        assert_eq!(with_signature("", "Ada"), "\n\n-- \nAda");
        assert_eq!(with_signature("\n\nOn Monday Bob wrote:\n> hi\n", "Ada"), "\n\n-- \nAda\n\nOn Monday Bob wrote:\n> hi\n");
        assert_eq!(with_signature("text", "  "), "text", "no signature, no delimiter");
    }
}
