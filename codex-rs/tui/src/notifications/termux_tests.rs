use super::*;
use pretty_assertions::assert_eq;

#[test]
fn termux_previews_are_short_single_lines() {
    assert_eq!(preview(" 完成\n\t✅\u{7}\u{202e}  "), "完成 ✅");
    assert_eq!(
        preview(&"字".repeat(200)),
        format!("{}...", "字".repeat(117))
    );
}

#[test]
fn termux_keeps_android_runtime_paths_without_shell_settings() {
    let vars = android_runtime_env(|key| match key {
        "ANDROID_DATA"
        | "BOOTCLASSPATH"
        | "DEX2OATBOOTCLASSPATH"
        | "SYSTEMSERVERCLASSPATH"
        | "BASH_ENV"
        | "LD_PRELOAD"
        | "OPENAI_API_KEY" => Some(key.into()),
        _ => None,
    })
    .map(|(key, _)| key)
    .collect::<Vec<_>>();
    assert_eq!(
        vars,
        [
            "ANDROID_DATA",
            "BOOTCLASSPATH",
            "DEX2OATBOOTCLASSPATH",
            "SYSTEMSERVERCLASSPATH",
        ]
    );
}

#[test]
fn termux_unknown_groups_do_not_override_focus() {
    for group in ["", "/", "/top-app\n", "/unknown"] {
        assert!(!background_group(group));
    }
    for group in [
        "/foreground-boost\n",
        "/foreground",
        "/moderate",
        "/background",
    ] {
        assert!(background_group(group));
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn termux_delivers_literal_preview_only_on_stdin() -> io::Result<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir()?;
    let bin = tmp.path();
    symlink("/usr/bin/timeout", bin.join("timeout"))?;
    let script = bin.join("termux-notification");
    fs::write(
        &script,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n/bin/cat > \"$0.body\"\n",
    )?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?;
    let body = "回复 $(echo test) --action 'noop' $HOME";
    deliver(bin, "codex-thread", body, /*action*/ None).await?;
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.args"))?,
        "--id\ncodex-thread\n--title\nCodex\n"
    );
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.body"))?,
        body
    );
    let action = "open one conversation";
    deliver(bin, "codex-thread", body, Some(action)).await?;
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.args"))?,
        format!("--id\ncodex-thread\n--title\nCodex\n--action\n{action}\n")
    );
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.body"))?,
        body
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn termux_taps_open_only_their_original_conversation_once() -> io::Result<()> {
    use crate::app_event::AppEvent;
    use crate::app_event_sender::AppEventSender;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;
    use tokio::net::UnixStream;

    let (tx, mut rx) = mpsc::unbounded_channel();
    let events = AppEventSender::for_app(tx);
    let a = ThreadId::new();
    let b = ThreadId::new();
    let bin = Path::new("/private path/with 'quotes' and $vars/bin");
    let mut taps = taps::Taps::default();
    let mut register = |thread_id| -> io::Result<PathBuf> {
        let tap = taps::Tap::bind(bin, thread_id, events.clone())?;
        let args = shlex::split(&tap.action).ok_or_else(|| io::Error::other("unquoted action"))?;
        assert!(!tap.action.contains(&thread_id.to_string()));
        assert!(args.contains(&bin.join("am").display().to_string()));
        assert!(
            args.iter()
                .any(|arg| arg == "com.termux/.app.TermuxActivity")
        );
        let path = PathBuf::from(&args[7]);
        assert!(path.is_absolute());
        taps.posted(tap);
        Ok(path)
    };
    let old = register(a)?;
    let other = register(b)?;
    let current = register(a)?;
    tokio::time::timeout(Duration::from_secs(3), async {
        while old.exists() {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    assert!(UnixStream::connect(&old).await.is_err());
    for (socket, expected) in [(other, b), (current, a)] {
        let parent = socket
            .parent()
            .ok_or_else(|| io::Error::other("no parent"))?;
        assert_eq!(parent.metadata()?.permissions().mode() & 0o777, 0o700);
        drop(UnixStream::connect(&socket).await?);
        let event = tokio::time::timeout(Duration::from_secs(3), rx.recv()).await?;
        assert!(
            matches!(event, Some(AppEvent::OpenThreadLink { thread_id }) if thread_id == expected)
        );
        assert!(UnixStream::connect(&socket).await.is_err());
    }
    assert!(rx.try_recv().is_err());
    Ok(())
}
