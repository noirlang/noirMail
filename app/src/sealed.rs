//! Reading an encrypted message: the "Şifreyi Çöz" banner, the request the
//! user's click sends (`reader.decrypt`), and what the signature says. The
//! decrypted message lives only in the window that shows it.

use gpui_kit::{
    AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use noir_ui::{ButtonKind, PushButton, Theme, icon, spinner};
use serde_json::{Value, json};

use crate::model::{Opened, Signature};
use crate::tr;

/// A decryption's progress in one window.
#[derive(Default)]
pub struct Unlock {
    pub busy: bool,
    pub error: Option<SharedString>,
    /// The message shown is the decrypted one: a late `reader.open` answer
    /// must not replace it.
    pub done: bool,
}

pub fn params(account: &str, id: &str) -> Value {
    json!({"accountId": account, "id": id, "now": chrono::Utc::now().timestamp_millis(),
           "options": {"allowRemoteImages": false, "remoteImageData": null,
                       "withReader": true, "maxImages": 256, "keepColors": true}})
}

/// What a failed decryption tells the user.
pub fn error_text(code: &str) -> &'static str {
    match code {
        "pgp_no_secret_key" => tr::PGP_NO_SECRET_KEY,
        "pgp_not_integrity_protected" => tr::PGP_NOT_PROTECTED,
        "pgp_unavailable" => tr::KEYRING_UNAVAILABLE,
        "pgp_part_unavailable" => tr::PGP_PART_UNAVAILABLE,
        "pgp_invalid_message" | "pgp_not_encrypted" => tr::PGP_INVALID,
        _ => tr::PGP_DECRYPT_FAILED,
    }
}

/// "Bu ileti şifreli." with the button that decrypts it.
pub fn locked(
    theme: &Theme,
    unlock: &Unlock,
    on_decrypt: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .bg(theme.control)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon("icons/lock-keyhole.svg", px(18.), theme.accent))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.label).child(tr::PGP_ENCRYPTED))
                        .child(div().text_size(px(12.)).text_color(theme.secondary_label).child(tr::PGP_ENCRYPTED_NOTE)),
                )
                .when(unlock.busy, |s| s.child(spinner(px(14.), theme.secondary_label)))
                .child(
                    PushButton::new("decrypt", if unlock.busy { tr::PGP_DECRYPTING } else { tr::PGP_DECRYPT })
                        .kind(ButtonKind::Default)
                        .disabled(unlock.busy)
                        .on_click(on_decrypt)
                        .render(cx),
                ),
        )
        .when_some(unlock.error.clone(), |s, error| {
            s.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(theme.destructive)
                    .child(icon("icons/circle-alert.svg", px(14.), theme.destructive))
                    .child(div().flex_1().min_w_0().child(error)),
            )
        })
        .into_any_element()
}

/// The line over a decrypted message: that it was encrypted, and its
/// signature. A bad signature is said in words and drawn as a warning.
pub fn opened(theme: &Theme, opened: &Opened) -> AnyElement {
    let (icon_path, warn, text): (&str, bool, SharedString) = match opened.signature {
        Signature::Good { trusted: true } => ("icons/circle-check.svg", false, tr::pgp_signed_by(&opened.signer, true).into()),
        Signature::Good { trusted: false } => ("icons/circle-check.svg", false, tr::pgp_signed_by(&opened.signer, false).into()),
        Signature::Bad => ("icons/circle-alert.svg", true, tr::PGP_SIG_BAD.into()),
        Signature::UnknownKey => ("icons/circle-alert.svg", false, tr::PGP_SIG_UNKNOWN.into()),
        Signature::Expired => ("icons/circle-alert.svg", true, tr::PGP_SIG_EXPIRED.into()),
        Signature::Revoked => ("icons/circle-alert.svg", true, tr::PGP_SIG_REVOKED.into()),
        Signature::None => ("icons/info.svg", false, tr::PGP_SIG_NONE.into()),
    };
    let color = if warn { theme.destructive } else { theme.secondary_label };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(theme.control)
        .text_size(px(12.))
        .child(icon("icons/lock-keyhole.svg", px(14.), theme.accent))
        .child(div().text_color(theme.label).font_weight(FontWeight::MEDIUM).child(tr::PGP_OPENED))
        .child(div().text_color(theme.tertiary_label).child("·"))
        .child(icon(icon_path, px(14.), color))
        .child(div().flex_1().min_w_0().text_color(color).child(text))
        .into_any_element()
}
