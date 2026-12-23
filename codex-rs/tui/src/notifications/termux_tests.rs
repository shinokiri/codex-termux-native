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
    deliver(bin, "codex-thread", body).await?;
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.args"))?,
        "--id\ncodex-thread\n--title\nCodex\n"
    );
    assert_eq!(
        fs::read_to_string(bin.join("termux-notification.body"))?,
        body
    );
    Ok(())
}
