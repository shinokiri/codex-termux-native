use super::*;
use crate::backend_id::BackendId;
use codex_app_server_protocol::FileChangeRequestApprovalParams;
use codex_app_server_protocol::ItemCompletedNotification;
use codex_app_server_protocol::RequestId;
use codex_app_server_protocol::Turn;
use codex_app_server_protocol::TurnCompletedNotification;
use codex_app_server_protocol::TurnItemsView;
use codex_protocol::items::AsyncUserInputQuestion;
use pretty_assertions::assert_eq;

fn message(key: ThreadKey, text: &str, question: Option<&str>) -> AppServerSessionEvent {
    let item = ThreadItemPayload::AgentMessage {
        id: "message".into(),
        text: text.into(),
        phase: Some(MessagePhase::FinalAnswer),
        questions: question.map(|title| {
            vec![AsyncUserInputQuestion {
                title: title.to_string(),
                options: None,
            }]
        }),
        moderation: None,
        memory_citation: None,
        delivery: None,
        file_environment: None,
    };
    let completed =
        ItemCompletedNotification::new(key.thread_id.to_string(), "turn".into(), item, None, 1);
    AppServerSessionEvent {
        backend_id: key.backend_id,
        event: AppServerEvent::ServerNotification(Box::new(ServerNotification::ItemCompleted(
            completed,
        ))),
    }
}

fn finish(key: ThreadKey, status: TurnStatus) -> AppServerSessionEvent {
    let done = TurnCompletedNotification {
        thread_id: key.thread_id.to_string(),
        turn: Turn {
            id: "turn".into(),
            status,
            client_turn_id: None,
            root_turn_id: None,
            items: Vec::new(),
            items_view: TurnItemsView::Full,
            error: None,
            started_at: None,
            completed_at: Some(1),
            duration_ms: None,
        },
    };
    AppServerSessionEvent {
        backend_id: key.backend_id,
        event: AppServerEvent::ServerNotification(Box::new(ServerNotification::TurnCompleted(
            done,
        ))),
    }
}

#[test]
fn termux_routes_live_questions_and_private_approvals_to_the_hidden_thread() {
    let mut alerts = BackgroundNotifications::default();
    let key = BackendId::new().thread(ThreadId::new());
    let other = key.backend_id.thread(ThreadId::new());
    let cwd = Path::new("/");
    let question = message(
        key,
        "",
        Some("是否继续运行 `codex update --prune` 并清理旧版本？"),
    );
    assert!(alerts.background_alert(&question, Some(key), cwd).is_none());
    let (target, alert) = alerts
        .background_alert(&question, Some(other), cwd)
        .expect("live question");
    assert_eq!(target, key);
    assert_eq!(
        alert.termux_preview(),
        "是否继续运行 codex update --prune 并清理旧版本？"
    );
    assert!(
        alerts
            .background_alert(&finish(key, TurnStatus::Completed), Some(other), cwd)
            .is_none()
    );
    let approval = AppServerSessionEvent {
        backend_id: key.backend_id,
        event: AppServerEvent::ServerRequest(Box::new(ServerRequest::FileChangeRequestApproval {
            request_id: RequestId::Integer(1),
            params: FileChangeRequestApprovalParams {
                thread_id: key.thread_id.to_string(),
                turn_id: "turn".into(),
                item_id: "file".into(),
                started_at_ms: 1,
                reason: Some("private command".into()),
                grant_root: Some("/private".into()),
            },
        })),
    };
    let (target, alert) = alerts
        .background_alert(&approval, Some(other), cwd)
        .expect("approval");
    assert_eq!(target, key);
    assert_eq!(alert.termux_preview(), "Approval needed");
}

#[test]
fn termux_keeps_previews_separate_and_checks_visibility_at_completion() {
    let mut alerts = BackgroundNotifications::default();
    let a = BackendId::new().thread(ThreadId::new());
    let b = BackendId::new().thread(a.thread_id);
    let cwd = Path::new("/");
    for (key, text) in [(a, "## answer\n\n`A`"), (b, "answer B")] {
        assert!(
            alerts
                .background_alert(&message(key, text, None), Some(a), cwd)
                .is_none()
        );
    }
    let (target, alert) = alerts
        .background_alert(&finish(a, TurnStatus::Completed), Some(b), cwd)
        .expect("hidden reply");
    assert_eq!(target, a);
    assert_eq!(alert.termux_preview(), "answer A");
    assert!(
        alerts
            .background_alert(&finish(b, TurnStatus::Completed), Some(b), cwd)
            .is_none()
    );
    assert!(alerts.previews.is_empty());
    assert!(
        alerts
            .background_alert(&finish(a, TurnStatus::Interrupted), Some(b), cwd)
            .is_none()
    );
}

#[test]
fn termux_uses_the_turn_summary_when_the_final_item_was_missed() {
    let mut alerts = BackgroundNotifications::default();
    let key = BackendId::new().thread(ThreadId::new());
    let AppServerEvent::ServerNotification(item) = message(key, "已完成", None).event else {
        unreachable!()
    };
    let ServerNotification::ItemCompleted(completed) = *item else {
        unreachable!()
    };
    let mut finish = finish(key, TurnStatus::Completed);
    let AppServerEvent::ServerNotification(event) = &mut finish.event else {
        unreachable!()
    };
    let ServerNotification::TurnCompleted(done) = event.as_mut() else {
        unreachable!()
    };
    done.turn.items.push(completed.item);
    done.turn.items_view = TurnItemsView::Summary;
    let (target, alert) = alerts
        .background_alert(&finish, None, Path::new("/"))
        .expect("summary reply");
    assert_eq!(target, key);
    assert_eq!(alert.termux_preview(), "已完成");
}
