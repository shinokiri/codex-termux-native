//! Desktop notification coalescing for `ChatWidget`.

use super::*;
use crate::notifications::NotificationContext;
use crate::notifications::NotificationKind;
use pulldown_cmark::Event;
use pulldown_cmark::Options;
use pulldown_cmark::Parser;
use pulldown_cmark::TagEnd;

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
            let (message, name) = if tui.uses_termux_notifications() {
                (notif.termux_preview(), self.thread_name())
            } else {
                (notif.display(), None)
            };
            tui.notify(&message, notif.context(self.thread_id(), name));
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
    pub(crate) fn context(
        &self,
        thread_id: Option<ThreadId>,
        thread_name: Option<String>,
    ) -> NotificationContext {
        NotificationContext {
            thread_id,
            thread_name,
            kind: self.kind(),
        }
    }

    fn kind(&self) -> NotificationKind {
        match self {
            Self::AgentTurnComplete { .. } => NotificationKind::Reply,
            Self::PlanModePrompt { .. } | Self::AsyncQuestion { .. } => NotificationKind::Question,
            Self::ExecApprovalRequested { .. }
            | Self::EditApprovalRequested { .. }
            | Self::ElicitationRequested { .. } => NotificationKind::Approval,
        }
    }

    // The Android lock screen can expose notification text. Keep commands, paths
    // and server names out of approval previews.
    pub(crate) fn termux_preview(&self) -> String {
        match self {
            Self::AgentTurnComplete { response } => termux_plain_text(response, "Done"),
            Self::PlanModePrompt { title } | Self::AsyncQuestion { title } => {
                termux_plain_text(title, "Question")
            }
            Self::ExecApprovalRequested { .. }
            | Self::EditApprovalRequested { .. }
            | Self::ElicitationRequested { .. } => "Approval needed".to_string(),
        }
    }

    pub(crate) fn termux_input_title(
        questions: &[codex_app_server_protocol::ToolRequestUserInputQuestion],
    ) -> String {
        let Some(first) = questions.first() else {
            return String::new();
        };
        let question = first.question.trim();
        if question.is_empty() {
            first.header.trim().to_string()
        } else {
            question.to_string()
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
        u8::from(self.kind() != NotificationKind::Reply)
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

// Parse before folding lines so headings, lists and fenced code retain their boundaries.
// Bound work on the UI thread even for large pasted transcripts.
fn termux_plain_text(markdown: &str, fallback: &str) -> String {
    let input = truncate_text(markdown.trim(), /*max_graphemes*/ 4096);
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut plain = String::new();
    for event in Parser::new_ext(&input, options) {
        match event {
            Event::Text(text) | Event::Code(text) => plain.push_str(&text),
            Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::TableCell,
            ) => plain.push(' '),
            _ => {}
        }
    }
    Notification::agent_turn_preview(&plain).unwrap_or_else(|| fallback.to_string())
}

const AGENT_NOTIFICATION_PREVIEW_GRAPHEMES: usize = 200;

#[cfg(test)]
mod tests {
    use super::Notification;
    use super::NotificationKind;
    use super::termux_plain_text;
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
        assert_eq!(empty.termux_preview(), "Done");
        assert_eq!(reply.kind(), NotificationKind::Reply);
        for question in [
            Notification::AsyncQuestion {
                title: "继续吗？".into(),
            },
            Notification::PlanModePrompt {
                title: "继续吗？".into(),
            },
        ] {
            assert_eq!(question.termux_preview(), "继续吗？");
            assert_eq!(question.kind(), NotificationKind::Question);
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
            assert_eq!(request.termux_preview(), "Approval needed");
            assert_eq!(request.kind(), NotificationKind::Approval);
        }
    }

    #[test]
    fn termux_markdown_preserves_code_and_literal_punctuation() {
        for (markdown, expected) in [
            (
                "# **完成**\n\n- 运行 `codex update --prune`\n- [说明](https://example.org)",
                "完成 运行 codex update --prune 说明",
            ),
            (
                "查看 `src/a_b.rs` 的 *结果* 吗？",
                "查看 src/a_b.rs 的 结果 吗？",
            ),
            (
                "snake_case / a * b / `**literal**`",
                "snake_case / a * b / **literal**",
            ),
            ("```sh\necho ok\n```\n\nDone", "echo ok Done"),
            ("---", "Done"),
        ] {
            assert_eq!(termux_plain_text(markdown, "Done"), expected);
        }
    }
}
