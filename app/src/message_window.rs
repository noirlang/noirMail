//! A message in its own window, as Mail opens one on a double-click.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    App, AppContext, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Task, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div,
    prelude::FluentBuilder, px, size,
};
use noir_ui::{PushButton, Segmented, Theme, Tween, WindowFrame, avatar_or_photo, drag_region, spinner, traffic_lights};
use serde_json::json;

use crate::backend::Backend;
use crate::model::{Account, BodyMode, MessageSummary, OpenMessage};
use crate::tr;

pub struct MessageWindow {
    accounts: Vec<Account>,
    account: SharedString,
    summary: MessageSummary,
    /// `reader.open`'s answer, re-rendered as remote pictures arrive.
    value: Option<serde_json::Value>,
    reader_key: String,
    remote_allowed: bool,
    remote_loading: bool,
    remote_failed: usize,
    unlock: crate::sealed::Unlock,
    message: Option<OpenMessage>,
    error: Option<SharedString>,
    body_mode: BodyMode,
    mode_anim: Tween,
    body_anim: Tween,
    _load: Task<()>,
}

pub fn open(accounts: Vec<Account>, account: SharedString, summary: MessageSummary, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(760.), px(680.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(summary.subject.clone()),
            appears_transparent: true,
            traffic_light_position: Some(gpui_kit::point(px(16.), px(14.))),
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(420.), px(320.))),
        app_id: Some("tr.noirlang.noirmail".into()),
        kind: gpui_kit::WindowKind::Floating,
        ..Default::default()
    };
    let opening = cx.open_window(options, move |_, cx| {
        cx.new(|cx| MessageWindow::new(accounts, account, summary, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = opening.await {
            log::warn!("message window: {error:#}");
        }
    })
    .detach();
}

impl MessageWindow {
    fn new(accounts: Vec<Account>, account: SharedString, summary: MessageSummary, cx: &mut Context<Self>) -> Self {
        let backend = Backend::global(cx);
        let id = summary.id.clone();
        let for_task = account.clone();
        let load = cx.spawn(async move |this, cx| {
            let account = for_task;
            let now = chrono::Utc::now().timestamp_millis();
            let result = backend
                .request(
                    "reader.open",
                    json!({"accountId": account, "id": id,
                           "requestId": format!("noir-window-{now}"), "cacheOnly": false, "now": now,
                           "options": {"allowRemoteImages": false, "remoteImageData": null,
                                       "withReader": true, "maxImages": 256, "keepColors": true}}),
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                match result.as_ref().ok().and_then(OpenMessage::parse) {
                    Some(message) => {
                        if let Ok(value) = &result {
                            if value["hasHtml"] == true {
                                this.reader_key = value["readerKey"].as_str().unwrap_or("").to_owned();
                            }
                            this.value = Some(value.clone());
                        }
                        this.message = Some(message);
                        this.body_anim = Tween::play(Duration::from_millis(220));
                    }
                    None => {
                        this.error = Some(match result {
                            Err(error) => tr::message_failed(&error.0).into(),
                            Ok(_) => tr::message_failed("empty").into(),
                        })
                    }
                }
                cx.notify();
            });
        });
        Self {
            accounts,
            account,
            summary,
            value: None,
            reader_key: String::new(),
            remote_allowed: false,
            remote_loading: false,
            remote_failed: 0,
            unlock: crate::sealed::Unlock::default(),
            message: None,
            error: None,
            body_mode: crate::prefs::get(cx).body_mode,
            mode_anim: Tween::new(1.),
            body_anim: Tween::new(0.),
            _load: load,
        }
    }

    /// The user allowed this message's remote pictures (for this window).
    fn load_remote_content(&mut self, cx: &mut Context<Self>) {
        if self.remote_allowed || self.reader_key.is_empty() {
            return;
        }
        self.remote_allowed = true;
        self.remote_loading = true;
        self.remote_failed = 0;
        cx.notify();
        let backend = Backend::global(cx);
        let (account, id, key) = (self.account.clone(), self.summary.id.clone(), self.reader_key.clone());
        cx.spawn(async move |this, cx| {
            let failed = crate::remote::load(&backend, &account, &id, &key, |rendered| {
                this.update(cx, |this, cx| {
                    if let Some(rendered) = rendered
                        && let Some(value) = this.value.as_mut()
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
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.remote_loading = false;
                match failed {
                    Some(failed) => this.remote_failed = failed,
                    None => this.remote_allowed = false,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The user asked to decrypt this message.
    fn decrypt(&mut self, cx: &mut Context<Self>) {
        if self.unlock.busy {
            return;
        }
        self.unlock = crate::sealed::Unlock { busy: true, ..Default::default() };
        cx.notify();
        let backend = Backend::global(cx);
        let params = crate::sealed::params(&self.account, &self.summary.id);
        cx.spawn(async move |this, cx| {
            let result = backend.request("reader.decrypt", params).await;
            let _ = this.update(cx, |this, cx| {
                this.unlock.busy = false;
                match result.map(|value| (OpenMessage::parse(&value), value)) {
                    Ok((Some(message), value)) => {
                        this.reader_key = if value["hasHtml"] == true {
                            value["readerKey"].as_str().unwrap_or("").to_owned()
                        } else {
                            String::new()
                        };
                        this.value = Some(value);
                        this.message = Some(message);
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

    fn set_mode(&mut self, mode: BodyMode, cx: &mut Context<Self>) {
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
        cx.notify();
    }
}

impl Render for MessageWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let summary = self
            .message
            .as_ref()
            .and_then(|m| m.summary.clone())
            .unwrap_or_else(|| self.summary.clone());
        window.set_window_title(&summary.subject);
        let to = crate::model::Person::list(&summary.to);
        let cc = crate::model::Person::list(&summary.cc);
        let accounts = self.accounts.clone();
        let on_link: crate::html::LinkHandler = Rc::new(move |link: &str, _: &mut Window, cx: &mut App| {
            crate::mail_window::MailWindow::open_link(link, &accounts, cx)
        });
        let t = self.body_anim.get(window);
        let entity = cx.entity().downgrade();
        let body = match (&self.message, &self.error) {
            (Some(message), _) => div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .px(px(24.))
                .py(px(18.))
                .relative()
                .top(px(8. * (1. - t)))
                .opacity(t)
                .when(message.has_html, |s| {
                    let index = match message.shown(self.body_mode) {
                        BodyMode::Reader => 0,
                        BodyMode::Original => 1,
                        BodyMode::Plain => 2,
                    };
                    s.child(
                        div().flex().justify_end().child(
                            Segmented::new("window-body-mode", [tr::MODE_READER, tr::MODE_ORIGINAL, tr::MODE_PLAIN])
                                .selected(index)
                                .position(self.mode_anim.get(window))
                                .segment_width(84.)
                                .on_select(move |i, _, cx| {
                                    let mode = [BodyMode::Reader, BodyMode::Original, BodyMode::Plain][i];
                                    let _ = entity.update(cx, |this, cx| this.set_mode(mode, cx));
                                })
                                .render(cx),
                        ),
                    )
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
                        crate::mail_window::banner(&theme, "icons/image-off.svg", tr::REMOTE_BLOCKED)
                            .when(!self.reader_key.is_empty(), |b| {
                                b.child(
                                    PushButton::new("window-load-remote", tr::LOAD_REMOTE)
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
                    s.child(crate::mail_window::banner(&theme, "icons/image-off.svg", tr::REMOTE_SOME_FAILED))
                })
                .child(message.body(self.body_mode).render(on_link, crate::prefs::get(cx).zoom, cx))
                .into_any_element(),
            (None, Some(error)) => div()
                .p(px(24.))
                .text_size(px(13.))
                .text_color(theme.secondary_label)
                .child(error.clone())
                .into_any_element(),
            (None, None) => div()
                .p(px(40.))
                .flex()
                .justify_center()
                .child(spinner(px(18.), theme.secondary_label))
                .into_any_element(),
        };
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                drag_region(
                    div()
                        .id("message-toolbar")
                        .h(px(44.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .px(px(14.))
                        .border_b_1()
                        .border_color(theme.separator),
                )
                .child(traffic_lights(window.is_window_active(), cx))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(summary.subject.clone()),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .px(px(24.))
                    .pt(px(16.))
                    .pb(px(14.))
                    .border_b_1()
                    .border_color(theme.separator)
                    .child(avatar_or_photo(
                        summary.from.initials(),
                        crate::photos::photo(&summary.from.email, cx),
                        px(40.),
                    ))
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
                    ),
            )
            .child(
                div()
                    .id("message-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(theme.content)
                    .child(body),
            );
        WindowFrame::new(content)
    }
}
