//! Validate Termux packaging revisions when seeding or migrating a daemon.

use std::path::Path;

use anyhow::Context;
use anyhow::Result;
use serde::Deserialize;

#[derive(Deserialize)]
struct BuildInfo {
    release_version: Option<String>,
}

pub(super) fn release_version(source: &Path, cli_version: &str) -> Result<Option<String>> {
    let contents = match std::fs::read(source.join("BUILD-INFO.json")) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("failed to read Termux package provenance"),
    };
    let info: BuildInfo =
        serde_json::from_slice(&contents).context("invalid Termux package provenance")?;
    let Some(version) = info.release_version else {
        return Ok(None);
    };
    let prefix = format!("{cli_version}+termux.");
    let revision = version.strip_prefix(&prefix);
    anyhow::ensure!(
        super::stable_version(cli_version).is_some()
            && revision.is_some_and(|revision| {
                revision.bytes().all(|byte| byte.is_ascii_digit())
                    && revision.parse::<u64>().is_ok_and(|revision| revision > 0)
            }),
        "Termux package revision does not match its CLI version"
    );
    Ok(Some(version))
}

// The CLI reports the upstream version. The selected Android directory also
// includes the packaging revision recorded in BUILD-INFO.json.
pub(crate) fn verify_migration_release(release: &Path, cli_version: &str) -> Result<()> {
    let version = release_version(release, cli_version)?
        .context("prepared daemon has no Termux release version")?;
    let expected = format!("{version}-aarch64-linux-android");
    anyhow::ensure!(
        release.file_name().and_then(|name| name.to_str()) == Some(expected.as_str()),
        "prepared daemon version does not match its release"
    );
    Ok(())
}

// Only a complete release already in this home's managed store can be
// selected in place. A matching name outside that store is still a copy.
pub(crate) fn is_shared_release(
    source: &Path,
    releases: &Path,
    version: Option<&str>,
) -> Result<bool> {
    let Some(version) = version else {
        return Ok(false);
    };
    let name = format!("{version}-aarch64-linux-android");
    Ok(!releases.is_symlink()
        && !releases.join(&name).is_symlink()
        && source.canonicalize()? == releases.canonicalize()?.join(&name))
}

#[cfg(test)]
#[path = "prepare_install_termux_tests.rs"]
mod tests;
