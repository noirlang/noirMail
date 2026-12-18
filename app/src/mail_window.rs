//! The Mail viewer window: floating glass sidebar, message list and message
//! viewer in Apple Mail's column layout.
//!
//! The list paints the last snapshot of each mailbox at once (`cache`) and
//! replaces it account by account as `mail.list` answers. A message is read
//! with `reader.open`, first from the backend's cache, then live.

use std::{collections::{HashMap, HashSet}, rc::Rc, time::Duration};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    UniformListScrollHandle, Window, actions,
    base::input::{InputEvent, InputState},
    div, ease_out_quint, prelude::FluentBuilder, px, uniform_list,
};
use noir_ui::{
    Menu, MenuItem, PushButton, Segmented, Tween, avatar_or_photo, motion,
    FieldStyle, SidebarItem, TextField, Theme, ToolButton, WindowFrame, capsule,
    drag_region, icon, section_header, spinner, traffic_lights,
};
use serde_json::json;

use crate::backend::Backend;
use crate::compose::{self, Draft};
use crate::model::{BodyMode, Account, Mailbox, MessageSummary, OpenMessage, Person, format_size, parse_accounts};
use crate::setup::{AccountSetup, SetupEvent};
use crate::{cache, tr};

actions!(
    mail,
    [
        SelectNext,
        SelectPrevious,
        SelectFirst,
        SelectLast,
        Archive,
        Delete,
        ToggleRead,
        ToggleFlag,
        MoveToJunk,
        ToggleSidebar,
        GetMail,
        NewMessage,
        Reply,
        ReplyAll,
        Forward,
        FindMessages,
        OpenSettings,
        OpenInWindow,
        TextBigger,
        TextSmaller,
        TextActualSize,
        UndoSend,
    ]
);

const KEY_CONTEXT: &str = "MailWindow";
const SIDEBAR_WIDTH: f32 = 228.;
const LIST_WIDTH: f32 = 360.;
const ROW_HEIGHT: f32 = 84.;
/// Mail's list without preview lines ("Liste Önizlemesi: Yok"): what IMAP
/// summaries give, since they carry no snippet.
const COMPACT_ROW_HEIGHT: f32 = 58.;
const TOOLBAR_HEIGHT: f32 = 52.;
const PAGE: u32 = 100;
/// How long a removed row takes to slide away.
const LEAVE: Duration = Duration::from_millis(180);
const REFRESH: Duration = Duration::from_secs(120);

/// Mail's shortcuts are written with ⌘; on Linux and Windows ⌘ becomes Ctrl
/// and ⌃ becomes Alt, so the letters stay Apple's.
pub(crate) fn keys(mac: &str) -> String {
    if cfg!(target_os = "macos") {
        mac.to_owned()
    } else {
        mac.split('-')
            .map(|part| match part {
                "cmd" => "ctrl",
                "ctrl" => "alt",
                other => other,
            })
            .collect::<Vec<_>>()
            .join("-")
    }
}

pub fn bind_keys(cx: &mut App) {
    let ctx = Some(KEY_CONTEXT);
    let k = |mac: &str| -> &'static str { Box::leak(keys(mac).into_boxed_str()) };
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, ctx),
        KeyBinding::new("up", SelectPrevious, ctx),
        KeyBinding::new("home", SelectFirst, ctx),
        KeyBinding::new("end", SelectLast, ctx),
        KeyBinding::new("backspace", Delete, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new(k("ctrl-cmd-a"), Archive, ctx),
        KeyBinding::new(k("shift-cmd-u"), ToggleRead, ctx),
        KeyBinding::new(k("shift-cmd-l"), ToggleFlag, ctx),
        KeyBinding::new(k("shift-cmd-j"), MoveToJunk, ctx),
        KeyBinding::new(k("ctrl-cmd-s"), ToggleSidebar, ctx),
        KeyBinding::new(k("shift-cmd-n"), GetMail, ctx),
        KeyBinding::new(k("cmd-n"), NewMessage, ctx),
        KeyBinding::new(k("cmd-r"), Reply, ctx),
        KeyBinding::new(k("shift-cmd-r"), ReplyAll, ctx),
        KeyBinding::new(k("shift-cmd-f"), Forward, ctx),
        KeyBinding::new(k("alt-cmd-f"), FindMessages, ctx),
        KeyBinding::new(k("cmd-,"), OpenSettings, ctx),
        KeyBinding::new(k("cmd-o"), OpenInWindow, ctx),
        KeyBinding::new(k("cmd-="), TextBigger, ctx),
        KeyBinding::new(k("cmd-+"), TextBigger, ctx),
        KeyBinding::new(k("cmd--"), TextSmaller, ctx),
        KeyBinding::new(k("cmd-0"), TextActualSize, ctx),
        KeyBinding::new(k("cmd-z"), UndoSend, ctx),
    ]);
}

/// What the message list shows: one account's mailbox, or a mailbox across
/// every account (the Favourites rows such as All Inboxes).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    pub account: Option<SharedString>,
    pub mailbox: Mailbox,
}

impl Source {
    fn all(mailbox: Mailbox) -> Self {
        Self { account: None, mailbox }
    }
}

#[derive(Clone)]
struct Row {
    account: SharedString,
    summary: MessageSummary,
}

