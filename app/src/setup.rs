//! Adding a mail account, the way Mail's "Choose a Mail account provider"
//! sheet does: a provider list, then name / address / password, then the
//! server settings when they cannot be found for the address.
//!
//! Accounts are written to noirMail's own registry (`accounts.save`); the
//! password goes only to the system keyring (`credentials.put`) after the
//! server accepted it (`imap.folders`). It never reaches argv, logs or files.

use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, base::input::InputState, div, prelude::FluentBuilder, px,
};
use noir_ui::{ButtonKind, PushButton, TextField, Theme, icon, spinner};
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::tr;

pub enum SetupEvent {
    Added(SharedString),
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    ICloud,
    Exchange,
    Google,
    Yahoo,
    Aol,
    Other,
}

impl Provider {
    const ALL: [Provider; 6] = [
        Provider::ICloud,
        Provider::Exchange,
        Provider::Google,
        Provider::Yahoo,
        Provider::Aol,
        Provider::Other,
    ];

    fn title(self) -> &'static str {
        match self {
            Provider::ICloud => "iCloud",
            Provider::Exchange => "Microsoft Exchange",
            Provider::Google => "Google",
            Provider::Yahoo => "Yahoo!",
            Provider::Aol => "Aol.",
            Provider::Other => tr::OTHER_ACCOUNT,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Provider::ICloud => "icons/cloud.svg",
            Provider::Exchange => "icons/building-2.svg",
            Provider::Google => "icons/at-sign.svg",
            Provider::Yahoo => "icons/mail.svg",
            Provider::Aol => "icons/mail.svg",
            Provider::Other => "icons/mail-plus.svg",
        }
    }

    /// Providers whose own sign-in is OAuth in a browser; until that lands
    /// here they are added with an app password over IMAP.
    fn oauth_only(self) -> bool {
        matches!(self, Provider::Google | Provider::Exchange)
    }
}

/// Known server settings, by address domain.
struct Preset {
    name: &'static str,
    domains: &'static [&'static str],
    imap: (&'static str, u16),
    smtp: (&'static str, u16),
}

const PRESETS: &[Preset] = &[
    Preset { name: "Gmail", domains: &["gmail.com", "googlemail.com"], imap: ("imap.gmail.com", 993), smtp: ("smtp.gmail.com", 465) },
    Preset { name: "iCloud", domains: &["icloud.com", "me.com", "mac.com"], imap: ("imap.mail.me.com", 993), smtp: ("smtp.mail.me.com", 587) },
    Preset { name: "Outlook", domains: &["outlook.com", "hotmail.com", "live.com", "msn.com"], imap: ("outlook.office365.com", 993), smtp: ("smtp-mail.outlook.com", 587) },
    Preset { name: "Yahoo!", domains: &["yahoo.com", "ymail.com", "rocketmail.com", "yahoo.com.tr"], imap: ("imap.mail.yahoo.com", 993), smtp: ("smtp.mail.yahoo.com", 465) },
    Preset { name: "Aol.", domains: &["aol.com", "aim.com"], imap: ("imap.aol.com", 993), smtp: ("smtp.aol.com", 465) },
    Preset { name: "Fastmail", domains: &["fastmail.com", "fastmail.fm", "messagingengine.com"], imap: ("imap.fastmail.com", 993), smtp: ("smtp.fastmail.com", 465) },
    Preset { name: "Yandex", domains: &["yandex.com", "yandex.com.tr", "yandex.ru", "ya.ru"], imap: ("imap.yandex.com", 993), smtp: ("smtp.yandex.com", 465) },
    Preset { name: "Zoho", domains: &["zoho.com", "zohomail.com"], imap: ("imap.zoho.com", 993), smtp: ("smtp.zoho.com", 465) },
    Preset { name: "GMX", domains: &["gmx.com", "gmx.net", "gmx.de"], imap: ("imap.gmx.com", 993), smtp: ("mail.gmx.com", 587) },
    Preset { name: "Proton", domains: &["proton.me", "protonmail.com", "pm.me"], imap: ("127.0.0.1", 1143), smtp: ("127.0.0.1", 1025) },
];

fn preset_for(email: &str) -> Option<&'static Preset> {
    let domain = email.rsplit_once('@')?.1.to_ascii_lowercase();
    PRESETS.iter().find(|p| p.domains.contains(&domain.as_str()))
}

fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.len() <= 254
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Providers,
    Credentials,
    Servers,
}

