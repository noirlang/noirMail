//! Plain data the views draw: accounts, mailboxes and message summaries, parsed
//! from the backend's JSON. Everything here is untrusted text from mail and
//! servers; views render it as plain text only.

use chrono::{DateTime, Utc};
use gpui_kit::SharedString;

use crate::tr;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Account {
    pub id: SharedString,
    pub email: SharedString,
    /// For Settings' account list.
    #[allow(dead_code)]
    pub provider: SharedString,
    pub label: SharedString,
    /// The name sent in From, as given when the account was added.
    pub sender_name: SharedString,
    /// The plain-text signature new messages end with.
    pub signature: SharedString,
}

impl Account {
    /// "Name <address>", as Mail shows it in From.
    pub fn sender_line(&self) -> SharedString {
        if self.sender_name.trim().is_empty() {
            self.email.clone()
        } else {
            format!("{} <{}>", self.sender_name.trim(), self.email).into()
        }
    }

    pub fn title(&self) -> SharedString {
        if self.label.is_empty() {
            self.email.clone()
        } else {
            self.label.clone()
        }
    }
}

pub fn parse_accounts(value: &Value) -> (Vec<Account>, Option<SharedString>) {
    let accounts = value["accounts"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|a| a["pending"] != true && !text(&a["id"]).is_empty())
                .map(|a| Account {
                    id: text(&a["id"]).into(),
                    email: text(&a["email"]).into(),
                    provider: text(&a["provider"]).into(),
                    label: text(&a["label"]).into(),
                    sender_name: SharedString::default(),
                    signature: SharedString::default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let active = value["activeId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| SharedString::from(s.to_owned()));
    (accounts, active)
}

/// Sender names from `accounts.read`'s registry, by account id. Control
/// characters become spaces, as core cleans them for the header.
pub fn apply_sender_names(accounts: &mut [Account], registry: &Value) {
    for entry in registry["accounts"].as_array().into_iter().flatten() {
        let id = text(&entry["id"]);
        let name: String = text(&entry["senderName"])
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(account) = accounts.iter_mut().find(|a| a.id == id || (id.is_empty() && a.email == text(&entry["email"]))) {
            account.sender_name = name.chars().take(200).collect::<String>().into();
            account.signature = clean_signature(text(&entry["signature"])).into();
        }
    }
}

/// The longest signature kept, in characters.
pub const MAX_SIGNATURE: usize = 4000;

/// A signature as plain lines: no control characters but line breaks and
/// tabs, no trailing space, at most [`MAX_SIGNATURE`] characters.
pub fn clean_signature(value: &str) -> String {
    let lines: Vec<String> = value
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| line.chars().filter(|c| *c == '\t' || !c.is_control()).collect::<String>().trim_end().to_owned())
        .collect();
    lines.join("\n").trim_matches('\n').chars().take(MAX_SIGNATURE).collect()
}

/// The standard mailboxes `mail.list` understands, in Apple Mail's sidebar
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mailbox {
    Inbox,
    Drafts,
    Sent,
    Junk,
    Trash,
    Archive,
    Flagged,
}

impl Mailbox {
    /// Every mailbox noirMail lists (and caches).
    pub const EVERY: [Mailbox; 7] = [
        Mailbox::Inbox,
        Mailbox::Drafts,
        Mailbox::Sent,
        Mailbox::Junk,
        Mailbox::Trash,
        Mailbox::Archive,
        Mailbox::Flagged,
    ];

    pub const SIDEBAR: [Mailbox; 6] = [
        Mailbox::Inbox,
        Mailbox::Drafts,
        Mailbox::Sent,
        Mailbox::Junk,
        Mailbox::Trash,
        Mailbox::Archive,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            Mailbox::Inbox => "inbox",
            Mailbox::Drafts => "drafts",
            Mailbox::Sent => "sent",
            Mailbox::Junk => "spam",
            Mailbox::Trash => "trash",
            Mailbox::Archive => "archive",
            Mailbox::Flagged => "starred",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Mailbox::Inbox => tr::INBOX,
            Mailbox::Drafts => tr::DRAFTS,
            Mailbox::Sent => tr::SENT,
            Mailbox::Junk => tr::JUNK,
            Mailbox::Trash => tr::TRASH,
            Mailbox::Archive => tr::ARCHIVE,
            Mailbox::Flagged => tr::FLAGGED,
        }
    }

    /// Lucide stand-ins for the SF Symbols Mail uses.
    pub fn icon(self) -> &'static str {
        match self {
            Mailbox::Inbox => "icons/inbox.svg",
            Mailbox::Drafts => "icons/file-text.svg",
            Mailbox::Sent => "icons/send.svg",
            Mailbox::Junk => "icons/mail-x.svg",
            Mailbox::Trash => "icons/trash.svg",
            Mailbox::Archive => "icons/archive.svg",
            Mailbox::Flagged => "icons/flag.svg",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Person {
    pub name: SharedString,
    pub email: SharedString,
}

impl Person {
    fn parse(value: &Value) -> Self {
        let email = text(&value["email"]);
        let name = [&value["display"], &value["name"]]
            .iter()
            .map(|v| text(v))
            .find(|s| !s.is_empty())
            .unwrap_or(email);
        Self {
            name: name.to_owned().into(),
            email: email.to_owned().into(),
        }
    }

    /// "Name <address>", or the address alone.
    pub fn display(&self) -> SharedString {
        if self.name.is_empty() || self.name == self.email {
            self.email.clone()
        } else if self.email.is_empty() {
            self.name.clone()
        } else {
            format!("{} <{}>", self.name, self.email).into()
        }
    }

    /// Everyone in a header line, each with their address: "A <a@x>, b@y".
    pub fn list(people: &[Person]) -> String {
        people.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
    }

    /// The address shown beside the sender's name, when the name is not
    /// the address already.
    pub fn address_beside_name(&self) -> Option<SharedString> {
        (!self.email.is_empty() && self.name != self.email).then(|| self.email.clone())
    }

    pub fn initials(&self) -> SharedString {
        let letters: String = self
            .name
            .split_whitespace()
            .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        if letters.is_empty() {
            "?".into()
        } else {
            letters.into()
        }
    }
}

#[derive(Clone, Debug)]
pub struct MessageSummary {
    pub id: SharedString,
    pub thread_count: usize,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: SharedString,
    pub snippet: SharedString,
    pub date: Option<DateTime<Utc>>,
    pub unread: bool,
    pub flagged: bool,
    pub has_attachments: bool,
}

impl MessageSummary {
    pub fn parse(value: &Value) -> Option<Self> {
        let id = value["id"].as_str()?;
        let people = |v: &Value| {
            v.as_array()
                .map(|l| l.iter().map(Person::parse).collect())
                .unwrap_or_default()
        };
        Some(Self {
            id: id.to_owned().into(),
            thread_count: value["thread"]["count"].as_u64().unwrap_or(1) as usize,
            from: Person::parse(&value["from"]),
            to: people(&value["to"]),
            cc: people(&value["cc"]),
            subject: single_line(text(&value["subject"])).into(),
            snippet: single_line(text(&value["snippet"])).into(),
            date: value["date"]
                .as_str()
                .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
                .map(|d| d.with_timezone(&Utc)),
            unread: value["unread"] == true,
            flagged: value["starred"] == true,
            has_attachments: value["hasAttachments"] == true
                || value["attachments"].as_array().is_some_and(|a| !a.is_empty()),
        })
    }

    pub fn list_date(&self) -> SharedString {
        self.date.map(|d| tr::list_date(d).into()).unwrap_or_default()
    }

    pub fn full_date(&self) -> SharedString {
        self.date.map(|d| tr::full_date(d).into()).unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct Attachment {
    /// For opening and saving; not yet offered.
    #[allow(dead_code)]
    pub id: SharedString,
    pub filename: SharedString,
    #[allow(dead_code)]
    pub mime_type: SharedString,
    pub size: u64,
}

/// How a message body is shown: three views. Original (the
/// sender's own layout, as Apple Mail shows mail) is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BodyMode {
    Reader,
    #[default]
    Original,
    Plain,
}

/// A message as `reader.open` answers it.
#[derive(Clone)]
pub struct OpenMessage {
    pub summary: Option<MessageSummary>,
    /// `nativeRender.reader.document`: the message rebuilt for reading.
    pub reader: Option<crate::html::Body>,
    /// `nativeRender.document`: the sender's layout, sanitized.
    pub original: Option<crate::html::Body>,
    pub plain: crate::html::Body,
    pub has_html: bool,
    /// The body as text, for quoting in a reply or forward.
    pub text: String,
    pub remote_images: u64,
    pub attachments: Vec<Attachment>,
    pub mailing_list: bool,
    /// The message is OpenPGP-encrypted and not yet decrypted.
    pub encrypted: bool,
    /// What decryption said, once the user decrypted it.
    pub opened: Option<Opened>,
}

/// An encrypted message's signature, as GnuPG checked it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    /// Signed by a key in the keyring; `trusted` when that key is verified.
    Good { trusted: bool },
    /// The signature does not match: the content was changed.
    Bad,
    /// Signed, but the signer's key is not in the keyring.
    UnknownKey,
    /// Signed by an expired or revoked key.
    Expired,
    Revoked,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub signature: Signature,
    /// The signer's user ID, as one clean line.
    pub signer: SharedString,
}

impl Opened {
    fn parse(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let signature = match text(&value["signature"]) {
            "good" => Signature::Good { trusted: value["trusted"] == true },
            "bad" => Signature::Bad,
            "unknownKey" => Signature::UnknownKey,
            "expired" => Signature::Expired,
            "revoked" => Signature::Revoked,
            _ => Signature::None,
        };
        Some(Self { signature, signer: single_line(text(&value["signer"])).chars().take(200).collect::<String>().into() })
    }
}

impl OpenMessage {
    /// The mode actually shown for `wanted` (as omamail's `resolveBodyMode` did):
    /// text when there is no markup or the document is past its bounds.
    pub fn shown(&self, wanted: BodyMode) -> BodyMode {
        if !self.has_html {
            return BodyMode::Plain;
        }
        match wanted {
            BodyMode::Plain => BodyMode::Plain,
            BodyMode::Reader if self.reader.is_some() => BodyMode::Reader,
            _ if self.original.is_some() => BodyMode::Original,
            _ if self.reader.is_some() => BodyMode::Reader,
            _ => BodyMode::Plain,
        }
    }

    pub fn body(&self, wanted: BodyMode) -> &crate::html::Body {
        match self.shown(wanted) {
            BodyMode::Reader => self.reader.as_ref().unwrap_or(&self.plain),
            BodyMode::Original => self.original.as_ref().unwrap_or(&self.plain),
            BodyMode::Plain => &self.plain,
        }
    }

    pub fn parse(value: &Value) -> Option<Self> {
        let content = &value["nativeContent"];
        if !content.is_object() {
            return None;
        }
        let render = &value["nativeRender"];
        let has_html = value["hasHtml"] == true
            || render["document"].is_object()
            || content["body"]["source"] == "html";
        let tree = |node: &Value, heavy: bool| {
            (node.is_object() && !heavy)
                .then(|| crate::html::Body::from_tree(node))
                .filter(|b| !b.is_empty())
        };
        let original = tree(&render["document"], render["tooHeavy"] == true);
        let reader = (render["reader"]["empty"] != true)
            .then(|| tree(&render["reader"]["document"], render["reader"]["tooHeavy"] == true))
            .flatten();
        // The text: from the HTML when there is HTML, with its picture
        // markers; else the decoded text/plain body.
        let decoded = text(&content["body"]["text"]).to_owned();
        let (plain, text_body) = if render["plainText"].is_object() {
            let plain = text(&render["plainText"]["text"]).to_owned();
            let images: Vec<String> = render["plainText"]["images"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            (crate::html::Body::from_plain_with_images(&plain, &images), plain)
        } else {
            (crate::html::Body::from_plain(&decoded), decoded)
        };
        let remote_images = render["remoteImages"].as_u64().unwrap_or(0)
            + render["blockedImages"].as_u64().unwrap_or(0);
        let summary = MessageSummary::parse(&value["nativeSummary"])
            .or_else(|| MessageSummary::parse(&value["summary"]));
        Some(Self {
            summary,
            reader,
            original,
            plain,
            has_html,
            text: text_body,
            remote_images,
            attachments: content["attachments"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .map(|a| Attachment {
                            id: text(&a["attachmentId"]).to_owned().into(),
                            filename: single_line(text(&a["filename"])).into(),
                            mime_type: text(&a["mimeType"]).to_owned().into(),
                            size: a["size"].as_u64().unwrap_or(0),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            mailing_list: value["nativeSummary"]["listUnsubscribe"].is_string()
                || value["unsubscribe"]["urls"].as_array().is_some_and(|u| !u.is_empty()),
            encrypted: value["encrypted"].is_string(),
            opened: Opened::parse(&value["decrypted"]),
        })
    }
}

pub fn format_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} bayt"),
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn single_line(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn header_lines_show_every_address() {
        let people = [
            Person::parse(&json!({"name": "Ayşe Kaya", "email": "ayse@example.org"})),
            Person::parse(&json!({"email": "ekip@example.org"})),
        ];
        assert_eq!(Person::list(&people), "Ayşe Kaya <ayse@example.org>, ekip@example.org");
        assert_eq!(people[0].address_beside_name().as_deref(), Some("ayse@example.org"));
        assert_eq!(people[1].address_beside_name(), None);
    }

    fn tree(text: &str) -> Value {
        json!({"type":"root","children":[{"type":"element","name":"p","attrs":[],
               "children":[{"type":"text","text":text}]}]})
    }

    fn html_message(render: Value) -> OpenMessage {
        OpenMessage::parse(&json!({
            "hasHtml": true,
            "nativeContent": {"body": {"text": "decoded", "source": "html"}, "attachments": []},
            "nativeRender": render,
        }))
        .unwrap()
    }

    fn is(body: &crate::html::Body, other: Option<&crate::html::Body>) -> bool {
        other.is_some_and(|o| std::ptr::eq(body, o))
    }

    #[test]
    fn html_mail_is_drawn_from_its_html_not_its_text_rendition() {
        // The "[image 1]" regression: a plainText rendition must not win.
        let m = html_message(json!({
            "document": tree("Sign in"),
            "reader": {"document": tree("Sign in (reader)")},
            "plainText": {"text": "[image 1]\nSign in", "images": []},
        }));
        assert_eq!(m.shown(BodyMode::default()), BodyMode::Original);
        assert!(is(m.body(BodyMode::Original), m.original.as_ref()));
        assert_eq!(m.shown(BodyMode::Reader), BodyMode::Reader);
        assert!(is(m.body(BodyMode::Reader), m.reader.as_ref()));
        assert_eq!(m.shown(BodyMode::Plain), BodyMode::Plain);
        assert_eq!(m.text, "[image 1]\nSign in", "quoting uses the text");
    }

    #[test]
    fn views_fall_back_to_what_can_be_shown() {
        // No reader document (or an empty one): Reader shows the original.
        let m = html_message(json!({"document": tree("x"), "reader": {"empty": true, "document": tree("y")}}));
        assert_eq!(m.shown(BodyMode::Reader), BodyMode::Original);
        // The original past its bounds: Original shows the reader.
        let m = html_message(json!({"document": tree("x"), "tooHeavy": true, "reader": {"document": tree("y")}}));
        assert_eq!(m.shown(BodyMode::Original), BodyMode::Reader);
        // Neither: text.
        let m = html_message(json!({"plainText": {"text": "only text", "images": []}}));
        assert_eq!(m.shown(BodyMode::Original), BodyMode::Plain);
        // A text/plain message is always text.
        let m = OpenMessage::parse(&json!({"nativeContent": {"body": {"text": "hello"}}, "nativeRender": {}})).unwrap();
        assert!(!m.has_html);
        assert_eq!(m.shown(BodyMode::Reader), BodyMode::Plain);
        assert_eq!(m.text, "hello");
        assert!(OpenMessage::parse(&json!({})).is_none());
    }

    #[test]
    fn encryption_and_signatures_are_read_safely() {
        let sealed = OpenMessage::parse(&json!({"encrypted": "pgp/mime", "nativeContent": {"body": {"text": ""}}, "nativeRender": {}})).unwrap();
        assert!(sealed.encrypted && sealed.opened.is_none());
        let opened = OpenMessage::parse(&json!({"decrypted": {"signature": "good", "trusted": true, "signer": "Ada\n<a@x.org>"},
            "nativeContent": {"body": {"text": "secret"}}, "nativeRender": {}})).unwrap();
        assert!(!opened.encrypted);
        assert_eq!(opened.opened, Some(Opened { signature: Signature::Good { trusted: true }, signer: "Ada <a@x.org>".into() }));
        let odd = OpenMessage::parse(&json!({"decrypted": {"signature": "whatever"}, "nativeContent": {"body": {}}, "nativeRender": {}})).unwrap();
        assert_eq!(odd.opened.map(|o| o.signature), Some(Signature::None), "unknown states claim nothing");
    }

    #[test]
    fn the_sender_name_is_one_clean_header_line() {
        let mut accounts = vec![Account {
            id: "imap:a@example.org".into(),
            email: "a@example.org".into(),
            provider: "imap".into(),
            label: "Example".into(),
            sender_name: SharedString::default(),
            signature: SharedString::default(),
        }];
        apply_sender_names(&mut accounts, &json!({"accounts": [
            {"id": "imap:other@example.org", "senderName": "Not Me"},
            {"id": "imap:a@example.org", "senderName": "  Ada\r\nBcc: x@evil.example\t Lovelace "},
        ]}));
        assert_eq!(accounts[0].sender_name.as_ref(), "Ada Bcc: x@evil.example Lovelace");
        assert!(!accounts[0].sender_line().contains(['\r', '\n']));
        assert_eq!(
            accounts[0].sender_line().as_ref(),
            "Ada Bcc: x@evil.example Lovelace <a@example.org>"
        );
        apply_sender_names(&mut accounts, &json!({"accounts": [
            {"id": "imap:a@example.org", "signature": "\r\nAda\u{1b}[31m \r\n\tAnalytical Engines  \n\n"},
        ]}));
        assert_eq!(accounts[0].signature.as_ref(), "Ada[31m\n\tAnalytical Engines", "no escapes, CR or trailing space");
        assert_eq!(clean_signature(&"x".repeat(MAX_SIGNATURE + 10)).len(), MAX_SIGNATURE);
        accounts[0].sender_name = "".into();
        assert_eq!(accounts[0].sender_line().as_ref(), "a@example.org", "no name, just the address");
    }
}
