//! Live Termux alerts for the displayed conversation and background threads.
//! Observe incoming events before routing. Replaying a stored view must never post an alert.

use super::App;
use super::agents_overview_view::is_subagent;
use super::app_server_event_targets::server_request_thread_id;
use crate::app_server_session::AppServerSessionEvent;
use crate::backend_id::ThreadKey;
use crate::chatwidget::Notification;
use crate::chatwidget::final_agent_message;
use crate::git_action_directives::parse_assistant_markdown;
use crate::text_formatting::truncate_text;
use crate::tui::Tui;
use codex_app_server_client::AppServerEvent;
use codex_app_server_protocol::ServerNotification;
use codex_app_server_protocol::ServerRequest;
use codex_app_server_protocol::Thread;
use codex_app_server_protocol::ThreadItemPayload;
use codex_app_server_protocol::TurnStatus;
use codex_protocol::ThreadId;
use codex_protocol::models::MessagePhase;
use std::collections::HashSet;
use std::collections::VecDeque;
use std::path::Path;

enum LastMessage {
    Reply(String),
    Question,
}

#[derive(Default)]
pub(super) struct BackgroundNotifications {
    // TurnCompleted can omit the items. Keep only a short preview per live conversation.
    previews: VecDeque<(ThreadKey, String, LastMessage)>,
    // Ephemeral workers may never enter the overview. Remember only their keys.
    subagents: HashSet<ThreadKey>,
}

impl App {
    fn termux_listed_thread(&self, key: ThreadKey) -> Option<&Thread> {
        // Overview metadata is keyed by id alone. Check its owner first.
        if self.thread_backend_id(key.thread_id) == Some(key.backend_id) {
            self.threads.overview.listed(key.thread_id)
        } else {
            None
        }
    }

    // A resumed worker can have a view or overview entry without ThreadStarted.
    fn termux_subagent_reply(&self, key: ThreadKey, notification: &Notification) -> bool {
        matches!(notification, Notification::AgentTurnComplete { .. })
            && (self.termux_listed_thread(key).is_some_and(is_subagent)
                || self
                    .thread_views
                    .get(key)
                    .and_then(|view| view.task_root)
                    .is_some_and(|root| root != key))
    }

    // The visible widget has its own queue. Keep requests intact even if the
    // user is looking at a worker when they put Termux in the background.
    pub(super) fn post_pending_chat_notification(&mut self, tui: &mut Tui) {
        if let Some(notification) = &self.chat_widget.pending_notification
            && tui.uses_termux_notifications()
            && let Some(key) = self.thread_views.current_key()
            && self.termux_subagent_reply(key, notification)
        {
            self.chat_widget.pending_notification = None;
            return;
        }
        self.chat_widget.maybe_post_pending_notification(tui);
    }
}

impl BackgroundNotifications {
    pub(super) fn observe(&mut self, app: &App, tui: &mut Tui, event: &AppServerSessionEvent) {
        let settings = &app.local_settings.tui.notification_settings.notifications;
        if matches!(settings, codex_config::types::Notifications::Enabled(false)) {
            self.previews.clear();
            self.subagents.clear();
            return;
        }
        let visible = if app.agents_overview_has_focus() {
            None
        } else {
            app.thread_views.current_key()
        };
        let Some((key, notification)) =
            self.background_alert(event, visible, app.config.cwd.as_path())
        else {
            return;
        };
        // Internal title generation also emits regular turn events on this connection.
        if app
            .threads
            .temporary_structured_requests
            .contains_key(&key.thread_id)
            || app.threads.abandoned_side_threads.contains(&key.thread_id)
            || app.threads.overview.hidden_threads.contains(&key.thread_id)
        {
            return;
        }
        if !notification.allowed_for(settings) || app.termux_subagent_reply(key, &notification) {
            return;
        }
        let name = app
            .thread_views
            .get(key)
            .and_then(|view| view.chat_widget.thread_name())
            .or_else(|| app.termux_listed_thread(key)?.name.clone());
        tui.notify_background_thread(
            &notification.termux_preview(),
            notification.context(Some(key.thread_id), name),
        );
    }