pub struct AccountSetup {
    step: Step,
    provider: Provider,
    /// The first launch shows the setup as the whole window, with no Cancel.
    first_run: bool,
    name: Entity<InputState>,
    email: Entity<InputState>,
    password: Entity<InputState>,
    username: Entity<InputState>,
    imap_host: Entity<InputState>,
    smtp_host: Entity<InputState>,
    busy: Option<&'static str>,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SetupEvent> for AccountSetup {}

impl AccountSetup {
    pub fn new(first_run: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let name = field(tr::NAME_PLACEHOLDER, window, cx);
        let email = field(tr::EMAIL_PLACEHOLDER, window, cx);
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr::PASSWORD_PLACEHOLDER)
                .masked(true)
        });
        let username = field(tr::AUTO, window, cx);
        let imap_host = field("imap.ornek.com", window, cx);
        let smtp_host = field("smtp.ornek.com", window, cx);
        Self {
            step: Step::Providers,
            provider: Provider::Other,
            first_run,
            name,
            email,
            password,
            username,
            imap_host,
            smtp_host,
            busy: None,
            error: None,
            _subscriptions: Vec::new(),
        }
    }

    fn choose(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        self.provider = provider;
        self.step = Step::Credentials;
        self.error = provider.oauth_only().then(|| tr::OAUTH_SOON.into());
        self.name.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn back(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.step = match self.step {
            Step::Servers => Step::Credentials,
            _ => Step::Providers,
        };
        self.error = None;
        cx.notify();
    }

    fn value(state: &Entity<InputState>, cx: &App) -> String {
        state.read(cx).value().trim().to_owned()
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let email = Self::value(&self.email, cx).to_lowercase();
        let password = self.password.read(cx).value().to_string();
        if !valid_email(&email) {
            self.error = Some(tr::INVALID_EMAIL.into());
            cx.notify();
            return;
        }
        if password.is_empty() {
            self.error = Some(tr::NEEDS_PASSWORD.into());
            cx.notify();
            return;
        }
        // Servers: the preset for the address, or the user's own on the
        // server step.
        let (imap, smtp) = if self.step == Step::Servers {
            let imap = Self::value(&self.imap_host, cx);
            let smtp = Self::value(&self.smtp_host, cx);
            if imap.is_empty() || smtp.is_empty() {
                self.error = Some(tr::NEEDS_SERVERS.into());
                cx.notify();
                return;
            }
            match (split_host(&imap, 993), split_host(&smtp, 587)) {
                (Some(imap), Some(smtp)) => (imap, smtp),
                _ => {
                    self.error = Some(tr::INVALID_SERVER.into());
                    cx.notify();
                    return;
                }
            }
        } else if let Some(preset) = preset_for(&email) {
            (
                (preset.imap.0.to_owned(), preset.imap.1),
                (preset.smtp.0.to_owned(), preset.smtp.1),
            )
        } else {
            // Unknown domain: propose the usual names and ask.
            let domain = email.rsplit_once('@').map(|(_, d)| d).unwrap_or("");
            self.imap_host
                .update(cx, |s, cx| s.set_value(format!("imap.{domain}"), window, cx));
            self.smtp_host
                .update(cx, |s, cx| s.set_value(format!("smtp.{domain}"), window, cx));
            self.step = Step::Servers;
            self.error = None;
            cx.notify();
            return;
        };
        let username = {
            let u = Self::value(&self.username, cx);
            if u.is_empty() { email.clone() } else { u }
        };
        let name = Self::value(&self.name, cx);
        let label = preset_for(&email)
            .map(|p| p.name.to_owned())
            .unwrap_or_else(|| email.rsplit_once('@').map(|(_, d)| d.to_owned()).unwrap_or_default());
        let settings = json!({
            "imapHost": imap.0, "imapPort": imap.1,
            "smtpHost": smtp.0, "smtpPort": smtp.1,
            "username": username, "aliases": [], "insecure": false, "send": "", "tenant": "",
        });
        let account_id = format!("imap:{email}");
        self.busy = Some(tr::VERIFYING);
        self.error = None;
        cx.notify();
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let result = add_imap_account(&backend, &account_id, &email, &label, &name, settings, &username, password, |stage| {
                let _ = this.update(cx, |this, cx| {
                    this.busy = Some(stage);
                    cx.notify();
                });
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(()) => cx.emit(SetupEvent::Added(account_id.into())),
                    Err(message) => this.error = Some(message.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_providers(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w(px(380.))
            .children(Provider::ALL.iter().map(|&provider| {
                div()
                    .id(provider.title())
                    .h(px(44.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(10.))
                    .bg(theme.control)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.control_hover))
                    .active(|s| s.bg(theme.control_pressed))
                    .child(icon(provider.icon(), px(20.), theme.accent))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(provider.title()),
                    )
                    .child(icon("icons/chevron-right.svg", px(14.), theme.tertiary_label))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(provider, window, cx)))
            }))
            .into_any_element()
    }

    fn row(label: &'static str, field: impl IntoElement, theme: &Theme) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .w(px(150.))
                    .flex_none()
                    .text_align(gpui_kit::TextAlign::Right)
                    .text_size(px(13.))
                    .text_color(theme.label)
                    .child(label),
            )
            .child(div().flex_1().child(field))
    }

    fn render_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let servers = self.step == Step::Servers;
        let disabled = self.busy.is_some();
        div()
            .w(px(460.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.secondary_label)
                    .mb(px(6.))
                    .child(tr::ADD_ACCOUNT_BODY),
            )
            .child(Self::row(tr::NAME, TextField::new(&self.name), &theme))
            .child(Self::row(tr::EMAIL, TextField::new(&self.email), &theme))
            .child(Self::row(tr::PASSWORD, TextField::new(&self.password), &theme))
            .when(servers, |form| {
                form.child(div().h(px(6.)))
                    .child(Self::row(tr::USERNAME, TextField::new(&self.username), &theme))
                    .child(Self::row(tr::INCOMING_SERVER, TextField::new(&self.imap_host), &theme))
                    .child(Self::row(tr::OUTGOING_SERVER, TextField::new(&self.smtp_host), &theme))
            })
            .child(
                div()
                    .min_h(px(36.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(160.))
                    .when_some(self.busy, |s, busy| {
                        s.child(spinner(px(14.), theme.secondary_label)).child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.secondary_label)
                                .child(busy),
                        )
                    })
                    .when_some(self.error.clone().filter(|_| self.busy.is_none()), |s, error| {
                        s.child(
                            div()
                                .text_size(px(12.))
                                .text_color(if self.provider.oauth_only() && error.as_ref() == tr::OAUTH_SOON {
                                    theme.secondary_label
                                } else {
                                    theme.destructive
                                })
                                .child(error),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(
                        PushButton::new("back", tr::BACK)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
                            .render(cx),
                    )
                    .child(
                        PushButton::new("sign-in", tr::SIGN_IN)
                            .kind(ButtonKind::Default)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                            .render(cx),
                    ),
            )
            .into_any_element()
    }
}

