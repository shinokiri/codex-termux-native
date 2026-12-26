//! Plain text only, on the existing blocking clipboard worker. Never put the payload in
//! argv, a shell command, terminal output, or a diagnostic when using Termux:API.

use super::CopyOutcome;
use crate::termux_api;
use std::io;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::process::Child;
use std::process::Stdio;

// Termux's 8192-character OSC buffer includes "52;c;" and padded base64.
const MAX_FALLBACK_BYTES: usize = (8192 - "52;c;".len()) / 4 * 3;

pub(super) fn copy(
    text: &str,
    bin: Option<&Path>,
    osc52: impl FnOnce(&str) -> Result<(), String>,
) -> Result<CopyOutcome, String> {
    if text.is_empty() {
        return Err("nothing to copy: the selected content is empty".into());
    }
    if let Some(bin) = bin
        && bin.join("termux-clipboard-set").is_file()
        && let Ok(mut setter) = start_write(bin)
    {
        // Close stdin before waiting and reap even if the helper closed its pipe early.
        let written = setter
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
        let success = setter.wait().is_ok_and(|status| status.success());
        // Once delivery has started a second write could overwrite a newer clipboard.
        if !written || !success {
            return Err("Termux:API clipboard write failed or timed out".into());
        }
        return match verify(bin, text.as_bytes()) {
            Ok(Some(true)) => Ok(CopyOutcome::Copied(None)),
            Ok(Some(false)) => Err("Android clipboard contents differ from the selection".into()),
            Ok(None) | Err(_) => Ok(CopyOutcome::Unconfirmed(None)),
        };
    }
    if text.len() > MAX_FALLBACK_BYTES {
        return Err("Install Termux:API and termux-api to copy long text".into());
    }
    osc52(text)?;
    Ok(CopyOutcome::Unconfirmed(None))
}

fn start_write(bin: &Path) -> io::Result<Child> {
    termux_api::command(bin)?
        .arg(bin.join("termux-clipboard-set"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
}

/// Read only after a successful write. Android can deny access when the app loses
/// focus. Cap the read at one byte beyond the expected length and discard it here.
fn verify(bin: &Path, expected: &[u8]) -> io::Result<Option<bool>> {
    let mut getter = termux_api::command(bin)?
        .arg(bin.join("termux-clipboard-get"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut actual = Vec::new();
    let read = getter.stdout.take().is_some_and(|stdout| {
        stdout
            .take(expected.len() as u64 + 1)
            .read_to_end(&mut actual)
            .is_ok()
    });
    let status = getter.wait()?;
    if !status.success() || !read || actual.is_empty() {
        return Ok(None);
    }
    Ok(Some(actual == expected))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::fs::symlink;

    fn helper(bin: &Path, kind: &str, body: &str) -> io::Result<()> {
        let path = bin.join(format!("termux-clipboard-{kind}"));
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
    }

    fn no_fallback(_: &str) -> Result<(), String> {
        panic!("a native write must not trigger a second copy")
    }

    #[test]
    fn termux_clipboard_round_trips_long_literal_stdin() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let bin = tmp.path();
        symlink("/usr/bin/timeout", bin.join("timeout"))?;
        helper(
            bin,
            "set",
            r#"test "$#" -eq 0
/bin/cat > "$0.data""#,
        )?;
        helper(
            bin,
            "get",
            r#"test "$#" -eq 0
/bin/cat "${0%get}set.data""#,
        )?;
        let text = "-h $(exit) '中文' 🦀\t  \r\n\n".repeat(5000);
        assert!(matches!(
            copy(&text, Some(bin), no_fallback),
            Ok(CopyOutcome::Copied(None))
        ));
        assert_eq!(
            fs::read_to_string(bin.join("termux-clipboard-set.data"))?,
            text
        );
        Ok(())
    }

    #[test]
    fn termux_clipboard_distinguishes_denied_reads_mismatch_and_write_errors() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let bin = tmp.path();
        symlink("/usr/bin/timeout", bin.join("timeout"))?;
        helper(bin, "set", "/bin/cat >/dev/null")?;
        for get in ["exit 1", "exit 0"] {
            helper(bin, "get", get)?;
            assert!(matches!(
                copy("test", Some(bin), no_fallback),
                Ok(CopyOutcome::Unconfirmed(None))
            ));
        }
        helper(bin, "get", "printf 'test-private'")?;
        let mismatch = copy("test", Some(bin), no_fallback).err();
        assert_eq!(
            mismatch.as_deref(),
            Some("Android clipboard contents differ from the selection")
        );
        helper(bin, "set", "echo private >&2; exit 1")?;
        helper(bin, "get", "echo read > \"$0.called\"")?;
        let failure = copy("test", Some(bin), no_fallback).err();
        assert_eq!(
            failure.as_deref(),
            Some("Termux:API clipboard write failed or timed out")
        );
        assert!(!bin.join("termux-clipboard-get.called").exists());
        Ok(())
    }

    #[test]
    fn termux_clipboard_fallback_checks_encoded_size_before_sending() {
        let limit = "字".repeat(2046);
        assert_eq!(limit.len(), 6138);
        assert!(matches!(
            copy(&limit, None, |value| {
                assert_eq!(value, limit);
                Ok(())
            }),
            Ok(CopyOutcome::Unconfirmed(None))
        ));
        assert!(copy(&format!("{limit}!"), None, no_fallback).is_err());
        assert!(copy("", None, no_fallback).is_err());
    }
}