pub struct MailWindow {
    focus: FocusHandle,
    accounts: Vec<Account>,
    accounts_loaded: bool,
    source: Source,
    query: String,
    rows: Vec<Row>,
    estimates: HashMap<SharedString, u64>,
    /// Accounts whose live list has not answered yet.
    pending: usize,
    generation: u64,
    error: Option<SharedString>,
    selected: Option<usize>,
    message: Option<OpenMessage>,
    /// The last `reader.open` answer, which `reader.render` re-renders.
    message_value: Option<serde_json::Value>,
    reader_key: String,
    /// The user allowed this message's remote images (for this opening only).
    remote_allowed: bool,
    remote_loading: bool,
    remote_failed: usize,
    /// Decrypting the open message, if it is encrypted.
    unlock: crate::sealed::Unlock,
    avatar_menu: bool,
    body_mode: BodyMode,
    message_error: Option<SharedString>,
    message_loading: bool,
    reader_serial: u64,
    reader_request: Option<(SharedString, String)>,
    unread_counts: HashMap<SharedString, u64>,
    /// The user's choice; `None` follows the window width.
    sidebar_visible: Option<bool>,
    sidebar_shown: bool,
    /// Motion. The sidebar's share of its width, 0–1.
    sidebar_anim: Tween,
    sidebar_ready: bool,
    /// The reader's entrance when the selection moves, and the body's when
    /// it arrives or its view changes.
    reader_anim: Tween,
    body_anim: Tween,
    /// The view switch's pill, in segments.
    mode_anim: Tween,
    /// The list's staggered entrance after a mailbox change.
    list_anim: Option<Tween>,
    animate_rows: bool,
    /// Messages that arrived on a refresh, fading in.
    fresh: HashSet<SharedString>,
    fresh_anim: Tween,
    /// Rows on their way out (archive, delete, junk), and the rows below
    /// closing the gap they leave.
    leaving: HashMap<SharedString, Tween>,
    shift: Option<(usize, Tween)>,
    sheet_anim: Tween,
    sheet_serial: u64,
    list_width: f32,
    narrow: bool,
    collapsed_sections: Vec<SharedString>,
    scroll: UniformListScrollHandle,
    search: Entity<InputState>,
    setup: Option<Entity<AccountSetup>>,
    list_tasks: Vec<Task<()>>,
    reader_task: Option<Task<()>>,
    _refresh: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl MailWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_appearance(window, |_, _, cx| {
            crate::prefs::apply_theme(cx);
            cx.notify();
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr::SEARCH));
        let subscriptions = vec![cx.subscribe_in(
            &search,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    this.query = state.read(cx).value().trim().to_owned();
                    this.reload(cx);
                    window.focus(&this.focus, cx);
                }
                InputEvent::Change if state.read(cx).value().is_empty() && !this.query.is_empty() => {
                    this.query.clear();
                    this.reload(cx);
                }
                _ => {}
            },
        )];
        // Mail checks for new messages on its own every few minutes.
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                let alive = this.update(cx, |this, cx| {
                    if this.pending == 0 && !this.accounts.is_empty() {
                        this.load_list(false, cx);
                        this.refresh_unread_counts(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        let mut this = Self {
            focus,
            accounts: Vec::new(),
            accounts_loaded: false,
            source: Source::all(Mailbox::Inbox),
            query: String::new(),
            rows: Vec::new(),
            estimates: HashMap::new(),
            pending: 0,
            generation: 0,
            error: None,
            selected: None,
            message: None,
            message_error: None,
            message_loading: false,
            message_value: None,
            reader_key: String::new(),
            remote_allowed: false,
            remote_loading: false,
            remote_failed: 0,
            unlock: crate::sealed::Unlock::default(),
            avatar_menu: false,
            body_mode: crate::prefs::get(cx).body_mode,
            reader_serial: 0,
            reader_request: None,
            unread_counts: HashMap::new(),
            sidebar_visible: None,
            sidebar_shown: true,
            sidebar_anim: Tween::new(1.).with_curve(motion::ease_in_out),
            sidebar_ready: false,
            reader_anim: Tween::new(1.),
            body_anim: Tween::new(1.),
            mode_anim: Tween::new(1.),
            list_anim: None,
            animate_rows: true,
            fresh: HashSet::new(),
            fresh_anim: Tween::new(1.),
            leaving: HashMap::new(),
            shift: None,
            sheet_anim: Tween::new(1.),
            sheet_serial: 0,
            list_width: LIST_WIDTH,
            narrow: false,
            collapsed_sections: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            search,
            setup: None,
            list_tasks: Vec::new(),
            reader_task: None,
            _refresh: refresh,
            _subscriptions: subscriptions,
        };
        this.load_accounts(window, cx);
        this
    }

    // ----- accounts --------------------------------------------------------

    fn load_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let backend = Backend::global(cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let result = backend.request("accounts.list", json!({})).await;
            let registry = backend.request("accounts.read", json!({})).await;
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.accounts_loaded = true;
                    match result {
                        Ok(value) => {
                            let (mut accounts, _active) = parse_accounts(&value);
                            if let Ok(read) = &registry {
                                crate::model::apply_sender_names(&mut accounts, &read["registry"]);
                            }
                            this.accounts = accounts;
                            if this.accounts.is_empty() {
                                this.show_setup(true, window, cx);
                            } else {
                                this.load_list(true, cx);
                                this.refresh_unread_counts(cx);
                            }
                        }
                        Err(error) => this.error = Some(tr::list_failed(&error.0).into()),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Closes the account sheet: it rises away, then goes.
    fn dismiss_setup(&mut self, cx: &mut Context<Self>) {
        if self.accounts.is_empty() {
            self.setup = None;
            return;
        }
        self.sheet_serial += 1;
        let serial = self.sheet_serial;
        self.sheet_anim.set(0., motion::POPOVER);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::POPOVER).await;
            let _ = this.update(cx, |this, cx| {
                if this.sheet_serial == serial {
                    this.setup = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::settings::open(cx.entity().downgrade(), window.window_handle(), self.accounts.clone(), cx);
    }

    /// Settings changed the accounts: read them again.
    pub(crate) fn accounts_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_accounts(window, cx);
    }

    /// Settings' "Add Account…".
    pub(crate) fn add_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setup.is_none() {
            self.show_setup(false, window, cx);
        }
        window.activate_window();
    }

    fn show_setup(&mut self, first_run: bool, window: &mut Window, cx: &mut Context<Self>) {
        let setup = cx.new(|cx| AccountSetup::new(first_run, window, cx));
        let subscription = cx.subscribe_in(&setup, window, |this, _, event, window, cx| {
            match event {
                SetupEvent::Added(id) => {
                    this.dismiss_setup(cx);
                    this.source = Source {
                        account: Some(id.clone()),
                        mailbox: Mailbox::Inbox,
                    };
                    this.load_accounts(window, cx);
                }
                SetupEvent::Cancelled => this.dismiss_setup(cx),
            }
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self._subscriptions.push(subscription);
        self.setup = Some(setup);
        self.sheet_serial += 1;
        self.sheet_anim = Tween::play(motion::SHEET);
        cx.notify();
    }

    fn refresh_unread_counts(&mut self, cx: &mut Context<Self>) {
        for account in self.accounts.clone() {
            let backend = Backend::global(cx);
            cx.spawn(async move |this, cx| {
                let result = backend
                    .request(
                        "mail.list",
                        json!({"account": account.id, "mailbox": "unread", "limit": 1}),
                    )
                    .await;
                if let Ok(value) = result {
                    let count = value["estimate"].as_u64().unwrap_or(0);
                    let _ = this.update(cx, |this, cx| {
                        this.unread_counts.insert(account.id.clone(), count);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    // ----- the list --------------------------------------------------------

    fn source_accounts(&self) -> Vec<SharedString> {
        match &self.source.account {
            Some(id) => vec![id.clone()],
            None => self.accounts.iter().map(|a| a.id.clone()).collect(),
        }
    }

    fn select_source(&mut self, source: Source, cx: &mut Context<Self>) {
        if self.source == source && !self.rows.is_empty() {
            return;
        }
        self.source = source;
        self.reload(cx);
    }

    /// Starts the list over: the cached snapshot now, the server's after.
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.animate_rows = true;
        self.fresh.clear();
        self.leaving.clear();
        self.shift = None;
        self.rows.clear();
        self.estimates.clear();
        self.selected = None;
        self.message = None;
        self.message_error = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.load_list(true, cx);
        cx.notify();
    }

    fn selected_id(&self) -> Option<(SharedString, SharedString)> {
        self.selected
            .and_then(|i| self.rows.get(i))
            .map(|r| (r.account.clone(), r.summary.id.clone()))
    }

    /// Replaces one account's rows, keeping the selection on the same message.
    fn put_rows(&mut self, account: &SharedString, value: &serde_json::Value) {
        let keep = self.selected_id();
        let known: HashSet<SharedString> = self
            .rows
            .iter()
            .filter(|r| &r.account == account)
            .map(|r| r.summary.id.clone())
            .collect();
        self.rows.retain(|r| &r.account != account);
        self.rows.extend(
            value["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(MessageSummary::parse)
                .map(|summary| Row {
                    account: account.clone(),
                    summary,
                }),
        );
        self.rows
            .sort_by_key(|row| std::cmp::Reverse(row.summary.date));
        self.estimates
            .insert(account.clone(), value["estimate"].as_u64().unwrap_or(0));
        self.selected = keep.and_then(|(account, id)| {
            self.rows
                .iter()
                .position(|r| r.account == account && r.summary.id == id)
        });
        if self.animate_rows && !self.rows.is_empty() {
            self.animate_rows = false;
            self.list_anim = Some(Tween::play(Duration::from_millis(700)));
        } else if !known.is_empty() {
            // New mail on a refresh fades in where it lands.
            let fresh: Vec<SharedString> = self
                .rows
                .iter()
                .filter(|r| &r.account == account && !known.contains(&r.summary.id))
                .map(|r| r.summary.id.clone())
                .take(20)
                .collect();
            if !fresh.is_empty() {
                self.fresh = fresh.into_iter().collect();
                self.fresh_anim = Tween::play(Duration::from_millis(450));
            }
        }
    }

    fn load_list(&mut self, from_cache: bool, cx: &mut Context<Self>) {
        let accounts = self.source_accounts();
        let mailbox = self.source.mailbox;
        let query = self.query.clone();
        self.generation += 1;
        let generation = self.generation;
        if from_cache && query.is_empty() {
            for account in &accounts {
                if let Some(snapshot) = cache::read(account, mailbox.wire()) {
                    self.put_rows(account, &snapshot);
                }
            }
        }
        self.pending = accounts.len();
        self.error = None;
        self.list_tasks.clear();
        for account in accounts {
            let backend = Backend::global(cx);
            let query = query.clone();
            self.list_tasks.push(cx.spawn(async move |this, cx| {
                let started = std::time::Instant::now();
                let result = backend
                    .request(
                        "mail.list",
                        json!({"account": account, "mailbox": mailbox.wire(),
                               "query": query, "limit": PAGE}),
                    )
                    .await;
                match &result {
                    Ok(v) => log::info!(
                        "mail.list {}: {} messages in {:?}",
                        mailbox.wire(),
                        v["messages"].as_array().map_or(0, |m| m.len()),
                        started.elapsed()
                    ),
                    Err(e) => log::warn!("mail.list {}: {e}", mailbox.wire()),
                }
                let _ = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return;
                    }
                    this.pending = this.pending.saturating_sub(1);
                    match result {
                        Ok(value) => {
                            if query.is_empty() {
                                cache::write(&account, mailbox.wire(), &value);
                            }
                            this.put_rows(&account, &value);
                        }
                        Err(error) => this.error = Some(error.0.into()),
                    }
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    // ----- the message -----------------------------------------------------

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)).cloned() else {
            self.message = None;
            return;
        };
        let backend = Backend::global(cx);
        if let Some((account, request)) = self.reader_request.take() {
            let cancel = backend.request(
                "reader.cancel",
                json!({"accountId": account, "requestId": request}),
            );
            cx.background_executor().spawn(async move { let _ = cancel.await; }).detach();
        }
        self.reader_serial += 1;
        let serial = self.reader_serial;
        let request_id = format!("noir-reader-{serial}");
        self.reader_request = Some((row.account.clone(), request_id.clone()));
        self.reader_anim = Tween::play(Duration::from_millis(180));
        self.message = None;
        self.message_value = None;
        self.reader_key.clear();
        self.remote_allowed = false;
        self.remote_loading = false;
        self.remote_failed = 0;
        self.unlock = crate::sealed::Unlock::default();
        self.avatar_menu = false;
        self.message_error = None;
        self.message_loading = true;
        if row.summary.unread {
            self.act("read", cx);
        }
        self.reader_task = Some(cx.spawn(async move |this, cx| {
            for cached in [true, false] {
                let now = chrono::Utc::now().timestamp_millis();
                let result = backend
                    .request(
                        "reader.open",
                        json!({"accountId": row.account, "id": row.summary.id,
                               "requestId": request_id, "cacheOnly": cached, "now": now,
                               "options": {"allowRemoteImages": false, "remoteImageData": null,
                                           "withReader": true, "maxImages": 256, "keepColors": true}}),
                    )
                    .await;
                let parsed = result.as_ref().ok().and_then(OpenMessage::parse);
                let alive = this.update(cx, |this, cx| {
                    if this.reader_serial != serial {
                        return false;
                    }
                    match (parsed, result) {
                        // Once remote images are allowed, the render they
                        // produced stays: a late live answer would undo it.
                        (Some(_), _) if this.remote_allowed || this.unlock.busy || this.unlock.done => {}
                        (Some(message), Ok(value)) => {
                            if this.message.is_none() {
                                this.body_anim = Tween::play(Duration::from_millis(220));
                            }
                            this.message = Some(message);
                            this.reader_key = if value["hasHtml"] == true {
                                value["readerKey"].as_str().unwrap_or("").to_owned()
                            } else {
                                String::new()
                            };
                            this.message_value = Some(value);
                            this.message_error = None;
                        }
                        (None, Err(error)) if !cached && this.message.is_none() => {
                            this.message_error = Some(tr::message_failed(&error.0).into());
                        }
                        (None, Ok(_)) if !cached && this.message.is_none() => {
                            this.message_error = Some(tr::message_failed("empty").into());
                        }
                        _ => {}
                    }
                    if !cached {
                        this.message_loading = false;
                        this.reader_request = None;
                    }
                    cx.notify();
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// The user asked to decrypt the open message.
    fn decrypt(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)).cloned() else { return };
        if self.unlock.busy {
            return;
        }
        self.unlock = crate::sealed::Unlock { busy: true, ..Default::default() };
        cx.notify();
        let serial = self.reader_serial;
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let result = backend
                .request("reader.decrypt", crate::sealed::params(&row.account, &row.summary.id))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.reader_serial != serial {
                    return;
                }
                this.unlock.busy = false;
                match result.map(|value| (OpenMessage::parse(&value), value)) {
                    Ok((Some(message), value)) => {
                        this.message = Some(message);
                        this.reader_key = if value["hasHtml"] == true {
                            value["readerKey"].as_str().unwrap_or("").to_owned()
                        } else {
                            String::new()
                        };
                        this.message_value = Some(value);
                        this.remote_allowed = false;
                        this.remote_failed = 0;
                        this.unlock.done = true;
                        this.body_anim = Tween::play(Duration::from_millis(220));
                    }
                    Ok((None, _)) => this.unlock.error = Some(crate::sealed::error_text("pgp_invalid_message").into()),
                    Err(error) => this.unlock.error = Some(crate::sealed::error_text(&error.0).into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mail's "Load Remote Content": the backend lists the message's remote
    /// images (`reader.render`), fetches each from its public host
    /// (`public.image`), and renders them in as data. noirMail itself never
    /// requests a remote address. The permission lasts while this message is open.
    fn load_remote_content(&mut self, cx: &mut Context<Self>) {
        if self.remote_allowed || self.reader_key.is_empty() {
            return;
        }
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)).cloned() else {
            return;
        };
        self.remote_allowed = true;
        self.remote_loading = true;
        self.remote_failed = 0;
        cx.notify();
        let serial = self.reader_serial;
        let reader_key = self.reader_key.clone();
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let failed = crate::remote::load(
                &backend,
                &row.account,
                &row.summary.id,
                &reader_key,
                |rendered| {
                    this.update(cx, |this, cx| {
                        if this.reader_serial != serial {
                            return false;
                        }
                        if let Some(rendered) = rendered
                            && let Some(value) = this.message_value.as_mut()
                        {
                            value["nativeRender"] = rendered["nativeRender"].clone();
                            if let Some(message) = OpenMessage::parse(value) {
                                this.message = Some(message);
                            }
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false)
                },
            )
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.reader_serial == serial {
                    this.remote_loading = false;
                    match failed {
                        Some(failed) => this.remote_failed = failed,
                        None => this.remote_allowed = false,
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn choose_photo(&mut self, email: SharedString, cx: &mut Context<Self>) {
        self.avatar_menu = false;
        let paths = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr::CHOOSE.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = crate::photos::set(&email, &path, cx) {
                    this.error = Some(tr::photo_failed(&error).into());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Runs a provider-neutral `mail.act` operation on the selection, updating
    /// the list optimistically and reloading it if the backend refuses.
    fn act(&mut self, operation: &'static str, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        let removes = matches!(operation, "archive" | "trash" | "spam");
        match operation {
            "read" => self.rows[index].summary.unread = false,
            "unread" => self.rows[index].summary.unread = true,
            "star" => self.rows[index].summary.flagged = true,
            "unstar" => self.rows[index].summary.flagged = false,
            _ => {}
        }
        if operation == "read"
            && row.summary.unread
            && let Some(count) = self.unread_counts.get_mut(&row.account)
        {
            *count = count.saturating_sub(1);
        }
        if removes {
            // The row slides away, then the rows below close up (Mail).
            let id = row.summary.id.clone();
            let account = row.account.clone();
            self.leaving.insert(id.clone(), Tween::play(LEAVE));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LEAVE).await;
                let _ = this.update(cx, |this, cx| this.finish_removal(&account, &id, cx));
            })
            .detach();
        }
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let result = backend
                .request(
                    "mail.act",
                    json!({"account": row.account, "operation": operation,
                           "ids": [row.summary.id], "execute": true}),
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.error = Some(error.0.into());
                    this.load_list(false, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_removal(&mut self, account: &SharedString, id: &SharedString, cx: &mut Context<Self>) {
        self.leaving.remove(id);
        let Some(index) = self
            .rows
            .iter()
            .position(|r| &r.account == account && &r.summary.id == id)
        else {
            cx.notify();
            return;
        };
        self.rows.remove(index);
        self.shift = Some((index, Tween::play(Duration::from_millis(200))));
        let (selected, reopen) = selection_after_removal(self.selected, index, self.rows.len());
        self.selected = selected;
        if reopen {
            self.open_selected(cx);
        }
        cx.notify();
    }

    fn set_body_mode(&mut self, mode: BodyMode, cx: &mut Context<Self>) {
        let Some(message) = &self.message else { return };
        let index = |m: BodyMode| match message.shown(m) {
            BodyMode::Reader => 0.,
            BodyMode::Original => 1.,
            BodyMode::Plain => 2.,
        };
        if message.shown(mode) == message.shown(self.body_mode) {
            return;
        }
        self.mode_anim.jump(index(self.body_mode));
        self.mode_anim.set(index(mode), Duration::from_millis(200));
        self.body_mode = mode;
        self.body_anim = Tween::play(Duration::from_millis(200));
        // The view is a preference: the next message opens in it too.
        crate::prefs::update(cx, |p| p.body_mode = mode);
        cx.notify();
    }

    fn select_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.select_row(index, true, cx);
    }

    /// Selection is instant, as in Mail. From the keyboard the list scrolls
    /// only as far as keeps the row in view; a click never moves it.
    fn select_row(&mut self, index: usize, reveal: bool, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let index = index.min(self.rows.len() - 1);
        if self.selected == Some(index) {
            return;
        }
        self.selected = Some(index);
        if reveal {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        self.open_selected(cx);
        cx.notify();
    }

    // ----- compose ---------------------------------------------------------

    fn compose(&self, draft: Draft, cx: &mut App) {
        compose::open(self.accounts.clone(), draft, cx);
    }

    fn quoted(&self, summary: &MessageSummary) -> String {
        let text = self.message.as_ref().map(|m| m.text.as_str()).unwrap_or("");
        let mut out = format!("\n\n{}\n", tr::wrote(&summary.full_date(), &summary.from.display()));
        for line in text.lines() {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    fn reply(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)).cloned() else {
            return;
        };
        let summary = self
            .message
            .as_ref()
            .and_then(|m| m.summary.clone())
            .unwrap_or(row.summary.clone());
        let own = self
            .accounts
            .iter()
            .find(|a| a.id == row.account)
            .map(|a| a.email.to_lowercase())
            .unwrap_or_default();
        let mut to = vec![summary.from.email.to_string()];
        let mut cc = Vec::new();
        if all {
            for person in &summary.to {
                to.push(person.email.to_string());
            }
            for person in &summary.cc {
                cc.push(person.email.to_string());
            }
        }
        let keep = |list: Vec<String>| -> Vec<String> {
            let mut seen = Vec::new();
            for email in list {
                let lower = email.to_lowercase();
                if !email.is_empty() && lower != own && !seen.iter().any(|s: &String| s.to_lowercase() == lower) {
                    seen.push(email);
                }
            }
            seen
        };
        let subject = summary.subject.to_string();
        let subject = if subject.to_lowercase().starts_with(&tr::REPLY_PREFIX.to_lowercase())
            || subject.to_lowercase().starts_with("re:")
        {
            subject
        } else {
            format!("{}{subject}", tr::REPLY_PREFIX)
        };
        let draft = Draft {
            account: Some(row.account.clone()),
            to: keep(to).join(", "),
            cc: keep(cc).join(", "),
            subject,
            body: self.quoted(&summary),
            ..Default::default()
        };
        self.compose(draft, cx);
    }

    fn forward(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)).cloned() else {
            return;
        };
        let summary = self
            .message
            .as_ref()
            .and_then(|m| m.summary.clone())
            .unwrap_or(row.summary.clone());
        let text = self.message.as_ref().map(|m| m.text.clone()).unwrap_or_default();
        let names = |people: &[Person]| {
            people.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        };
        let body = format!(
            "\n\n{}\n{} {}\n{} {}\n{} {}\n{} {}\n\n{}",
            tr::FORWARDED_HEADER,
            tr::FROM,
            summary.from.display(),
            tr::SUBJECT,
            summary.subject,
            tr::DATE,
            summary.full_date(),
            tr::TO,
            names(&summary.to),
            text
        );
        let draft = Draft {
            account: Some(row.account.clone()),
            subject: format!("{}{}", tr::FORWARD_PREFIX, summary.subject),
            body,
            ..Default::default()
        };
        self.compose(draft, cx);
    }

    pub(crate) fn open_link(link: &str, accounts: &[Account], cx: &mut App) {
        if let Some(address) = link.strip_prefix("mailto:").or_else(|| link.strip_prefix("MAILTO:")) {
            let to = address.split('?').next().unwrap_or("").to_owned();
            compose::open(
                accounts.to_vec(),
                Draft {
                    to,
                    ..Default::default()
                },
                cx,
            );
        } else if crate::html::link_target(link) == link {
            cx.open_url(link);
        }
    }

    // ----- actions ---------------------------------------------------------

    fn on_select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected.map_or(0, |i| i + 1);
        self.select_index(next, cx);
    }

    fn on_select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        let previous = self.selected.map_or(0, |i| i.saturating_sub(1));
        self.select_index(previous, cx);
    }

    fn on_select_first(&mut self, _: &SelectFirst, _: &mut Window, cx: &mut Context<Self>) {
        self.select_index(0, cx);
    }

    fn on_select_last(&mut self, _: &SelectLast, _: &mut Window, cx: &mut Context<Self>) {
        self.select_index(usize::MAX, cx);
    }

    fn on_archive(&mut self, _: &Archive, _: &mut Window, cx: &mut Context<Self>) {
        self.act("archive", cx);
    }

    fn on_delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.act("trash", cx);
    }

    fn on_junk(&mut self, _: &MoveToJunk, _: &mut Window, cx: &mut Context<Self>) {
        self.act("spam", cx);
    }

    fn on_toggle_read(&mut self, _: &ToggleRead, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.selected.and_then(|i| self.rows.get(i)) {
            let operation = if row.summary.unread { "read" } else { "unread" };
            self.act(operation, cx);
        }
    }

    fn on_toggle_flag(&mut self, _: &ToggleFlag, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.selected.and_then(|i| self.rows.get(i)) {
            let operation = if row.summary.flagged { "unstar" } else { "star" };
            self.act(operation, cx);
        }
    }

    fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_visible = Some(!self.sidebar_shown);
        cx.notify();
    }

    fn on_get_mail(&mut self, _: &GetMail, _: &mut Window, cx: &mut Context<Self>) {
        self.load_list(false, cx);
        self.refresh_unread_counts(cx);
    }

    fn on_new_message(&mut self, _: &NewMessage, _: &mut Window, cx: &mut Context<Self>) {
        let draft = Draft {
            account: self.source.account.clone(),
            ..Default::default()
        };
        self.compose(draft, cx);
    }

    fn on_reply(&mut self, _: &Reply, _: &mut Window, cx: &mut Context<Self>) {
        self.reply(false, cx);
    }

    fn on_reply_all(&mut self, _: &ReplyAll, _: &mut Window, cx: &mut Context<Self>) {
        self.reply(true, cx);
    }

    fn on_forward(&mut self, _: &Forward, _: &mut Window, cx: &mut Context<Self>) {
        self.forward(cx);
    }

    fn on_find(&mut self, _: &FindMessages, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    /// Mail's File ▸ Open: the selected message in its own window.
    fn open_in_window(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected.and_then(|i| self.rows.get(i)) {
            crate::message_window::open(self.accounts.clone(), row.account.clone(), row.summary.clone(), cx);
        }
    }

    // ----- rendering -------------------------------------------------------

    fn source_title(&self) -> SharedString {
        if !self.query.is_empty() {
            return tr::SEARCH_RESULTS.into();
        }
        match (&self.source.account, self.source.mailbox) {
            (None, Mailbox::Inbox) => tr::ALL_INBOXES.into(),
            (_, mailbox) => mailbox.title().into(),
        }
    }

    fn source_subtitle(&self) -> SharedString {
        if self.pending > 0 && self.rows.is_empty() {
            return tr::CHECKING.into();
        }
        let account = self
            .source
            .account
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| &a.id == id))
            .map(|a| a.title());
        let unread = self.rows.iter().filter(|r| r.summary.unread).count() as u64;
        let total = self.estimates.values().sum::<u64>().max(self.rows.len() as u64);
        let counts = tr::message_count(total, unread);
        match account {
            Some(name) if self.query.is_empty() => format!("{name} — {counts}").into(),
            _ => counts.into(),
        }
    }

    fn render_sidebar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let active = window.is_window_active();
        let mut sections: Vec<AnyElement> = Vec::new();

        let total_unread: u64 = self.unread_counts.values().sum();
        let favourites = [
            (Source::all(Mailbox::Inbox), tr::ALL_INBOXES, Some(total_unread)),
            (Source::all(Mailbox::Flagged), tr::FLAGGED, None),
            (Source::all(Mailbox::Drafts), tr::DRAFTS, None),
            (Source::all(Mailbox::Sent), tr::SENT, None),
        ];
        sections.push(self.render_section(
            tr::FAVORITES.into(),
            favourites
                .into_iter()
                .map(|(source, label, count)| {
                    let icon = source.mailbox.icon();
                    (source, SharedString::from(label), icon, count)
                })
                .collect(),
            cx,
        ));

        for account in &self.accounts {
            let rows = Mailbox::SIDEBAR
                .iter()
                .map(|&mailbox| {
                    let count = (mailbox == Mailbox::Inbox)
                        .then(|| self.unread_counts.get(&account.id).copied())
                        .flatten();
                    (
                        Source {
                            account: Some(account.id.clone()),
                            mailbox,
                        },
                        SharedString::from(mailbox.title()),
                        mailbox.icon(),
                        count,
                    )
                })
                .collect();
            sections.push(self.render_section(account.title(), rows, cx));
        }

        div()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .p(px(8.))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(16.))
                    .bg(theme.sidebar)
                    .border_1()
                    .border_color(theme.sidebar_border)
                    .shadow_md()
                    .overflow_hidden()
                    .child(
                        drag_region(
                            div()
                                .id("sidebar-titlebar")
                                .h(px(TOOLBAR_HEIGHT - 8.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pl(px(14.))
                                .pr(px(6.)),
                        )
                        .child(traffic_lights(active, cx))
                        .child(
                            div()
                                .flex()
                                .child(
                                    ToolButton::new("open-settings", "icons/settings.svg")
                                        .tooltip(tr::SETTINGS_TOOLTIP)
                                        .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)))
                                        .render(cx),
                                )
                                .child(
                                    ToolButton::new("toggle-sidebar", "icons/panel-left.svg")
                                        .tooltip(tr::HIDE_SIDEBAR)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sidebar_visible = Some(false);
                                            cx.notify();
                                        }))
                                        .render(cx),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .id("sidebar-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .px(px(10.))
                            .pb(px(12.))
                            .children(sections),
                    )
                    .child(
                        div()
                            .id("add-account")
                            .flex_none()
                            .h(px(36.))
                            .mx(px(10.))
                            .mb(px(6.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.hover))
                            .text_size(px(13.))
                            .text_color(theme.secondary_label)
                            .child(icon("icons/circle-plus.svg", px(16.), theme.secondary_label))
                            .child(tr::ADD_ACCOUNT)
                            .on_click(cx.listener(|this, _, window, cx| this.show_setup(false, window, cx))),
                    ),
            )
    }

    fn render_section(
        &self,
        title: SharedString,
        rows: Vec<(Source, SharedString, &'static str, Option<u64>)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let collapsed = self.collapsed_sections.contains(&title);
        let toggle_title = title.clone();
        let header = section_header(
            SharedString::from(format!("section-{title}")),
            title.clone(),
            collapsed,
            cx,
            cx.listener(move |this, _, _, cx| {
                if let Some(i) = this.collapsed_sections.iter().position(|t| *t == toggle_title) {
                    this.collapsed_sections.remove(i);
                } else {
                    this.collapsed_sections.push(toggle_title.clone());
                }
                cx.notify();
            }),
        );
        let items: Vec<AnyElement> = if collapsed {
            Vec::new()
        } else {
            rows.into_iter()
                .enumerate()
                .map(|(i, (source, label, icon_path, count))| {
                    let selected = self.source == source && self.query.is_empty();
                    SidebarItem::new(SharedString::from(format!("{title}-{i}")), icon_path, label)
                        .count(count.filter(|c| *c > 0))
                        .selected(selected)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_source(source.clone(), cx);
                        }))
                        .render(cx)
                })
                .collect()
        };
        div().child(header).children(items).into_any_element()
    }

    fn render_toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let has_selection = self.selected.is_some();
        let has_accounts = !self.accounts.is_empty();
        let flagged = self
            .selected
            .and_then(|i| self.rows.get(i))
            .is_some_and(|r| r.summary.flagged);
        let tool = |id: &'static str, icon: &'static str, label: &'static str, enabled: bool| {
            ToolButton::new(id, icon).tooltip(label).disabled(!enabled)
        };
        drag_region(
            div()
                .id("toolbar")
                .h(px(TOOLBAR_HEIGHT))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.)),
        )
        .when(!self.sidebar_shown && !self.sidebar_anim.is_running(), |bar| {
            bar.child(traffic_lights(window.is_window_active(), cx)).child(
                ToolButton::new("show-sidebar", "icons/panel-left.svg")
                    .tooltip(tr::SHOW_SIDEBAR)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_visible = Some(true);
                        cx.notify();
                    }))
                    .render(cx),
            )
        })
        .child(
            div()
                .w(px(self.list_width - if self.sidebar_shown { 110. } else { 210. }))
                .min_w(px(90.))
                .flex_shrink(1.)
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.label)
                        .truncate()
                        .child(self.source_title()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .when(self.pending > 0, |s| {
                            s.child(spinner(px(10.), theme.secondary_label))
                        })
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.secondary_label)
                                .truncate()
                                .child(self.source_subtitle()),
                        ),
                ),
        )
        .child(capsule(
            &theme,
            vec![
                tool("get-mail", "icons/mail.svg", tr::GET_MAIL, has_accounts && self.pending == 0)
                    .on_click(cx.listener(|this, _, window, cx| this.on_get_mail(&GetMail, window, cx)))
                    .render(cx),
                tool("compose", "icons/square-pen.svg", tr::NEW_MESSAGE, has_accounts)
                    .on_click(cx.listener(|this, _, window, cx| this.on_new_message(&NewMessage, window, cx)))
                    .render(cx),
            ],
        ))
        .child(div().flex_1())
        .child(capsule(
            &theme,
            vec![
                tool("archive", "icons/archive.svg", tr::ARCHIVE_ACTION, has_selection)
                    .on_click(cx.listener(|this, _, _, cx| this.act("archive", cx)))
                    .render(cx),
                tool("trash", "icons/trash.svg", tr::DELETE, has_selection)
                    .on_click(cx.listener(|this, _, _, cx| this.act("trash", cx)))
                    .render(cx),
            ]
            .into_iter()
            .chain((!self.narrow).then(|| {
                tool("junk", "icons/mail-x.svg", tr::JUNK_ACTION, has_selection)
                    .on_click(cx.listener(|this, _, _, cx| this.act("spam", cx)))
                    .render(cx)
            }))
            .collect(),
        ))
        .child(capsule(
            &theme,
            vec![
                tool("reply", "icons/reply.svg", tr::REPLY, has_selection)
                    .on_click(cx.listener(|this, _, _, cx| this.reply(false, cx)))
                    .render(cx),
            ]
            .into_iter()
            .chain((!self.narrow).then(|| {
                vec![
                    tool("reply-all", "icons/reply-all.svg", tr::REPLY_ALL, has_selection)
                        .on_click(cx.listener(|this, _, _, cx| this.reply(true, cx)))
                        .render(cx),
                    tool("forward", "icons/forward.svg", tr::FORWARD, has_selection)
                        .on_click(cx.listener(|this, _, _, cx| this.forward(cx)))
                        .render(cx),
                ]
            }).into_iter().flatten())
            .collect(),
        ))
        .child(capsule(
            &theme,
            vec![
                tool("flag", "icons/flag.svg", tr::FLAG, has_selection)
                    .active(flagged)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.act(if flagged { "unstar" } else { "star" }, cx)
                    }))
                    .render(cx),
            ],
        ))
        .child(
            // The field takes its own presses; they never move the window.
            div()
                .w(px(if self.narrow { 150. } else { 220. }))
                .min_w(px(110.))
                .flex_shrink(1.)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(TextField::new(&self.search).style(FieldStyle::Search)),
        )
    }

    fn render_list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let focused = self.focus.is_focused(window);
        if self.rows.is_empty() {
            let (message, busy): (SharedString, bool) = if self.pending > 0 {
                (tr::CHECKING.into(), true)
            } else if let Some(error) = &self.error {
                (tr::list_failed(error).into(), false)
            } else if !self.query.is_empty() {
                (tr::NO_RESULTS.into(), false)
            } else {
                (tr::NO_MESSAGES.into(), false)
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(8.))
                .items_center()
                .justify_center()
                .px(px(24.))
                .text_size(px(13.))
                .text_color(theme.secondary_label)
                .when(busy, |s| s.child(spinner(px(18.), theme.secondary_label)))
                .child(message)
                .into_any_element();
        }
        let selected = self.selected;
        uniform_list(
            "messages",
            self.rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                range
                    .map(|i| this.render_row(i, selected == Some(i), focused, window, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .into_any_element()
    }

    fn row_height(&self) -> f32 {
        if self.rows.iter().any(|r| !r.summary.snippet.trim().is_empty()) {
            ROW_HEIGHT
        } else {
            COMPACT_ROW_HEIGHT
        }
    }

    fn render_row(
        &self,
        index: usize,
        selected: bool,
        focused: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let row = &self.rows[index];
        let m = &row.summary;
        // Motion: entrance, new mail, leaving, closing a gap.
        let mut opacity = 1.;
        let (mut dx, mut dy) = (0., 0.);
        if let Some(anim) = &self.list_anim {
            let delay = Duration::from_millis(16 * index.min(16) as u64);
            let t = anim.window(delay, Duration::from_millis(240), window);
            opacity *= t;
            dy += 10. * (1. - t);
        }
        if self.fresh.contains(&m.id) {
            let t = self.fresh_anim.get(window);
            opacity *= t;
            dx -= 16. * (1. - t);
        }
        if let Some(anim) = self.leaving.get(&m.id) {
            let t = anim.get(window);
            opacity *= 1. - t;
            dx -= 48. * t;
        }
        if let Some((from, anim)) = &self.shift
            && index >= *from
        {
            dy += self.row_height() * (1. - anim.get(window));
        }
        let on_selection = selected && focused;
        let (primary, secondary) = if on_selection {
            (theme.on_accent, theme.on_accent.opacity(0.82))
        } else {
            (theme.label, theme.secondary_label)
        };
        let fill = match (selected, focused) {
            (false, _) => None,
            (true, true) => Some(theme.selection),
            (true, false) => Some(theme.selection_unfocused),
        };
        // Mail hides the hairline next to the selection.
        let separator = !selected && self.selected != Some(index + 1);
        div()
            .id(("row", index))
            .h(px(self.row_height()))
            .px(px(8.))
            .py(px(2.))
            .child(
                div()
                    .size_full()
                    .relative()
                    .left(px(dx))
                    .top(px(dy))
                    .opacity(opacity)
                    .flex()
                    .rounded(px(8.))
                    .when_some(fill, |s, fill| s.bg(fill))
                    .child(
                        // The gutter: unread dot.
                        div()
                            .w(px(18.))
                            .flex_none()
                            .flex()
                            .justify_center()
                            .pt(px(15.))
                            .when(m.unread, |s| {
                                s.child(
                                    div()
                                        .size(px(9.))
                                        .rounded_full()
                                        .bg(if on_selection { theme.on_accent } else { theme.unread }),
                                )
                            }),
                    )
                    .child(div().pt(px(10.)).child(avatar_or_photo(
                        m.from.initials(),
                        crate::photos::photo(&m.from.email, cx),
                        px(30.),
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .pl(px(10.))
                            .pr(px(10.))
                            .pt(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(primary)
                                            .child(m.from.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(12.))
                                            .text_color(secondary)
                                            .child(m.list_date()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(13.))
                                            .text_color(primary)
                                            .child(m.subject.clone()),
                                    )
                                    .when(m.has_attachments, |s| {
                                        s.child(icon("icons/paperclip.svg", px(12.), secondary))
                                    })
                                    .when(m.flagged, |s| {
                                        s.child(icon(
                                            "icons/flag.svg",
                                            px(12.),
                                            if on_selection { primary } else { theme.flags.orange },
                                        ))
                                    })
                                    .when(m.thread_count > 1, |s| {
                                        s.child(
                                            div()
                                                .flex_none()
                                                .flex()
                                                .items_center()
                                                .text_size(px(11.))
                                                .text_color(secondary)
                                                .child(m.thread_count.to_string())
                                                .child(icon("icons/chevron-right.svg", px(10.), secondary)),
                                        )
                                    }),
                            )
                            .when(!m.snippet.trim().is_empty(), |s| {
                                s.child(
                                    div()
                                        .text_size(px(12.5))
                                        .line_height(px(17.))
                                        .text_color(secondary)
                                        .line_clamp(2)
                                        .child(m.snippet.clone()),
                                )
                            }),
                    )
                    .when(separator, |s| {
                        s.child(
                            div()
                                .absolute()
                                .left(px(56.))
                                .right(px(2.))
                                .bottom(px(-2.))
                                .h(px(1.))
                                .bg(theme.separator),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.select_row(index, false, cx);
                // A double-click opens the message in its own window (Mail).
                if event.click_count() >= 2
                    && let Some(row) = this.rows.get(index)
                {
                    crate::message_window::open(
                        this.accounts.clone(),
                        row.account.clone(),
                        row.summary.clone(),
                        cx,
                    );
                }
            }))
            .into_any_element()
    }

    fn render_reader(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)) else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.))
                .text_color(theme.tertiary_label)
                .when(!self.rows.is_empty(), |s| s.child(tr::NO_SELECTION))
                .into_any_element();
        };
        let summary = self
            .message
            .as_ref()
            .and_then(|m| m.summary.clone())
            .unwrap_or_else(|| row.summary.clone());
        let to = Person::list(&summary.to);
        let cc = Person::list(&summary.cc);

        let header = div()
            .flex()
            .gap(px(12.))
            .px(px(24.))
            .pt(px(18.))
            .pb(px(14.))
            .border_b_1()
            .border_color(theme.separator)
            .child({
                let email = summary.from.email.clone();
                div()
                    .id("sender-photo")
                    .flex_none()
                    .rounded_full()
                    .cursor_pointer()
                    .when(!email.is_empty(), |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.avatar_menu = !this.avatar_menu;
                            cx.notify();
                        }))
                    })
                    .child(avatar_or_photo(
                        summary.from.initials(),
                        crate::photos::photo(&email, cx),
                        px(40.),
                    ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_none()
                                    .max_w(px(320.))
                                    .truncate()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(summary.from.name.clone()),
                            )
                            .when_some(summary.from.address_beside_name(), |s, email| {
                                s.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(theme.secondary_label)
                                        .child(email),
                                )
                            })
                            .when(self.message_loading, |s| {
                                s.child(spinner(px(12.), theme.secondary_label))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .ml_auto()
                                    .text_size(px(12.))
                                    .text_color(theme.secondary_label)
                                    .child(summary.full_date()),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(summary.subject.clone()),
                    )
                    .when(!to.is_empty(), |s| {
                        s.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.secondary_label)
                                .child(format!("{} {to}", tr::TO)),
                        )
                    })
                    .when(!cc.is_empty(), |s| {
                        s.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.secondary_label)
                                .child(format!("{} {cc}", tr::CC)),
                        )
                    }),
            );

        let accounts = self.accounts.clone();
        let on_link: crate::html::LinkHandler =
            Rc::new(move |link: &str, _window: &mut Window, cx: &mut App| {
                Self::open_link(link, &accounts, cx)
            });

        let body_t = self.body_anim.get(window);
        let body: AnyElement = if let Some(message) = &self.message {
            div()
                .relative()
                .top(px(8. * (1. - body_t)))
                .opacity(body_t)
                .flex()
                .flex_col()
                .gap(px(14.))
                .px(px(24.))
                .py(px(18.))
                .when(message.has_html, |s| {
                    let shown = message.shown(self.body_mode);
                    let index = match shown {
                        BodyMode::Reader => 0,
                        BodyMode::Original => 1,
                        BodyMode::Plain => 2,
                    };
                    let entity = cx.entity().downgrade();
                    s.child(
                        div().flex().justify_end().child(
                            Segmented::new("body-mode", [tr::MODE_READER, tr::MODE_ORIGINAL, tr::MODE_PLAIN])
                                .selected(index)
                                .position(self.mode_anim.get(window))
                                .segment_width(84.)
                                .on_select(move |i, _, cx| {
                                    let mode = [BodyMode::Reader, BodyMode::Original, BodyMode::Plain][i];
                                    let _ = entity.update(cx, |this, cx| this.set_body_mode(mode, cx));
                                })
                                .render(cx),
                        ),
                    )
                })
                .when(message.mailing_list, |s| {
                    s.child(banner(&theme, "icons/list.svg", tr::MAILING_LIST))
                })
                .when(message.encrypted, |s| {
                    s.child(crate::sealed::locked(
                        &theme,
                        &self.unlock,
                        cx.listener(|this, _, _, cx| this.decrypt(cx)),
                        cx,
                    ))
                })
                .when_some(message.opened.clone(), |s, opened| s.child(crate::sealed::opened(&theme, &opened)))
                .when(message.remote_images > 0 && !self.remote_allowed, |s| {
                    s.child(
                        banner(&theme, "icons/image-off.svg", tr::REMOTE_BLOCKED).when(!self.reader_key.is_empty(), |b| {
                            b.child(
                                PushButton::new("load-remote", tr::LOAD_REMOTE)
                                    .on_click(cx.listener(|this, _, _, cx| this.load_remote_content(cx)))
                                    .render(cx),
                            )
                        }),
                    )
                })
                .when(self.remote_loading, |s| {
                    s.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .text_color(theme.secondary_label)
                            .child(spinner(px(12.), theme.secondary_label))
                            .child(tr::LOADING_REMOTE),
                    )
                })
                .when(self.remote_failed > 0 && !self.remote_loading, |s| {
                    s.child(banner(&theme, "icons/image-off.svg", tr::REMOTE_SOME_FAILED))
                })
                .child(message.body(self.body_mode).render(on_link, crate::prefs::get(cx).zoom, cx))
                .when(!message.attachments.is_empty(), |s| {
                    s.child(div().h(px(1.)).bg(theme.separator)).child(
                        div().flex().flex_wrap().gap(px(10.)).children(
                            message.attachments.iter().map(|a| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .px(px(10.))
                                    .py(px(8.))
                                    .rounded(px(10.))
                                    .bg(theme.control)
                                    .child(icon("icons/paperclip.svg", px(14.), theme.secondary_label))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .max_w(px(220.))
                                                    .truncate()
                                                    .child(a.filename.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(theme.secondary_label)
                                                    .child(format_size(a.size)),
                                            ),
                                    )
                            }),
                        ),
                    )
                })
                .into_any_element()
        } else if let Some(error) = &self.message_error {
            div()
                .p(px(24.))
                .text_size(px(13.))
                .text_color(theme.secondary_label)
                .child(error.clone())
                .into_any_element()
        } else {
            // While the first answer is on its way, the list's preview.
            div()
                .p(px(24.))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(theme.secondary_label)
                .child(row.summary.snippet.clone())
                .into_any_element()
        };

        let email = summary.from.email.clone();
        let has_photo = crate::photos::photo(&email, cx).is_some();
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .id(SharedString::from(format!("reader-{}", row.summary.id)))
                    .size_full()
                    .overflow_y_scroll()
                    .child(header)
                    .child(body),
            )
            .when(self.avatar_menu, |s| {
                let choose = email.clone();
                let remove = email.clone();
                let weak = cx.entity().downgrade();
                let weak2 = weak.clone();
                let weak3 = weak.clone();
                let mut menu = Menu::new("photo-menu")
                    .on_dismiss(move |_, _, cx| {
                        let _ = weak3.update(cx, |this, cx| {
                            this.avatar_menu = false;
                            cx.notify();
                        });
                    })
                    .item(
                        MenuItem::new(tr::CHOOSE_PHOTO, move |_, _, cx| {
                            let email = choose.clone();
                            let _ = weak.update(cx, |this, cx| this.choose_photo(email, cx));
                        })
                        .icon("icons/image-plus.svg"),
                    );
                if has_photo {
                    menu = menu.item(
                        MenuItem::new(tr::REMOVE_PHOTO, move |_, _, cx| {
                            crate::photos::remove(&remove, cx);
                            let _ = weak2.update(cx, |this, cx| {
                                this.avatar_menu = false;
                                cx.notify();
                            });
                        })
                        .icon("icons/trash.svg")
                        .destructive(true),
                    );
                }
                s.child(
                    div()
                        .absolute()
                        .top(px(64.))
                        .left(px(24.))
                        .child(menu.render(cx))
                        .with_animation(
                            "photo-menu-in",
                            Animation::new(Duration::from_millis(130)).with_easing(ease_out_quint()),
                            |menu, delta| menu.opacity(delta).mt(px(-4. * (1. - delta))),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_setup_sheet(&self, setup: &Entity<AccountSetup>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::get(cx).clone();
        // A sheet drops from under the toolbar over a dimming window, and
        // rises back when it closes.
        let t = self.sheet_anim.get(window);
        div()
            .id("sheet-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.25 * t))
            .flex()
            .justify_center()
            .pt(px(TOOLBAR_HEIGHT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("sheet")
                    .relative()
                    .top(px(-28. * (1. - t)))
                    .opacity(t)
                    .max_h(px(620.))
                    .rounded(px(14.))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.separator)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(setup.clone()),
            )
            .into_any_element()
    }
}

/// The selection once row `removed` is gone and `len` rows remain: the
/// same message stays selected; if it was the removed one, the next (or the
/// new last) is, and must be opened.
fn selection_after_removal(selected: Option<usize>, removed: usize, len: usize) -> (Option<usize>, bool) {
    match selected {
        Some(s) if s == removed => ((len > 0).then(|| removed.min(len - 1)), true),
        Some(s) if s > removed => (Some(s - 1), false),
        other => (other, false),
    }
}


pub(crate) fn banner(theme: &Theme, icon_path: &'static str, text: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(theme.control)
        .text_size(px(12.))
        .text_color(theme.secondary_label)
        .child(icon(icon_path, px(14.), theme.secondary_label))
        .child(div().flex_1().min_w_0().child(text.into()))
}

impl Focusable for MailWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for MailWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        // The view chosen in Settings.
        let wanted = crate::prefs::get(cx).body_mode;
        if wanted != self.body_mode {
            self.body_mode = wanted;
            if let Some(message) = &self.message {
                self.mode_anim.jump(match message.shown(wanted) {
                    BodyMode::Reader => 0.,
                    BodyMode::Original => 1.,
                    BodyMode::Plain => 2.,
                });
            }
        }
        // First launch: the welcome screen is the whole window.
        if self.accounts.is_empty() {
            let content = div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    drag_region(div().id("welcome-bar").h(px(TOOLBAR_HEIGHT)).flex_none().flex().items_center().px(px(18.)))
                        .child(traffic_lights(window.is_window_active(), cx)),
                )
                .child(
                    div()
                        .id("welcome")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .justify_center()
                        .when_some(self.setup.clone(), |s, setup| s.child(setup))
                        .when(self.setup.is_none(), |s| {
                            s.items_center().child(if self.accounts_loaded {
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.secondary_label)
                                    .children(self.error.clone())
                                    .into_any_element()
                            } else {
                                spinner(px(20.), theme.secondary_label).into_any_element()
                            })
                        }),
                );
            return WindowFrame::new(content).into_any_element();
        }

        // Mail's columns at the window's width: the sidebar steps aside below
        // ~860 px (until the user asks for it), the list narrows, and the
        // toolbar keeps its most used buttons.
        let width = f32::from(window.viewport_size().width);
        self.sidebar_shown = self.sidebar_visible.unwrap_or(width >= 860.);
        let rest = width - if self.sidebar_shown { SIDEBAR_WIDTH } else { 0. };
        self.list_width = (rest * 0.42).clamp(250., LIST_WIDTH);
        self.narrow = rest < 820.;
        let target = if self.sidebar_shown { 1. } else { 0. };
        if self.sidebar_ready {
            self.sidebar_anim.set(target, Duration::from_millis(260));
        } else {
            self.sidebar_anim.jump(target);
            self.sidebar_ready = true;
        }
        let sidebar_px = self.sidebar_anim.get(window) * SIDEBAR_WIDTH;
        let error_banner = self.error.clone().filter(|_| !self.rows.is_empty());
        let content = div()
            .id("mail-window")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_select_next))
            .on_action(cx.listener(Self::on_select_previous))
            .on_action(cx.listener(Self::on_select_first))
            .on_action(cx.listener(Self::on_select_last))
            .on_action(cx.listener(Self::on_archive))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_junk))
            .on_action(cx.listener(Self::on_toggle_read))
            .on_action(cx.listener(Self::on_toggle_flag))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_get_mail))
            .on_action(cx.listener(Self::on_new_message))
            .on_action(cx.listener(Self::on_reply))
            .on_action(cx.listener(Self::on_reply_all))
            .on_action(cx.listener(Self::on_forward))
            .on_action(cx.listener(Self::on_find))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)))
            .on_action(cx.listener(|this, _: &OpenInWindow, _, cx| this.open_in_window(cx)))
            .on_action(|_: &TextBigger, _, cx| crate::prefs::update(cx, |p| p.zoom += crate::prefs::ZOOM_STEP))
            .on_action(|_: &TextSmaller, _, cx| crate::prefs::update(cx, |p| p.zoom -= crate::prefs::ZOOM_STEP))
            .on_action(|_: &TextActualSize, _, cx| crate::prefs::update(cx, |p| p.zoom = 1.))
            .on_action(|_: &UndoSend, _, cx| {
                crate::outgoing::entity(cx).update(cx, |o, cx| o.undo_latest(cx));
            })
            .size_full()
            .relative()
            .flex()
            .when(sidebar_px > 0.5, |s| {
                s.child(
                    div()
                        .w(px(sidebar_px))
                        .h_full()
                        .flex_none()
                        .overflow_hidden()
                        .child(
                            div()
                                .w(px(SIDEBAR_WIDTH))
                                .h_full()
                                .ml(px(sidebar_px - SIDEBAR_WIDTH))
                                .child(self.render_sidebar(window, cx)),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.render_toolbar(window, cx))
                    .when_some(error_banner, |s, error| {
                        s.child(
                            div()
                                .mx(px(12.))
                                .mb(px(6.))
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .text_size(px(12.))
                                .text_color(theme.secondary_label)
                                .bg(theme.control)
                                .child(tr::some_accounts_failed(&error)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .border_t_1()
                            .border_color(theme.separator)
                            .child(
                                div()
                                    .w(px(self.list_width))
                                    .flex_none()
                                    .h_full()
                                    .border_r_1()
                                    .border_color(theme.separator)
                                    .child(self.render_list(window, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .bg(theme.content)
                                    .child({
                                        let t = self.reader_anim.get(window);
                                        div()
                                            .size_full()
                                            .relative()
                                            .top(px(6. * (1. - t)))
                                            .opacity(0.35 + 0.65 * t)
                                            .child(self.render_reader(window, cx))
                                    }),
                            ),
                    ),
            )
            .children(crate::outgoing::notices(&theme, window, cx))
            .when_some(self.setup.clone(), |s, setup| {
                s.child(self.render_setup_sheet(&setup, window, cx))
            });
        WindowFrame::new(content).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::selection_after_removal;

    #[test]
    fn archiving_keeps_the_right_message_selected() {
        assert_eq!(selection_after_removal(Some(2), 2, 5), (Some(2), true), "the next message");
        assert_eq!(selection_after_removal(Some(4), 4, 4), (Some(3), true), "the last: the new last");
        assert_eq!(selection_after_removal(Some(0), 0, 0), (None, true), "the list is empty");
        assert_eq!(selection_after_removal(Some(5), 2, 9), (Some(4), false), "below: the same message");
        assert_eq!(selection_after_removal(Some(1), 2, 9), (Some(1), false), "above: unchanged");
        assert_eq!(selection_after_removal(None, 2, 9), (None, false));
    }
}