/// A server as the user types it: `host` or `host:port`. The host is a
/// name or an address, never a URL, user or path: the password is sent
/// there. `None` when it is not one (core refuses the same bytes; this says
/// so before asking it).
fn split_host(value: &str, default_port: u16) -> Option<(String, u16)> {
    let value = value.trim();
    // `[v6]` or `[v6]:port`.
    if let Some(rest) = value.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(port) => port.parse::<u16>().ok().filter(|p| *p > 0)?,
            None if after.is_empty() => default_port,
            None => return None,
        };
        return host.parse::<std::net::Ipv6Addr>().is_ok().then(|| (host.to_ascii_lowercase(), port));
    }
    let (host, port) = match value.rsplit_once(':') {
        // A bare IPv6 address has colons and no port.
        Some((host, port)) if !host.contains(':') => (host, Some(port)),
        _ => (value, None),
    };
    let port = match port {
        Some(port) => port.parse::<u16>().ok().filter(|p| *p > 0)?,
        None => default_port,
    };
    let host = host.to_ascii_lowercase();
    valid_host(&host).then_some((host, port))
}

fn valid_host(host: &str) -> bool {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Verifies the server accepts the password, stores it in the keyring, then
/// adds the account to noirMail's registry.
#[allow(clippy::too_many_arguments)]
async fn add_imap_account(
    backend: &Backend,
    account_id: &str,
    email: &str,
    label: &str,
    name: &str,
    settings: Value,
    username: &str,
    password: String,
    mut stage: impl FnMut(&'static str),
) -> Result<(), String> {
    // 1. The server accepts these credentials.
    let credential = format!("{username}:{password}");
    backend
        .request(
            "imap.folders",
            json!({"refresh": true, "requestToken": format!("setup:{account_id}"),
                   "settings": settings, "credential": credential, "oauth": false}),
        )
        .await
        .map_err(|e| tr::verify_failed(&e.0))?;
    drop(credential);

    // 2. The password goes to the system keyring.
    stage(tr::SAVING);
    let stored = backend
        .request(
            "credentials.put",
            json!({"kind": "imap-password", "accountId": account_id, "secret": password}),
        )
        .await
        .map_err(|_| tr::KEYRING_FAILED.to_owned())?;
    if stored["stored"] != true {
        return Err(tr::KEYRING_FAILED.into());
    }

    // 3. The account joins the registry (replacing an earlier entry for the
    //    same address).
    let current = backend
        .request("accounts.read", json!({}))
        .await
        .map_err(|_| tr::SAVE_FAILED.to_owned())?;
    let revision = current["revision"].as_str().unwrap_or("").to_owned();
    let mut registry = current["registry"].clone();
    if !registry.is_object() || registry["version"] != 1 {
        registry = json!({"version": 1, "activeId": "", "accounts": []});
    }
    let entry = json!({
        "id": account_id, "provider": "imap", "email": email, "label": label,
        "imap": settings, "pending": false, "signature": "", "signatureHtml": "",
        "monitored": [], "senderName": name,
    });
    let accounts = registry["accounts"].as_array_mut().ok_or(tr::SAVE_FAILED)?;
    accounts.retain(|a| a["id"] != account_id && a["email"] != email);
    accounts.push(entry);
    if registry["activeId"].as_str().is_none_or(str::is_empty) {
        registry["activeId"] = json!(account_id);
    }
    backend
        .request(
            "accounts.save",
            json!({"registry": registry, "revision": revision, "allowDrop": false, "releasedIds": []}),
        )
        .await
        .map_err(|e| format!("{} ({})", tr::SAVE_FAILED, e.0))?;
    Ok(())
}

impl Render for AccountSetup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let (title, body): (SharedString, AnyElement) = match self.step {
            Step::Providers => (
                if self.first_run { tr::WELCOME_TITLE } else { tr::CHOOSE_PROVIDER }.into(),
                self.render_providers(cx),
            ),
            Step::Credentials | Step::Servers => (
                format!("{} — {}", tr::ADD_MAIL_ACCOUNT, self.provider.title()).into(),
                self.render_form(cx),
            ),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.))
            .p(px(28.))
            .child(
                div()
                    .flex_none()
                    .size(px(72.))
                    .rounded(px(18.))
                    .bg(theme.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .shadow_md()
                    .child(icon("icons/mail.svg", px(40.), theme.on_accent)),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .when(self.step == Step::Providers && self.first_run, |s| {
                s.child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.secondary_label)
                        .child(tr::WELCOME_BODY),
                )
            })
            .child(body)
            .when(!self.first_run && self.step == Step::Providers, |s| {
                s.child(
                    PushButton::new("cancel", tr::CANCEL)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SetupEvent::Cancelled)))
                        .render(cx),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_a_host_and_an_optional_port() {
        assert_eq!(split_host("imap.example.org", 993), Some(("imap.example.org".into(), 993)));
        assert_eq!(split_host(" Mail.Example.org:143 ", 993), Some(("mail.example.org".into(), 143)));
        assert_eq!(split_host("127.0.0.1:1143", 993), Some(("127.0.0.1".into(), 1143)));
        assert_eq!(split_host("::1", 993), Some(("::1".into(), 993)));
        assert_eq!(split_host("[::1]:1025", 587), Some(("::1".into(), 1025)));
    }

    #[test]
    fn nothing_but_a_host_receives_the_password() {
        for bad in [
            "https://imap.example.org", "user@imap.example.org", "imap.example.org/path",
            "imap example.org", "", "imap..example.org", "-imap.example.org",
            "imap.example.org:0", "imap.example.org:99999", "imap.example.org:x",
            "imap.exa\nmple.org", "ımap.example.org", "[::1", "[nothost]:993", "[::1]x",
        ] {
            assert_eq!(split_host(bad, 993), None, "{bad:?}");
        }
    }

    #[test]
    fn addresses_and_presets() {
        assert!(valid_email("a@example.org"));
        for bad in ["a", "@example.org", "a@example", "a@.example.org", "a@example.org.", "a b@example.org", "a@exa\nmple.org"] {
            assert!(!valid_email(bad), "{bad:?}");
        }
        assert_eq!(preset_for("x@GMAIL.com").map(|p| p.imap.0), Some("imap.gmail.com"));
        assert_eq!(preset_for("x@proton.me").map(|p| p.imap), Some(("127.0.0.1", 1143)), "Proton goes through Bridge");
        assert!(preset_for("x@example.org").is_none());
        assert!(preset_for("not-an-address").is_none());
    }
}
