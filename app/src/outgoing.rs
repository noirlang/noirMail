//! Mail's sending notice. A send waits in the outbox for a few seconds
//! before it leaves (`outbox.enqueue`'s delay); the mail window shows that
//! wait as it runs down, with Geri Al, and then what became of the message.
//! Only the outbox decides: Geri Al asks it (`outbox.undo`), and the
//! message comes back to its compose window only when it says it was
//! stopped in time.

use std::time::{Duration, Instant};

use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, Global, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Task, Window, div, prelude::FluentBuilder, px, relative,
};
use noir_ui::{ButtonKind, PushButton, Theme, ToolButton, icon, spinner};
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::compose::Draft;
use crate::model::Account;
use crate::tr;

/// How long "Gönderildi" stays.
const SENT_SHOWN: Duration = Duration::from_secs(4);
/// How often a send past its time is asked after.
const POLL: Duration = Duration::from_millis(900);
const ENTER: Duration = Duration::from_millis(240);

/// One send the outbox accepted.
#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub account: String,
    pub send_id: String,
    /// When it was queued and when it leaves, in Unix milliseconds.
    pub queued_at: i64,
    pub due_at: i64,
}

impl Queued {
    /// `mail.send`'s answer: the send's ID and its outbox entry.
    pub fn parse(value: &Value) -> Option<Self> {
        let send_id = value["sendId"].as_str().filter(|s| !s.is_empty())?.to_owned();
        let account = value["accountId"].as_str().unwrap_or("").to_owned();
        let entry = value["outbox"]["entries"].as_array()?.iter().find(|e| e["id"] == send_id.as_str())?;
        if entry["state"] != "queued" {
            return None;
        }
        let queued_at = entry["queuedAt"].as_i64()?;
        let due_at = entry["dueAt"].as_i64()?.max(queued_at);
        Some(Self { account, send_id, queued_at, due_at })
    }

    /// Whole seconds left, as Mail counts them (never 0 while waiting).
    pub fn seconds_left(&self, now: i64) -> u64 {
        ((self.due_at - now).max(0) as u64).div_ceil(1000)
    }

