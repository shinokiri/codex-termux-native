use super::is_shared_release;
use super::release_version;
use super::verify_migration_release;
use pretty_assertions::assert_eq;

#[test]
fn retains_the_published_revision_when_seeding_a_daemon() {
    let package = tempfile::TempDir::new().unwrap();
    std::fs::write(
        package.path().join("BUILD-INFO.json"),
        r#"{"release_version":"0.156.1+termux.11"}"#,
    )
    .unwrap();
    assert_eq!(
        release_version(package.path(), "0.156.1").unwrap(),
        Some("0.156.1+termux.11".to_string())
    );
}

#[test]
fn development_packages_stay_pinned() {
    let package = tempfile::TempDir::new().unwrap();
    assert_eq!(release_version(package.path(), "0.156.1").unwrap(), None);
    std::fs::write(
        package.path().join("BUILD-INFO.json"),
        r#"{"release_version":null}"#,
    )
    .unwrap();
    assert_eq!(release_version(package.path(), "0.156.1").unwrap(), None);
}

#[test]
fn refuses_mismatched_or_invalid_release_provenance() {
    let package = tempfile::TempDir::new().unwrap();
    for version in [
        "0.155.1+termux.11",
        "0.156.1+termux.0",
        "0.156.1+termux.",
        "0.156.1+termux.-1",
        "0.156.1+termux.1.2",
        "0.156.1",
        "0.156.1-alpha.1+termux.11",
    ] {
        std::fs::write(
            package.path().join("BUILD-INFO.json"),
            serde_json::json!({"release_version": version}).to_string(),
        )
        .unwrap();
        assert!(release_version(package.path(), "0.156.1").is_err());
    }
}

#[test]
fn refuses_unreadable_or_malformed_provenance() {
    let package = tempfile::TempDir::new().unwrap();
    let info = package.path().join("BUILD-INFO.json");
    std::fs::write(&info, b"not json").unwrap();
    assert!(release_version(package.path(), "0.156.1").is_err());
    std::fs::remove_file(&info).unwrap();
    std::fs::create_dir(&info).unwrap();
    assert!(release_version(package.path(), "0.156.1").is_err());
}

#[test]
fn termux_migration_matches_cli_revision_and_android_target() {
    let root = tempfile::TempDir::new().unwrap();
    for (name, valid) in [
        ("0.180.0+termux.18-aarch64-linux-android", true),
        ("0.180.0+termux.17-aarch64-linux-android", false),
        ("0.180.0-aarch64-linux-android", false),
        ("0.180.0+termux.18-x86_64-unknown-linux-musl", false),
        ("0.180.0+termux.18-aarch64-linux-android-extra", false),
    ] {
        let release = root.path().join(name);
        std::fs::create_dir(&release).unwrap();
        assert!(verify_migration_release(&release, "0.180.0").is_err());
        std::fs::write(
            release.join("BUILD-INFO.json"),
            r#"{"release_version":"0.180.0+termux.18"}"#,
        )
        .unwrap();
        assert_eq!(
            verify_migration_release(&release, "0.180.0").is_ok(),
            valid,
            "release {name}"
        );
        assert!(verify_migration_release(&release, "0.180.1").is_err());
    }
}

#[test]
fn only_reuse_the_exact_installed_android_release() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("releases");
    let version = Some("0.180.0+termux.20");
    let name = "0.180.0+termux.20-aarch64-linux-android";
    let installed = store.join(name);
    let outside = home.path().join(name);
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::create_dir(&outside).unwrap();
    assert!(is_shared_release(&installed, &store, version).unwrap());
    assert!(!is_shared_release(&outside, &store, version).unwrap());
    assert!(!is_shared_release(&installed, &store, None).unwrap());
    assert!(!is_shared_release(&installed, &store, Some("0.180.0+termux.19")).unwrap());
    #[cfg(unix)]
    {
        std::fs::remove_dir(&installed).unwrap();
        std::os::unix::fs::symlink(&outside, &installed).unwrap();
        assert!(!is_shared_release(&outside, &store, version).unwrap());
        let alias = home.path().join("alias");
        std::os::unix::fs::symlink(&store, &alias).unwrap();
        assert!(!is_shared_release(&installed, &alias, version).unwrap());
    }
}
