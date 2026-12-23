"""Exercise Termux's independently selected CLI and daemon releases."""

import os
import shutil
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

from scripts.install.test_install_sh import run_installer_in
from scripts.termux.test_installer import release_fixture


class SharedReleasesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="shared termux ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.home = self.root / "codex-home"
        self.cli = self.home / "packages/standalone"
        self.daemon = self.home / "packages/app-server-daemon"
        self.store = self.daemon / "releases"
        self.visible = self.root / "install-bin/codex"
        self.fixtures = {}

    def install(self, rev, *, daemon=False, prune=False, fail=False, **kwargs):
        (self.root / "requests.log").unlink(missing_ok=True)
        if rev is not None and rev not in self.fixtures:
            directory = self.root / f"release {rev}"
            directory.mkdir()
            self.fixtures[rev] = release_fixture(directory, rev)
        args = ("--prune-after-install",) if prune else ()
        if rev is None:
            args = ("--prune",)
        result, urls = run_installer_in(
            self.root,
            "latest",
            platform="android",
            installer_args=args,
            daemon_only=daemon,
            **self.fixtures.get(rev, {}),
            **kwargs,
        )
        self.assertEqual(result.returncode != 0, fail, result.stdout + result.stderr)
        if rev is None:
            self.assertEqual(urls, [])
        return sum(url.endswith(".tar.gz") for url in urls)

    def test_cli_then_daemon_share_files_with_independent_selectors(self):
        self.assertEqual(self.install(1), 1)
        self.assertFalse((self.daemon / "current").exists())
        self.assertEqual(self.install(1, daemon=True), 0)
        release = (self.cli / "current").resolve(strict=True)
        self.assertEqual(release.parent, self.store)
        self.assertTrue(self.visible.samefile(self.daemon / "current/bin/codex"))
        self.assertFalse((self.cli / "releases" / release.name).exists())
        self.assertNotEqual(
            (self.cli / "current").lstat().st_ino,
            (self.daemon / "current").lstat().st_ino,
        )
        for root in (self.cli, self.daemon):
            self.assertEqual((root / "auto-update-version").read_text(), release.name)

    def test_server_only_install_does_not_create_or_select_a_cli(self):
        self.assertEqual(self.install(1, daemon=True), 1)
        self.assertFalse((self.cli / "current").is_symlink())
        self.assertFalse(self.visible.exists())
        selected = (self.daemon / "current").resolve(strict=True)
        self.assertEqual(self.install(1, prune=True), 0)
        self.assertTrue((self.cli / "current").samefile(selected))
        self.assertTrue(self.visible.samefile(selected / "bin/codex"))

    def test_rejected_archive_does_not_block_a_corrected_install(self):
        self.install(1)
        before = (self.cli / "current").resolve()
        self.fixtures[2] = release_fixture(self.root, 2, cli_version="0.153.3")
        self.install(2, prune=True, fail=True)
        self.assertEqual((self.cli / "current").resolve(), before)
        self.assertFalse(
            (self.store / "0.153.4+termux.2-aarch64-linux-android").exists()
        )
        del self.fixtures[2]
        self.assertEqual(self.install(2, prune=True), 1)
        self.assertFalse(before.exists())
        self.assertEqual(len(list(self.store.iterdir())), 1)

    def test_wrong_manifest_and_nested_build_id_are_never_adopted_or_pruned(self):
        self.install(1)
        first = (self.cli / "current").resolve()
        self.install(2)
        second = (self.cli / "current").resolve()
        (first / "BUILD-INFO.json").write_text(
            '{"other": {"release_version": "0.153.4+termux.1"}}'
        )
        manifest = second / "codex-package.json"
        manifest.write_text(
            manifest.read_text().replace(
                "aarch64-linux-android", "x86_64-unknown-linux"
            )
        )
        self.install(1, daemon=True, fail=True)
        self.install(2, daemon=True, fail=True)
        self.assertFalse((self.daemon / "current").is_symlink())
        self.install(3, prune=True)
        self.assertTrue(first.is_dir())
        self.assertTrue(second.is_dir())

    def test_concurrent_installs_publish_and_download_once(self):
        self.home.mkdir()
        fixture = release_fixture(self.root, 1)

        def install(daemon):
            # Separate download logs, wrappers and environments, same package store.
            folder = self.root / ("server" if daemon else "cli")
            folder.mkdir()
            (folder / "codex-home").symlink_to(self.home)
            result, urls = run_installer_in(
                folder, "latest", platform="android", daemon_only=daemon, **fixture
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            return sum(url.endswith(".tar.gz") for url in urls)

        with ThreadPoolExecutor(max_workers=2) as pool:
            self.assertEqual(sum(pool.map(install, (True, False))), 1)
        self.assertTrue((self.cli / "current").samefile(self.daemon / "current"))
        self.assertEqual(len(list(self.store.iterdir())), 1)

    def test_stopped_daemon_and_cli_can_lag_each_other(self):
        self.install(1)
        self.install(1, daemon=True)
        original = (self.daemon / "current").resolve()
        self.install(2, prune=True)
        second = (self.cli / "current").resolve()
        self.assertTrue(original.is_dir())
        self.assertEqual((self.daemon / "current").resolve(), original)
        self.assertNotEqual(original, second)
        self.install(3, daemon=True, update_guard_from_release=original.name)
        third = (self.daemon / "current").resolve()
        self.assertNotEqual(original, third)
        self.assertEqual((self.cli / "current").resolve(), second)
        self.install(None)
        self.assertEqual(set(self.store.iterdir()), {second, third})
        self.assertEqual(self.install(3, prune=True), 0)
        self.assertEqual(list(self.store.iterdir()), [third])
        self.assertEqual((self.cli / "current").resolve(), third)

    def test_old_split_layout_migrates_without_replacing_the_active_server(self):
        self.install(1)
        self.install(1, daemon=True)
        server = (self.daemon / "current").resolve()
        server_inode = (server / "bin/codex").stat().st_ino
        old = self.cli / "releases" / server.name
        shutil.copytree(server, old, symlinks=True)
        (self.cli / "current").unlink()
        (self.cli / "current").symlink_to(old)
        self.assertEqual(self.install(1, prune=True), 0)
        self.assertEqual(self.visible.stat().st_ino, server_inode)
        self.assertEqual((self.daemon / "current").resolve(), server)
        self.assertFalse(old.exists())
        self.assertEqual(list(self.store.iterdir()), [server])

    def test_different_revisions_in_both_old_trees(self):
        self.install(1)
        self.install(1, daemon=True)
        first = (self.daemon / "current").resolve()
        self.install(2)
        second = (self.cli / "current").resolve()
        legacy = self.cli / "releases" / second.name
        legacy.parent.mkdir(exist_ok=True)
        second.rename(legacy)
        (self.cli / "current").unlink()
        (self.cli / "current").symlink_to(legacy)
        self.install(None)
        self.assertTrue(legacy.exists())
        self.assertTrue(first.exists())
        self.install(3, daemon=True)
        self.assertEqual(self.install(3, prune=True), 0)
        self.assertFalse(legacy.exists())
        self.assertFalse(first.exists())
        self.assertTrue(self.visible.samefile(self.daemon / "current/bin/codex"))

    def test_deferred_install_and_pinned_selection_are_protected(self):
        self.install(1)
        with patch.dict(os.environ, CODEX_INSTALL_DEFER_SELECTION="1"):
            self.assertEqual(self.install(1, daemon=True), 0)
        pending = self.daemon / ".migration-current"
        first = pending.resolve(strict=True)
        self.assertFalse((self.daemon / "current").exists())
        self.install(2, prune=True)
        self.assertEqual(pending.resolve(strict=True), first)
        pending.rename(self.daemon / "current")
        (self.daemon / "auto-update-version").unlink()
        self.install(3, daemon=True, update_guard_from_release=first.name)
        self.install(None)
        self.assertTrue(first.exists())
        self.assertFalse((self.daemon / "auto-update-version").exists())
        self.assertEqual((self.daemon / "current").resolve(), first)
        self.assertEqual(len(list(self.store.iterdir())), 2)

    def test_dangling_or_foreign_selection_blocks_pruning(self):
        self.install(1)
        before = (self.cli / "current").resolve()
        self.install(2)
        link = self.daemon / "current"
        for target in (self.store / "missing", self.root / "release 1/fixture-1"):
            with self.subTest(target=target):
                link.symlink_to(target)
                self.install(None, fail=True)
                self.assertTrue(before.exists())
                link.unlink()

    def test_do_not_adopt_or_overwrite_wrong_revision_or_symlink(self):
        self.install(1)
        self.install(1, daemon=True)
        first = (self.daemon / "current").resolve()
        self.install(2)
        second = (self.cli / "current").resolve()
        info = second / "BUILD-INFO.json"
        original = info.read_text()
        info.write_text((first / "BUILD-INFO.json").read_text())
        self.install(2, daemon=True, fail=True)
        self.assertEqual((self.daemon / "current").resolve(), first)
        self.assertEqual(info.read_text(), (first / "BUILD-INFO.json").read_text())
        info.write_text(original)
        moved = self.root / "outside the store"
        second.rename(moved)
        second.symlink_to(moved)
        self.install(2, daemon=True, fail=True)
        self.assertEqual((self.daemon / "current").resolve(), first)
        self.assertTrue((moved / "bin/codex").exists())

    def test_prune_keeps_unmanaged_entries_in_daemon_store(self):
        self.install(1)
        original = (self.cli / "current").resolve()
        for name in (
            "local-build",
            "unknown",
            "0.153.4+termux.99-aarch64-linux-android",
        ):
            shutil.copytree(original, self.store / name, symlinks=True)
        self.install(2, prune=True)
        self.assertFalse(original.exists())
        self.assertEqual(len(list(self.store.iterdir())), 4)

    def test_legacy_server_remains_eligible_until_its_explicit_migration(self):
        self.install(1)
        selected = (self.cli / "current").resolve()
        legacy = self.cli / "releases" / selected.name
        legacy.parent.mkdir(exist_ok=True)
        selected.rename(legacy)
        (self.cli / "current").unlink()
        (self.cli / "current").symlink_to(legacy)
        state = self.home / "app-server-daemon"
        state.mkdir()
        (state / "app-server.stderr.log").touch()
        self.install(2, update_guard_from_release=legacy.name)
        self.assertEqual((self.cli / "current").resolve().parent, legacy.parent)
        with patch.dict(os.environ, CODEX_INSTALL_DEFER_SELECTION="1"):
            self.install(2, daemon=True)
        (self.daemon / ".migration-current").rename(self.daemon / "current")
        self.assertEqual(self.install(2, prune=True), 0)
        self.assertTrue(self.visible.samefile(self.daemon / "current/bin/codex"))
        self.assertEqual(list(legacy.parent.iterdir()), [])