    /// How much of the wait is left, 1 → 0.
    pub fn remaining(&self, now: i64) -> f32 {
        let total = (self.due_at - self.queued_at).max(1) as f32;
        ((self.due_at - now) as f32 / total).clamp(0., 1.)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Waiting,
    /// Geri Al was pressed; the outbox has not answered yet.
    Undoing,
    Sending,
    Sent,
    Failed(SharedString),
}

struct Send {
    queued: Queued,
    stage: Stage,
    since: Instant,
    born: Instant,
    asked: Option<Instant>,
    accounts: Vec<Account>,
    restore: Draft,
}

#[derive(Default)]
pub struct Outgoing {
    sends: Vec<Send>,
    ticker: Option<Task<()>>,
}

struct Shared(Entity<Outgoing>);
impl Global for Shared {}

pub fn init(cx: &mut App) {
    let entity = cx.new(|_| Outgoing::default());
    cx.set_global(Shared(entity));
}

pub fn entity(cx: &App) -> Entity<Outgoing> {
    cx.global::<Shared>().0.clone()
}

/// A send the outbox accepted: count it down in the mail window.
pub fn track(queued: Queued, accounts: Vec<Account>, restore: Draft, cx: &mut App) {
    entity(cx).update(cx, |this, cx| {
        let now = Instant::now();
        this.sends.push(Send { queued, stage: Stage::Waiting, since: now, born: now, asked: None, accounts, restore });
        this.run(cx);
        cx.notify();
    });
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// What an outbox entry's state means for the notice; `None` while it is
/// still on its way.
pub fn stage_of(entry: &Value) -> Option<Stage> {
    match entry["state"].as_str().unwrap_or("") {
        "queued" | "sending" => None,
        "sent" => Some(Stage::Sent),
        "cancelled" => Some(Stage::Failed(tr::SEND_CANCELLED.into())),
        _ => Some(Stage::Failed(tr::send_failed(entry["error"].as_str().unwrap_or("outbox_delivery_unknown")).into())),
    }
}

impl Outgoing {
    fn run(&mut self, cx: &mut Context<Self>) {
        if self.ticker.is_some() {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let alive = this.update(cx, |this, cx| this.tick(cx)).unwrap_or(false);
                if !alive {
                    break;
                }
            }
        }));
    }

    /// Advances every send; false once there is nothing left to watch.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let ms = now_ms();
        self.sends.retain(|s| !(s.stage == Stage::Sent && now.duration_since(s.since) >= SENT_SHOWN));
        for index in 0..self.sends.len() {
            let send = &mut self.sends[index];
            if send.stage == Stage::Waiting && ms >= send.queued.due_at {
                send.stage = Stage::Sending;
                send.since = now;
            }
            let due = matches!(send.stage, Stage::Sending)
                && send.asked.is_none_or(|t| now.duration_since(t) >= POLL);
            if due {
                send.asked = Some(now);
                Self::ask(send.queued.clone(), cx);
            }
        }
        cx.notify();
        if self.sends.is_empty() {
            self.ticker = None;
            return false;
        }
        true
    }

    fn ask(queued: Queued, cx: &mut Context<Self>) {
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let answer = backend
                .request("outbox.snapshot", json!({"accountId": queued.account, "sendId": queued.send_id}))
                .await;
            let Ok(snapshot) = answer else { return };
            let entry = snapshot["entries"].as_array().and_then(|l| l.iter().find(|e| e["id"] == queued.send_id.as_str()));
            let _ = this.update(cx, |this, cx| {
                // Finished and put away elsewhere: nothing is claimed for it.
                let Some(entry) = entry else {
                    this.sends.retain(|s| s.queued != queued);
                    cx.notify();
                    return;
                };
                let Some(stage) = stage_of(entry) else { return };
                if let Some(send) = this.sends.iter_mut().find(|s| s.queued == queued)
                    && matches!(send.stage, Stage::Sending)
                {
                    send.stage = stage;
                    send.since = Instant::now();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Geri Al for the newest send still waiting; false when there is none.
    pub fn undo_latest(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.sends.iter().rposition(|s| s.stage == Stage::Waiting) else {
            return false;
        };
        self.undo(index, cx);
        true
    }

    fn undo(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(send) = self.sends.get_mut(index) else { return };
        if send.stage != Stage::Waiting {
            return;
        }
        send.stage = Stage::Undoing;
        let queued = send.queued.clone();
        cx.notify();
        let backend = Backend::global(cx);
        cx.spawn(async move |this, cx| {
            let answer = backend
                .request("outbox.undo", json!({"accountId": queued.account, "sendId": queued.send_id}))
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(index) = this.sends.iter().position(|s| s.queued == queued) else { return };
                match answer {
                    // Stopped in time: the message is a draft again.
                    Ok(_) => {
                        let send = this.sends.remove(index);
                        crate::compose::open(send.accounts, send.restore, cx);
                    }
                    // Too late: it is already on its way.
                    Err(_) => {
                        let send = &mut this.sends[index];
                        send.stage = Stage::Sending;
                        send.since = Instant::now();
                        send.asked = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Closes a finished notice; a failed one can reopen its message.
    fn dismiss(&mut self, index: usize, reopen: bool, cx: &mut Context<Self>) {
        if index >= self.sends.len() {
            return;
        }
        let send = self.sends.remove(index);
        if reopen {
            crate::compose::open(send.accounts, send.restore, cx);
        }
        cx.notify();
    }
}

/// The notices, at the bottom of the mail window.
pub fn notices(theme: &Theme, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let outgoing = entity(cx);
    let sends = &outgoing.read(cx).sends;
    if sends.is_empty() {
        return None;
    }
    let ms = now_ms();
    let now = Instant::now();
    let mut column = div().flex().flex_col().items_center().gap(px(8.));
    for (index, send) in sends.iter().enumerate() {
        let t = (now.duration_since(send.born).as_secs_f32() / ENTER.as_secs_f32()).min(1.);
        let enter = 1. - (1. - t).powi(3);
        if t < 1. || send.stage == Stage::Waiting {
            window.request_animation_frame();
        }
        let subject: SharedString = if send.restore.subject.trim().is_empty() {
            tr::NO_SUBJECT.into()
        } else {
            send.restore.subject.chars().take(60).collect::<String>().into()
        };
        let (lead, title, warn): (AnyElement, SharedString, bool) = match &send.stage {
            Stage::Waiting => (
                icon("icons/send.svg", px(15.), theme.accent).into_any_element(),
                tr::sending_in(send.queued.seconds_left(ms)).into(),
                false,
            ),
            Stage::Undoing => (spinner(px(14.), theme.secondary_label).into_any_element(), tr::UNDOING.into(), false),
            Stage::Sending => (spinner(px(14.), theme.secondary_label).into_any_element(), tr::SENDING.into(), false),
            Stage::Sent => (
                icon("icons/circle-check.svg", px(15.), theme.accent).into_any_element(),
                tr::SENT_DONE.into(),
                false,
            ),
            Stage::Failed(error) => {
                (icon("icons/circle-alert.svg", px(15.), theme.destructive).into_any_element(), error.clone(), true)
            }
        };
        let target = outgoing.clone();
        let card = div()
            .id(("outgoing", index))
            .w(px(420.))
            .max_w(relative(0.92))
            .rounded(px(12.))
            .bg(theme.window)
            .border_1()
            .border_color(theme.separator)
            .shadow_lg()
            .opacity(enter)
            .top(px(14. * (1. - enter)))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .py(px(10.))
                    .child(div().flex_none().child(lead))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if warn { theme.destructive } else { theme.label })
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.secondary_label)
                                    .truncate()
                                    .child(subject),
                            ),
                    )
                    .when(send.stage == Stage::Waiting, |s| {
                        let target = target.clone();
                        s.child(
                            PushButton::new(("undo-send", index), tr::UNDO_SEND)
                                .kind(ButtonKind::Default)
                                .on_click(move |_, _, cx| target.update(cx, |o, cx| o.undo(index, cx)))
                                .render(cx),
                        )
                    })
                    .when(matches!(send.stage, Stage::Failed(_)), |s| {
                        let reopen = target.clone();
                        let close = target.clone();
                        s.child(
                            PushButton::new(("reopen-send", index), tr::REOPEN_MESSAGE)
                                .kind(ButtonKind::Default)
                                .on_click(move |_, _, cx| reopen.update(cx, |o, cx| o.dismiss(index, true, cx)))
                                .render(cx),
                        )
                        .child(
                            ToolButton::new(("close-send", index), "icons/x.svg")
                                .tooltip(tr::CLOSE)
                                .on_click(move |_, _, cx| close.update(cx, |o, cx| o.dismiss(index, false, cx)))
                                .render(cx),
                        )
                    }),
            )
            // The wait, running down.
            .when(send.stage == Stage::Waiting, |s| {
                s.child(
                    div().h(px(3.)).w_full().bg(theme.control).child(
                        div().h_full().w(relative(send.queued.remaining(ms))).bg(theme.accent),
                    ),
                )
            });
        column = column.child(card);
    }
    Some(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(18.))
            .flex()
            .justify_center()
            .child(column)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_send_counts_down_like_mail() {
        let answer = json!({"accountId": "a", "sendId": "s1", "outbox": {"entries": [
            {"id": "s0", "state": "sent", "queuedAt": 0, "dueAt": 0},
            {"id": "s1", "state": "queued", "queuedAt": 1_000, "dueAt": 11_000}]}});
        let q = Queued::parse(&answer).unwrap();
        assert_eq!((q.account.as_str(), q.send_id.as_str(), q.queued_at, q.due_at), ("a", "s1", 1_000, 11_000));
        assert_eq!(q.seconds_left(1_000), 10);
        assert_eq!(q.seconds_left(1_001), 10, "rounds up: never shows 0 while waiting");
        assert_eq!(q.seconds_left(10_500), 1);
        assert_eq!(q.seconds_left(20_000), 0);
        assert_eq!(q.remaining(6_000), 0.5);
        assert_eq!(q.remaining(30_000), 0.);
    }

    #[test]
    fn only_a_waiting_entry_of_this_send_counts() {
        let sent = json!({"sendId": "s1", "outbox": {"entries": [{"id": "s1", "state": "sent", "queuedAt": 1, "dueAt": 2}]}});
        assert_eq!(Queued::parse(&sent), None);
        let other = json!({"sendId": "s1", "outbox": {"entries": [{"id": "s2", "state": "queued", "queuedAt": 1, "dueAt": 2}]}});
        assert_eq!(Queued::parse(&other), None);
        assert_eq!(Queued::parse(&json!({"outbox": {}})), None);
        // A due time before the queue time cannot make the wait negative.
        let odd = json!({"sendId": "s1", "outbox": {"entries": [{"id": "s1", "state": "queued", "queuedAt": 5, "dueAt": 1}]}});
        assert_eq!(Queued::parse(&odd).unwrap().due_at, 5);
    }

    #[test]
    fn the_outbox_alone_says_how_a_send_ended() {
        assert_eq!(stage_of(&json!({"state": "queued"})), None);
        assert_eq!(stage_of(&json!({"state": "sending"})), None);
        assert_eq!(stage_of(&json!({"state": "sent"})), Some(Stage::Sent));
        assert!(matches!(stage_of(&json!({"state": "failed", "error": "smtp_refused"})), Some(Stage::Failed(_))));
        assert!(matches!(stage_of(&json!({"state": "unknown"})), Some(Stage::Failed(_))));
        assert!(matches!(stage_of(&json!({"state": "cancelled"})), Some(Stage::Failed(_))));
        assert!(matches!(stage_of(&json!({"state": "<script>"})), Some(Stage::Failed(_))), "an unknown state is not success");
    }
}