    fn background_alert(
        &mut self,
        event: &AppServerSessionEvent,
        visible: Option<ThreadKey>,
        cwd: &Path,
    ) -> Option<(ThreadKey, Notification)> {
        let owner = event.backend_id;
        let alert = match &event.event {
            AppServerEvent::ServerRequest(request) => {
                let id = server_request_thread_id(request)?;
                let alert = match request.as_ref() {
                    ServerRequest::ToolRequestUserInput { params, .. } => {
                        Notification::PlanModePrompt {
                            title: Notification::termux_input_title(&params.questions),
                        }
                    }
                    ServerRequest::CommandExecutionRequestApproval { .. }
                    | ServerRequest::FileChangeRequestApproval { .. }
                    | ServerRequest::PermissionsRequestApproval { .. }
                    | ServerRequest::McpServerElicitationRequest { .. } => {
                        // No command, file path, or server name in a lock-screen preview.
                        Notification::ExecApprovalRequested {
                            subject: String::new(),
                        }
                    }
                    _ => return None,
                };
                (owner.thread(id), alert)
            }
            AppServerEvent::ServerNotification(notification) => match notification.as_ref() {
                ServerNotification::ThreadStarted(started) => {
                    let id = ThreadId::from_string(&started.thread.id).ok()?;
                    let key = owner.thread(id);
                    self.forget(key);
                    if is_subagent(&started.thread) {
                        self.subagents.insert(key);
                    }
                    return None;
                }
                ServerNotification::ItemCompleted(item) => {
                    let ThreadItemPayload::AgentMessage {
                        phase,
                        questions,
                        moderation: None,
                        ..
                    } = &item.item.payload
                    else {
                        return None;
                    };
                    let id = ThreadId::from_string(&item.thread_id).ok()?;
                    let key = owner.thread(id);
                    if let Some(first) = questions.as_deref().and_then(|q| q.first()) {
                        self.remember(key, &item.turn_id, LastMessage::Question);
                        (
                            key,
                            Notification::AsyncQuestion {
                                title: first.title.clone(),
                            },
                        )
                    } else {
                        if !self.subagents.contains(&key)
                            && matches!(phase, None | Some(MessagePhase::FinalAnswer))
                            && let Some(preview) = reply_preview(&item.item.payload, cwd)
                        {
                            self.remember(key, &item.turn_id, LastMessage::Reply(preview));
                        }
                        return None;
                    }
                }
                ServerNotification::TurnCompleted(done) => {
                    let id = ThreadId::from_string(&done.thread_id).ok()?;
                    let key = owner.thread(id);
                    let last = self.take(key, &done.turn.id);
                    if done.turn.status != TurnStatus::Completed || self.subagents.contains(&key) {
                        return None;
                    }
                    // A summary may be the only copy of the final reply after a reconnect.
                    let summary =
                        final_agent_message(&done.turn, /*realtime_delegated*/ false)
                            .and_then(|(item, _)| reply_preview(item, cwd));
                    let response = match (summary, last) {
                        (Some(text), _) | (None, Some(LastMessage::Reply(text))) => text,
                        // An empty completion must not replace a question on the lock screen.
                        (None, Some(LastMessage::Question)) => return None,
                        (None, None) => String::new(),
                    };
                    (key, Notification::AgentTurnComplete { response })
                }
                ServerNotification::ThreadArchived(archived) => {
                    let id = ThreadId::from_string(&archived.thread_id).ok()?;
                    self.forget(owner.thread(id));
                    return None;
                }
                ServerNotification::ThreadClosed(closed) => {
                    let id = ThreadId::from_string(&closed.thread_id).ok()?;
                    self.forget(owner.thread(id));
                    return None;
                }
                ServerNotification::ThreadDeleted(deleted) => {
                    let id = ThreadId::from_string(&deleted.thread_id).ok()?;
                    self.forget(owner.thread(id));
                    return None;
                }
                _ => return None,
            },
            AppServerEvent::Disconnected { .. } | AppServerEvent::Lagged { .. } => {
                if matches!(&event.event, AppServerEvent::Disconnected { .. }) {
                    self.subagents.retain(|key| key.backend_id != owner);
                }
                self.previews.retain(|(key, _, _)| key.backend_id != owner);
                return None;
            }
            _ => return None,
        };
        // The visible conversation handles its own queue, focus and interaction policy.
        (visible != Some(alert.0)).then_some(alert)
    }

    fn forget(&mut self, key: ThreadKey) {
        self.subagents.remove(&key);
        self.previews.retain(|(other, _, _)| *other != key);
    }

    fn remember(&mut self, key: ThreadKey, turn: &str, preview: LastMessage) {
        self.previews.retain(|(other, _, _)| *other != key);
        self.previews.push_front((key, turn.to_string(), preview));
        self.previews.truncate(32);
    }

    fn take(&mut self, key: ThreadKey, turn: &str) -> Option<LastMessage> {
        let index = self
            .previews
            .iter()
            .position(|(k, t, _)| *k == key && t == turn)?;
        self.previews.remove(index).map(|(_, _, preview)| preview)
    }
}

fn reply_preview(item: &ThreadItemPayload, cwd: &Path) -> Option<String> {
    let ThreadItemPayload::AgentMessage {
        text,
        questions,
        moderation: None,
        ..
    } = item
    else {
        return None;
    };
    if questions
        .as_ref()
        .is_some_and(|questions| !questions.is_empty())
    {
        return None;
    }
    let message = parse_assistant_markdown(text, cwd);
    let body = message.visible_markdown.trim();
    (!body.is_empty()).then(|| truncate_text(body, /*max_graphemes*/ 4096))
}

#[cfg(test)]
#[path = "termux_notifications_tests.rs"]
mod tests;
