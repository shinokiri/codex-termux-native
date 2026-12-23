//! Live Termux alerts for conversations that have no visible widget.
//! Observe incoming events before routing. Replaying a stored view must never post an alert.

use super::App;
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
use codex_app_server_protocol::ThreadItemPayload;
use codex_app_server_protocol::TurnStatus;
use codex_protocol::ThreadId;
use codex_protocol::models::MessagePhase;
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
}

impl BackgroundNotifications {
    pub(super) fn observe(&mut self, app: &App, tui: &mut Tui, event: &AppServerSessionEvent) {
        let settings = &app.local_settings.tui.notification_settings.notifications;
        if matches!(settings, codex_config::types::Notifications::Enabled(false)) {
            self.previews.clear();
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
        if notification.allowed_for(settings) {
            // Look up the sender, never the selected conversation. Overview metadata
            // is keyed by id alone, so verify its owner before using it as a fallback.
            let name = app
                .thread_views
                .get(key)
                .and_then(|view| view.chat_widget.thread_name())
                .or_else(|| {
                    if app.thread_backend_id(key.thread_id) == Some(key.backend_id) {
                        app.threads.overview.listed(key.thread_id)?.name.clone()
                    } else {
                        None
                    }
                });
            tui.notify_background_thread(
                &notification.termux_preview(),
                notification.context(Some(key.thread_id), name),
            );
        }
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
                        if matches!(phase, None | Some(MessagePhase::FinalAnswer))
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
                    if done.turn.status != TurnStatus::Completed {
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
                ServerNotification::ThreadClosed(closed) => {
                    if let Ok(id) = ThreadId::from_string(&closed.thread_id) {
                        self.previews.retain(|(key, _, _)| *key != owner.thread(id));
                    }
                    return None;
                }
                _ => return None,
            },
            AppServerEvent::Disconnected { .. } | AppServerEvent::Lagged { .. } => {
                self.previews.retain(|(key, _, _)| key.backend_id != owner);
                return None;
            }
            _ => return None,
        };
        // The visible conversation handles its own queue, focus and interaction policy.
        (visible != Some(alert.0)).then_some(alert)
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
