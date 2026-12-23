//! One private, single-use socket per live notification. No input from the shell
//! is parsed as a thread id, a terminal key, or an approval response.

use crate::app_event::AppEvent;
use crate::app_event_sender::AppEventSender;
use codex_protocol::ThreadId;
use std::collections::VecDeque;
use std::env;
use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tokio::net::UnixListener;
use tokio_util::task::AbortOnDropHandle;

// Bound open descriptors even if the user never taps or clears any notifications.
const MAX_PENDING: usize = 32;

#[derive(Default)]
pub(super) struct Taps {
    pending: VecDeque<(ThreadId, AbortOnDropHandle<()>)>,
}

pub(super) struct Tap {
    pub(super) action: String,
    thread_id: ThreadId,
    task: AbortOnDropHandle<()>,
}

impl Taps {
    // Replace the previous target only after the new alert has been posted.
    pub(super) fn posted(&mut self, tap: Tap) {
        self.pending
            .retain(|(id, task)| *id != tap.thread_id && !task.is_finished());
        if self.pending.len() >= MAX_PENDING {
            self.pending.pop_front();
        }
        self.pending.push_back((tap.thread_id, tap.task));
    }
}

impl Tap {
    pub(super) fn bind(
        bin: &Path,
        thread_id: ThreadId,
        events: AppEventSender,
    ) -> io::Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("codex-")
            .rand_bytes(20)
            .permissions(Permissions::from_mode(0o700))
            .tempdir()?;
        let socket = directory.path().join("open");
        let listener = UnixListener::bind(&socket)?;
        let user = env::var("TERMUX__USER_ID")
            .ok()
            .and_then(|id| id.parse::<u32>().ok())
            .unwrap_or_default();
        let action = tap_action(&socket, &bin.join("am"), user)?;
        let task = AbortOnDropHandle::new(tokio::spawn(async move {
            let accepted = listener.accept().await.is_ok();
            drop(listener);
            drop(directory);
            if accepted {
                events.send(AppEvent::OpenThreadLink { thread_id });
            }
        }));
        Ok(Self {
            action,
            thread_id,
            task,
        })
    }
}

// Termux:API runs --action in a fresh shell. Use absolute commands and no
// preview text. MAIN with SINGLE_TOP reuses Termux's current activity. A stale
// notification must not start a new terminal when the original TUI has exited.
fn tap_action(socket: &Path, am: &Path, user: u32) -> io::Result<String> {
    fn quote(path: &Path) -> io::Result<std::borrow::Cow<'_, str>> {
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::other("invalid Termux path"))?;
        shlex::try_quote(path).map_err(io::Error::other)
    }
    let socket = quote(socket)?;
    let am = quote(am)?;
    Ok(format!(
        "/system/bin/toybox nc -U -w 1 -W 1 {socket} </dev/null >/dev/null 2>&1 && \
         {am} start --user {user} -a android.intent.action.MAIN \
         -n com.termux/.app.TermuxActivity -f 0x30000000 >/dev/null 2>&1"
    ))
}
