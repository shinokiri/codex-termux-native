//! Shared process setup for Termux:API helpers. The timeout covers the entire process group.

use std::env;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

pub(crate) fn bin() -> io::Result<PathBuf> {
    env::var_os("PREFIX")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|prefix| prefix.join("bin"))
        .ok_or_else(|| io::Error::other("missing Termux PREFIX"))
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

pub(crate) fn command(bin: &Path) -> io::Result<Command> {
    // Bound the helper and its API subprocess together.
    let path = env::join_paths([bin, Path::new("/system/bin")]).map_err(io::Error::other)?;
    let mut command = Command::new(bin.join("timeout"));
    command
        .args(["--kill-after=1s", "5s"])
        .env_clear()
        .envs(android_runtime_env(env::var_os))
        .env("PATH", path)
        .env("LANG", "C.UTF-8")
        .stderr(Stdio::null());
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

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
}
