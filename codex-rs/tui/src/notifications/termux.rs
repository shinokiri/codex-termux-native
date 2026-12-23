//! Opt-in Android notifications through Termux:API.

use crate::terminal_title::TitleEncoding;
use crate::terminal_title::sanitize_terminal_title;
use crate::text_formatting::truncate_text;
use codex_protocol::ThreadId;
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::mpsc;

#[cfg(unix)]
#[path = "termux_taps.rs"]
mod taps;

#[derive(Debug, Default)]
pub struct TermuxBackend {
    sender: Option<mpsc::Sender<(Option<ThreadId>, String)>>,
    #[cfg(unix)]
    pub(crate) events: Option<crate::app_event_sender::AppEventSender>,
}

impl TermuxBackend {
    pub(super) fn notify(&mut self, message: &str, thread_id: Option<ThreadId>) -> io::Result<()> {
        if !cfg!(target_os = "android") {
            return Err(io::Error::other("Termux notifications require Android"));
        }
        if self.sender.is_none() {
            let prefix = env::var_os("PREFIX")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| io::Error::other("missing Termux PREFIX"))?;
            let bin = prefix.join("bin");
            if !bin.join("termux-notification").is_file() || !bin.join("timeout").is_file() {
                return Err(io::Error::other(
                    "install termux-api and coreutils in Termux",
                ));
            }
            // Preserve ordering when a second request replaces a thread's notification.
            // Neither a slow Android service nor a full queue should block the TUI.
            let (tx, mut rx) = mpsc::channel::<(Option<ThreadId>, String)>(8);
            #[cfg(unix)]
            let events = self.events.clone();
            tokio::spawn(async move {
                #[cfg(unix)]
                let mut taps = taps::Taps::default();
                while let Some((thread_id, body)) = rx.recv().await {
                    let id = thread_id
                        .map(|id| format!("codex-{id}"))
                        .unwrap_or_else(|| format!("codex-{}", std::process::id()));
                    #[cfg(unix)]
                    let tap = events.as_ref().zip(thread_id).and_then(|(events, id)| {
                        match taps::Tap::bind(&bin, id, events.clone()) {
                            Ok(tap) => Some(tap),
                            Err(error) => {
                                tracing::warn!(%error, "Termux notification will have no tap action");
                                None
                            }
                        }
                    });
                    #[cfg(unix)]
                    let action = tap.as_ref().map(|tap| tap.action.as_str());
                    #[cfg(not(unix))]
                    let action = None;
                    if let Err(error) = deliver(&bin, &id, &body, action).await {
                        tracing::warn!(%error, "Termux notification failed");
                        continue;
                    }
                    #[cfg(unix)]
                    if let Some(tap) = tap {
                        taps.posted(tap);
                    }
                }
            });
            self.sender = Some(tx);
        }
        if let Some(sender) = &self.sender
            && sender.try_send((thread_id, preview(message))).is_err()
        {
            tracing::warn!("Termux notification queue unavailable");
        }
        Ok(())
    }
}

fn preview(message: &str) -> String {
    let line = sanitize_terminal_title(message, TitleEncoding::Unicode);
    truncate_text(&line, /*max_graphemes*/ 120)
}

// Termux:API broadcasts use am, which starts app_process. ART needs the
// system image paths and class paths even when the shell environment is
// otherwise cleared. Never copy shell startup hooks or API credentials.
fn android_runtime_env(
    lookup: impl Fn(&'static str) -> Option<OsString>,
) -> impl Iterator<Item = (&'static str, OsString)> {
    [
        "ANDROID_ART_ROOT",
        "ANDROID_DATA",
        "ANDROID_I18N_ROOT",
        "ANDROID_ROOT",
        "ANDROID_RUNTIME_ROOT",
        "ANDROID_TZDATA_ROOT",
        "BOOTCLASSPATH",
        "DEX2OATBOOTCLASSPATH",
        "STANDALONE_SYSTEMSERVER_JARS",
        "SYSTEMSERVERCLASSPATH",
    ]
    .into_iter()
    .filter_map(move |key| lookup(key).map(|value| (key, value)))
}

async fn deliver(bin: &Path, id: &str, body: &str, action: Option<&str>) -> io::Result<()> {
    // Bound the helper and its API subprocess together. Keep untrusted preview
    // text off the command line and out of shell evaluation.
    let path = env::join_paths([bin, Path::new("/system/bin")]).map_err(io::Error::other)?;
    let mut command = Command::new(bin.join("timeout"));
    command
        .args(["--kill-after=1s", "5s"])
        .arg(bin.join("termux-notification"))
        .args(["--id", id, "--title", "Codex"]);
    if let Some(action) = action {
        command.args(["--action", action]);
    }
    let mut child = command
        .env_clear()
        .envs(android_runtime_env(env::var_os))
        .env("PATH", path)
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("missing notification stdin"))?;
    let written = stdin.write_all(body.as_bytes()).await;
    drop(stdin);
    let status = child.wait().await?;
    written?;
    if !status.success() {
        return Err(io::Error::other(format!("Termux:API exited with {status}")));
    }
    Ok(())
}

// Some Termux builds don't implement DECSET 1004. On Android, the app's
// scheduling group can provide a best-effort hint when the whole app loses
// focus. Read it only for an unfocused-only notification, never on a timer.
pub(super) fn in_background() -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    let pid = env::var("TERMUX_APP__PID")
        .ok()
        .and_then(|value| value.parse::<u32>().ok());
    let path = pid.map_or_else(
        || "/proc/self/cpuset".to_string(),
        |pid| format!("/proc/{pid}/cpuset"),
    );
    std::fs::read_to_string(path).is_ok_and(|group| background_group(&group))
}

fn background_group(group: &str) -> bool {
    matches!(
        group.trim(),
        "/foreground-boost" | "/foreground" | "/moderate" | "/background" | "/restricted"
    )
}

#[cfg(test)]
#[path = "termux_tests.rs"]
mod tests;
