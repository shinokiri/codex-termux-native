//! Desktop notification coalescing for `ChatWidget`.

use super::*;

impl ChatWidget {
    pub(super) fn notify(&mut self, notification: Notification) {
        if !self.app_event_tx.view_focused()
            || !notification
                .allowed_for(&self.local_settings.tui.notification_settings.notifications)
        {
            return;
        }
        if let Some(existing) = self.pending_notification.as_ref()
            && existing.priority() > notification.priority()
        {
            return;
        }
        self.pending_notification = Some(notification);
        self.request_redraw();
    }

    pub(crate) fn maybe_post_pending_notification(&mut self, tui: &mut crate::tui::Tui) {
        if let Some(notif) = self.pending_notification.take() {
            let message = if tui.uses_termux_notifications() {
                notif.termux_preview()
            } else {
                notif.display()
            };
            tui.notify(&message, self.thread_id());
        }
    }
}

#[derive(Debug)]
pub(crate) enum Notification {
    AgentTurnComplete { response: String },
    ExecApprovalRequested { subject: String },
    EditApprovalRequested { cwd: PathBuf, changes: Vec<PathBuf> },
    ElicitationRequested { server_name: String },
    PlanModePrompt { title: String },
    AsyncQuestion { title: String },
}

impl Notification {
    // The Android lock screen can expose notification text. Keep commands, paths
    // and server names out of approval previews.
    pub(crate) fn termux_preview(&self) -> String {
        match self {
            Self::AgentTurnComplete { response } => {
                Self::agent_turn_preview(response).unwrap_or_else(|| "Reply ready".to_string())
            }
            Self::PlanModePrompt { title } | Self::AsyncQuestion { title } => {
                format!("Question · {title}")
            }
            Self::ExecApprovalRequested { .. }
            | Self::EditApprovalRequested { .. }
            | Self::ElicitationRequested { .. } => {
                "Approval needed · Review the request in Codex".to_string()
            }
        }
    }

    pub(super) fn display(&self) -> String {
        match self {
            Notification::AgentTurnComplete { response } => {
                Notification::agent_turn_preview(response)
                    .unwrap_or_else(|| "Agent turn complete".to_string())
            }
            Notification::ExecApprovalRequested { subject } => {
                format!("Approval requested: {subject}")
            }
            Notification::EditApprovalRequested { cwd, changes } => {
                format!(
                    "Codex wants to edit {}",
                    if changes.len() == 1 {
                        #[allow(clippy::unwrap_used)]
                        display_path_for(changes.first().unwrap(), cwd)
                    } else {
                        format!("{} files", changes.len())
                    }
                )
            }
            Notification::ElicitationRequested { server_name } => {
                format!("Approval requested by {server_name}")
            }
            Notification::PlanModePrompt { title } => {
                format!("Plan mode prompt: {title}")
            }
            Notification::AsyncQuestion { title } => {
                format!("Question: {title}")
            }
        }
    }

    fn type_name(&self) -> &str {
        match self {
            Notification::AgentTurnComplete { .. } => "agent-turn-complete",
            Notification::ExecApprovalRequested { .. }
            | Notification::EditApprovalRequested { .. }
            | Notification::ElicitationRequested { .. } => "approval-requested",
            Notification::PlanModePrompt { .. } => "plan-mode-prompt",
            Notification::AsyncQuestion { .. } => "async-question",
        }
    }

    fn priority(&self) -> u8 {
        match self {
            Notification::AgentTurnComplete { .. } => 0,
            Notification::ExecApprovalRequested { .. }
            | Notification::EditApprovalRequested { .. }
            | Notification::ElicitationRequested { .. }
            | Notification::PlanModePrompt { .. }
            | Notification::AsyncQuestion { .. } => 1,
        }
    }

    pub(crate) fn allowed_for(&self, settings: &Notifications) -> bool {
        match settings {
            Notifications::Enabled(enabled) => *enabled,
            Notifications::Custom(allowed) => allowed.iter().any(|a| a == self.type_name()),
        }
    }

    pub(crate) fn agent_turn_preview(response: &str) -> Option<String> {
        let mut normalized = String::new();
        for part in response.split_whitespace() {
            if !normalized.is_empty() {
                normalized.push(' ');
            }
            normalized.push_str(part);
        }
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(truncate_text(trimmed, AGENT_NOTIFICATION_PREVIEW_GRAPHEMES))
        }
    }

    pub(crate) fn user_input_request_summary(
        questions: &[codex_app_server_protocol::ToolRequestUserInputQuestion],
    ) -> Option<String> {
        let first_question = questions.first()?;
        let summary = if first_question.header.trim().is_empty() {
            first_question.question.trim()
        } else {
            first_question.header.trim()
        };
        if summary.is_empty() {
            None
        } else {
            Some(truncate_text(summary, /*max_graphemes*/ 30))
        }
    }
}

const AGENT_NOTIFICATION_PREVIEW_GRAPHEMES: usize = 200;

#[cfg(test)]
mod tests {
    use super::Notification;
    use pretty_assertions::assert_eq;

    #[test]
    fn termux_preview_covers_live_notifications_and_redacts_approvals() {
        let reply = Notification::AgentTurnComplete {
            response: "Tests\n passed".to_string(),
        };
        assert_eq!(reply.termux_preview(), "Tests passed");
        let empty = Notification::AgentTurnComplete {
            response: "  ".to_string(),
        };
        assert_eq!(empty.termux_preview(), "Reply ready");
        for question in [
            Notification::AsyncQuestion {
                title: "继续吗？".into(),
            },
            Notification::PlanModePrompt {
                title: "继续吗？".into(),
            },
        ] {
            assert_eq!(question.termux_preview(), "Question · 继续吗？");
        }
        for request in [
            Notification::ExecApprovalRequested {
                subject: "private command".into(),
            },
            Notification::EditApprovalRequested {
                cwd: "/".into(),
                changes: vec!["private file".into()],
            },
            Notification::ElicitationRequested {
                server_name: "private server".into(),
            },
        ] {
            assert_eq!(
                request.termux_preview(),
                "Approval needed · Review the request in Codex"
            );
        }
    }
}
