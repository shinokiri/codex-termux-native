# Native Termux port

Development of this port started from official `openai/codex` commit
`ac192cd7937b0d73edc6dffe009940ae53782dd4`. It implements Android adaptations
independently. No third-party Codex fork patches or release binaries are used.

## Version identity and upstream updates

Runtime version fields match the exact official Cargo version. A build of
`rust-v0.155.0` reports `0.155.0` in the CLI, TUI, package manifest and client
build information. The existing `STABLE_GIT_COMMIT` stamp identifies the official
upstream commit. Development main keeps its upstream `0.0.0` placeholder.

The actual fork source commit, dirty state and packaging revision remain in
`BUILD-INFO.json`. Release tags and installation directories use an internal key
such as `0.155.0+termux.9` so an adaptation fix can update the same official
version. The updater reads that key from the local build metadata; it is not
used as the runtime version. Existing installations with the older version
suffix can upgrade normally.

`scripts/termux/upstream.json` records the integrated official commit and the
latest stable release reviewed. Update the commit only after integrating its
source; `latest_release_seen` is a review checkpoint, not a claim that the release
is incorporated. Check both official channels without compiling anything:

```sh
python3 scripts/termux/check_upstream.py
```

`Termux upstream status` runs periodically and after release workflows, and also
supports manual diagnostics. It reports new upstream releases and the observed
release schedule; a successful status check does not mean the new package is
published. The `Termux release updates` workflow implements the release pipeline:

1. Read the latest published, non-prerelease official release. An unchanged
   release/revision does not start another build.
2. Check out its exact official tag and apply only our Android delta, measured
   from the recorded upstream baseline. This avoids merging unreleased main
   features into a package bearing a stable release number. Publish the prepared
   source to `termux/releases/<version>` without rewriting any branch.
3. Run formatting, installer/update and selected CLI/compatibility regressions,
   plus the real Android build and ELF/package checks against that source commit.
   Reuse V8 when its inputs match. Cache hits fetch only the pinned license
   sources, skipping the remaining V8 compiler dependencies. A changed locked V8
   version still requires reviewing the source pin and binding patch.
4. Create a draft GitHub release, upload the package, checksums and installer,
   verify their digests, then publish it. Only a newer official version or
   packaging revision becomes latest; a late older build cannot move the channel
   backwards. The publisher re-reads latest after uploading the assets. A draft
   retry updates its source identity before uploading replacement assets. An
   existing tag must already match the validated source. Failures leave the
   previous published release available to clients.

The source branches keep the controller's reviewed workflow files unchanged;
the built-in CI token cannot write workflows. Their product source is the exact
official tag plus our Android delta, but their Git parent is the controller
commit so the push does not import upstream workflow history. Each job checks
out the immutable prepared source. `BUILD-INFO.json` records that source commit
and the official tag's commit; the Actions run's head identifies the controller.

GitHub does not send an upstream repository's `release` event to a fork.
The release workflow on `termux/native`, the default branch, checks for new
releases at minute 37 of each hour. GitHub may delay or skip scheduled runs.
To request an extra check, run the workflow manually or send an
`upstream-release` repository dispatch. The workflow uses the repository's
built-in GitHub token and needs no OpenAI API key or separate hosting service.

A `termux-build-*` tag records each attempted version and revision so later
scheduled checks skip that build. `Retry failed Termux releases`
responds to a failed or timed-out release run with at most two failed-job reruns,
with a one-minute pause before each retry. GitHub retains successful jobs and
their artifacts, so retrying publication does not compile Android again. A
retried prepare job can resume past its original attempt tag. Cancelled runs
are not retried; a third failed attempt stays failed for maintenance.
A failed source application retains conflict diagnostics. Fix the adaptation
and use the release workflow's `retry` input; an existing prepared source branch
is reused on retry. To publish a new Termux fix for the same official version,
increase the `revision` input. Published release assets are not replaced.
Pushing a change to the release controller also retries the current attempt;
unchanged scheduled checks do not. The release concurrency group queues pending
runs with GitHub's `queue: max`, so a scheduled check does not replace a pending
repair. Up to 100 runs may wait; GitHub rejects additional runs when full.
Source preparation aligns versions for explicit and implicit workspace members
and runs `just bazel-lock-update` before committing. Retries preserve source
fixes already on the prepared branch while refreshing these generated locks.
Unchanged release checks finish before installing build tools.

For a device-validated maintenance release, dispatch with `publish=false`. All
source preparation, regression gates and Android packaging still run, but the
candidate stays in the workflow artifacts. After checking it on a device, use
`scripts/termux/release.py publish` with that artifact's exact version and source
commit. Scheduled updates continue publishing after their validation gates.

The release controller checks formatting before starting native and CLI regression
compilation. The CLI regression job disables test-profile debug assertions to compile the
release-only update paths, while leaving optimization off. Update-popup tests
run separately with the same build targets so an empty selection fails without
rebuilding a different feature selection. The CLI entry-point test launches a
standalone-layout binary with a local fake downloader, executes the returned
installer, and checks both success and failure without downloading an update.
The native update-command regression also covers empty and partial failed
downloads: neither executes the installer, and both retain curl's exit status.
The existing daemon tests run in the same job.

## Scheduled updates on Android

The scheduled updater can install the new package while a task runs. It asks
the managed server to exit only when there are no connected clients, running
turns, or submissions in progress. A connected window protects an unsent
draft even between turns. A busy or unresponsive server stays up. The next
scheduled check can retry the handoff, including for a packaging-only update.
An older updater already running during the first upgrade still follows its
original shutdown policy. Explicit updates, restarts and stops retain their
usual behavior and can interrupt work.

## Copying in Termux

Use **Ctrl+O** to copy the last completed response as plain-text Markdown.
Enter **`/copy`** to select the whole response or an individual block. In
fullscreen mode use the arrow keys and Enter. In terminal scrollback mode
choose an item in the picker. Esc cancels. Use the built-in command with
slash commands enabled. A leading `!` runs a shell command in the conversation.

In a local Termux window, install the matching Termux:API Android app and
run `pkg install termux-api coreutils`. Keep Termux in the foreground to
allow verification. Codex passes the text to `termux-clipboard-set` on stdin.
After a successful write it checks the bytes with `termux-clipboard-get`.
An unavailable read leaves delivery unconfirmed. A mismatch or write failure
reports an error without a second write. When the helper cannot start, Codex
can request an unconfirmed OSC 52 copy of up to 6,138 UTF-8 bytes. SSH and
multiplexer sessions retain their existing terminal routing.

Whole responses retain the original line endings and trailing whitespace
when the source agrees with the visible Markdown. Hidden directives and
follow-up prompts stay hidden. Copy feedback is transient. A recognized
`/copy` skips composer recall and command ranking on Android. Neither action
submits a turn or sends the copied text back to the model. Android and
keyboard clipboard history are controlled separately.

## Android notifications and terminal title

For native Android notifications, install the matching Termux:API app and the
`termux-api` package in Termux. Allow Termux:API to post notifications. Add the
following keys to the existing `[tui]` section in `~/.codex/config.toml`.

```toml
[tui]
notifications = true
notification_method = "termux"
notification_condition = "unfocused"
```

This is opt-in. Each notification uses the conversation name when available,
or `Codex` otherwise. The name and a short plain-text reply or question may
appear on the lock screen. Approval previews omit commands, paths and server
names. Each conversation updates its own notification. Review and answer
requests inside Codex. Subagent replies stay in Codex. Their questions and
approval requests can still notify you.

Replies use the usual Termux:API channel. Questions (a question mark) and
approvals (a shield) use the high-importance `Codex requests` channel when
supported. Android decides whether to show a pop-up. Check that channel in
the Termux:API notification settings to change its behavior. Older versions
without channel support fall back to the usual channel.

Tap a notification to return to its conversation in the running Codex window.
The tap asks Android to bring Termux forward and uses the same navigation as
a conversation link. If the command center covers the selected chat, a tap
returns to its composer and keeps your draft. It never submits an answer or
grants approval. Android must provide Toybox with Unix socket support. If Android
blocks the foreground request, reopen Termux manually. If you use several
Termux terminal sessions, select the one running that Codex window.

Each window keeps up to 32 live tap targets. Replacing or tapping an alert
retires its previous target. Exiting Codex also expires the targets.
A tap uses a private local socket. The preview stays out of the shell command.

With `"unfocused"`, the displayed conversation stays quiet while you are
looking at it. Live replies, questions and approvals for other conversations
connected to this Codex window can still notify you. Restoring history does
not trigger a new alert. Codex also checks Android's scheduling group when
an event arrives. This best-effort hint applies to the whole app and varies
by device. Some Termux versions do not report switches between terminal
sessions. Use `"always"` to receive alerts even for the displayed conversation.

If Termux shows frequent title popups while another session is working, set
`terminal_title = ["thread-name", "project-name"]` under `[tui]`. This keeps
chat animations and removes the title spinner.

## Upstream 0.171.0 integration

This release uses official `rust-v0.171.0`, including the default TUI workspace,
thread-specific drafts and the updated CLI. On Android the OAuth store continues
to use the native file-lock adapter, and the TUI refreshes rate limits on demand.

HTTP response decoding and OTLP HTTP export now need the zstd 0.13 API. Their
lock entries select zstd 0.13.5 and zstd-safe 7.4.1. The existing zstd 0.14.3
and zstd-safe 8.3.0 consumers share zstd-sys 2.1.3 with the new path.
These versions include the applicable RustSec fixes.

## Upstream 0.170.0 integration

The source baseline is official `rust-v0.170.0`. The bundled catalog includes
GPT-6.2 Sol and Astra, with Sol selected by default. The Android port retains
the upstream WebRTC negotiation and oversized WebSocket request fixes.

The Cargo and Bazel locks include the XML dependency updates from
[OpenAI PR #62068](https://github.com/openai/codex/pull/62068). The Android
checks use the advisory decisions from
[OpenAI PR #62067](https://github.com/openai/codex/pull/62067) for the
unmaintained `chrono` dependency and three DNSSEC advisories affecting Hickory
0.25.2. The native check verifies that DNSSEC is disabled for this dependency
on Android with all workspace features enabled.

## Upstream 0.169.0 integration

The 0.169.0 integration used official `rust-v0.169.0`. Android keeps upstream's
terminal workspace, provider onboarding, project-trust enforcement and session
startup changes. The installation ID moved to `codex-runtime-agent-instance`;
its Android adapter retains shared reads, exclusive initialization and rechecks.
Thread writers retain upstream's shared coordination and nonblocking cleanup.
The native checks now include runtime-agent-instance regression tests.

The new WebSocket revisions and V8 cppgc alignment fix remain intact. The V8
Rust wrapper is rebuilt; its C++ engine, Android bindings and build inputs match
the existing verified cache. Source preparation rejects an unreviewed wrapper
revision even when its version number and cached engine inputs appear unchanged.
The package records the Rust wrapper source separately from the engine revision.

Canonical Cargo and Bazel locks retain the earlier dependency fixes and advance
`zip` to 9.5.1, `zstd-safe` to 8.3.0 and `zstd-sys` to 2.1.3. Upstream now includes
the SQLite 3.54.1 and OpenSSL fixes previously backported by this port. The
reviewed crypto-bigint, pin-utils and Hickory exceptions remain: Hickory 0.26.3
on a new dependency path does not fix Rama's remaining Hickory 0.25.2 path.

The five additional DNSSEC-only advisories from [official PR #61156](https://github.com/openai/codex/pull/61156)
are covered by matching reviewed exceptions. Native CI verifies that Hickory's
DNSSEC features remain disabled even with all Android workspace features enabled.
Reassess these exceptions before enabling DNSSEC; remove them after Rama moves to
the fixed Hickory dependency graph. The earlier parser/DNS memory advisories above
remain unresolved and are not covered by the DNSSEC feature argument.

Client version, originator, authentication and model-catalog logic remain those
of the corresponding official release. Android still reports its actual platform
and terminal details. Android's default analytics setting also changes the
`analytics_enabled` value sent in inference metadata. Server-side rollout rules
are not public: an unchanged model catalog or requested model name does not prove
eligibility for a hidden backend model-routing experiment.

## Upstream 0.167.0 integration

The 0.167.0 integration used official `rust-v0.167.0`. The integration retained
upstream's agent command center, backend switching and draft preservation,
provider-independent history, image thumbnails, network-approval cleanup and
bounded Code Mode output. Package updates retain upstream's Unix working-directory
isolation. The Android build continues to use Rust 1.99.1 and the verified
V8 152.2.0 C++ archive and bindings.

The new credential commit sidecar lock uses the existing Android file-lock
adapter, preserving upstream's compare-and-save serialization and five-second
wait bound. Network-approval regression fixtures use the same adapter. The
upstream TLS error-chain implementation supersedes the port's equivalent fix.

The corrected `tonic` 0.14.9 and Zstandard dependency stack remain. `zip` is
updated to 9.4.1, retaining its explicit archive features and bzip2 backend.
`libz-sys` is updated to 1.1.31, addressing RUSTSEC-2026-0418 without adding an
advisory exception. Cargo and Bazel locks are regenerated together. The existing
crypto-bigint exception described below remains unresolved.
The port also backports the reviewed unmaintained-dependency exception from
[official PR #59638](https://github.com/openai/codex/pull/59638) for
RUSTSEC-2026-0441. `pin-utils` remains transitive through AWS Smithy and
`loom` under `tokio-graceful`; the advisory lists no patched release. Remove
this exception when those dependency paths drop `pin-utils`.

The installer retention fixture compiles a small native process instead of
renaming a system utility. This avoids multicall coreutils dispatch while still
checking that live and late-starting executables in an old release prevent that
release from being pruned.

Startup regression fixtures backport the recorder cleanup from
[official PR #59369](https://github.com/openai/codex/pull/59369). Tests that
intentionally interrupt an in-flight startup cancel and await their recorder,
retaining the request assertions and bounded cleanup. The Unix updater test
also passes the fork's explicit pruning argument while retaining upstream's
working-directory isolation assertions.

## Upstream 0.166.0 integration

The 0.166.0 integration used official `rust-v0.166.0`. Android retains the
Rust 1.99.1 and V8 152.2.0 build recipe. The upstream Bazel V8 changes remain in
the source tree; the Android package continues to use its verified NDK build.

The relocated NFS migration lock, cross-process session index lock and Git
baseline lock use the Android file-lock adapter. Rollout maintenance explicitly
unlocks on guard destruction, and writer coordination retains upstream's
30-second timeout. The release gates exercise these paths alongside daemon
lifecycle, WebSocket recovery and installer regressions.

The package now includes the upstream standalone `codex-exec-server` executable
and advertises it through `execServer` in the package manifest. The installer
checks advertised executors while accepting older packages without this field.
The Android smoke check also runs the standalone executor's version entry point.
The executor regression stages a package manifest before checking its runtime
version: unpackaged source builds intentionally report `0.0.0`. Rust 1.99.1
Clippy corrections and the halfwidth sound-mark debug snapshot are retained;
the snapshot's rendered cells, styles and grapheme-boundary checks are unchanged.

Code Mode now compresses gRPC responses with Zstandard. `tonic` is updated to
0.14.9 so this new path uses the corrected `zstd` 0.14.3 stack already used by
archive handling. The four compression-advisory exceptions in upstream 0.166.0
are unnecessary once the locked graph contains only these corrected versions.
The previously documented crypto-bigint exception remains until its legacy
elliptic-curve dependency paths can be upgraded.

## Upstream 0.165.0 integration

The 0.165.0 integration used official `rust-v0.165.0`. The existing Android
patches apply to this release, including the Rust 1.99.1 and V8 152.2.0 recipe.
Upstream replaces the old MCP OAuth credential helpers with scoped credential
stores. The native gate now runs the OAuth module's tests, covering credential
caching, fallback and store locking, instead of selecting removed test names.
New marketplace and external-memory test fixtures also use the Android lock
adapter, matching the production lock calls they coordinate with.

Zstandard is updated to `zstd` 0.14.3, `zstd-safe` 8.2.0 and `zstd-sys` 2.1.2.
`zip` 9.1.3 uses the same corrected Zstandard stack while retaining the port's
explicit archive features and bzip2 backend. This addresses RUSTSEC-2026-0391,
RUSTSEC-2026-0398, RUSTSEC-2026-0403 and RUSTSEC-2026-0410 through dependency
updates. The release gate also exercises protocol export and feedback archives.

For RUSTSEC-2026-0387, the port backports the reviewed exception from
[official PR #57206](https://github.com/openai/codex/pull/57206) to both audit
configurations. `crypto-bigint` 0.5.5 remains required through `elliptic-curve`
0.13.8 by age, AWS login, user verification and WebRTC. This exception does not
fix the potential timing leakage in private-key or session-secret operations.
Remove it when all those dependency paths use `crypto-bigint` 0.7.6 or later.

## Upstream 0.164.0 integration

The 0.164.0 integration used official `rust-v0.164.0`. Android file locking
follows the relocated provider OAuth storage and covers marketplace staging,
configured diagnostic directories, mention-selection history and database
maintenance. The daemon retains upstream's configurable package entrypoint and
shared socket-binding implementation. Its split package tests remain part of
the Termux CLI release gate.

The Windows MXC SDK is excluded from Android dependencies because its engine
dispatch requires desktop-only modules. Android continues to report MXC as
unavailable and rejects its launcher. Native CI runs the existing desktop policy
conversion tests and checks that the Android dependency graph excludes the SDK.

The Android build uses Rust 1.99.1 and V8 152.2.0 with matching source and Android
dependency pins. The existing target-specific binding patch still applies.
The package updates `ctutils` to 0.4.5 for RUSTSEC-2026-0385; other external
locked package versions match this upstream release. Termux retains explicit
package pruning, while the desktop installer keeps upstream's automatic cleanup.

## Upstream 0.155.0 integration

The 0.155.0 integration used official `rust-v0.155.0`. Android writer locking now lives
in `codex-rollout`, including the new publication probe; both writer ownership
and publication coordination use the same Android `flock` adapter. Native CI
runs the relocated writer-lock regressions before publication.

The shell snapshot PATH adaptation now applies to the new capture module. Its
regression uses the new snapshot decoder and still checks a prefix containing
spaces, shadowing shell functions and NUL-delimited multiline values. The daemon
retains the upstream update scheduler, guarded installer and updater replacement.
Packaging revision 9 also recognizes stable Android packages with numeric Termux
revisions, so latest-channel managed installs can start their updater.

WebSocket recovery, telemetry defaults and TUI idle polling changes remain in the
release source. The Android ten-second idle disconnect is removed: the Responses
transport now matches upstream, preserving connection reuse across long tool waits.
Recovery uses the upstream transport reset method so the new
authentication-owner generation is preserved.
The official account-switch invalidation remains active: same-account recovery
retains turn routing, while a changed account discards the previous routing and
incremental response state. Integration tests exercise both recovery cases.
V8 remains pinned to 150.4.0.

## Client update experience

Starting with packaging revision 9, a managed start (including `codex agents`)
ensures one background updater for a stable latest-channel Android package.
It checks after five minutes, then hourly by default, using the Termux release
channel and `sh` from Termux's `PATH`. Pinned releases, development packages and
prereleases remain excluded. `codex update` remains available, and
`codex app-server daemon update` requests an immediate managed update.

The first explicit update of a daemon that still shares the CLI installation
moves it to its own package. On Android, migration checks the CLI version
against the Termux revision in `BUILD-INFO.json` and the full release directory
name. The CLI continues to report the upstream version.

An older CLI can finish installing the new package and then report
`prepared daemon version does not match its release`. Let active work finish,
then run `codex app-server daemon update` from the newly installed CLI to
complete migration. The failed check leaves the previous selection in place.

The upstream updater can restart a running app-server after an executable change;
clients may briefly reconnect, with the upstream thread recovery flow retained.
Configure it in `$CODEX_HOME/app-server-daemon/settings.json` (by default under
`~/.codex`), preserving any other existing fields:

```json
{ "updater": { "autoUpdateEnabled": true, "updateIntervalMinutes": 60 } }
```

On Termux, `codex app-server daemon stop` stops both the app-server and its updater.
It preserves the automatic-update preference; the next managed start recreates
one updater when enabled. This does not install a boot service or enable remote
control. After reboot, launching `codex agents` or starting the daemon restores it.
Earlier packages adapted the updater's URL and shell but did not recognize
Android install names, so their background updater never started.

Android builds check this repository's completed releases, display the existing
update prompt, and run the native installer through `codex update`. The version
comparison includes the upstream version and the local packaging revision,
while visible version numbers use the upstream version. Update state
uses `version-termux.json`, so an old official-channel cache cannot announce a
package before its Termux build exists. This retains the upstream startup check
and cache behavior: the background check refreshes metadata for a later startup;
it is not a server push to an already-running session.

The shell installer is the official installer with Android target, release-source
and package-layout adaptations. It verifies downloads and switches the complete
CLI/code-mode-host package together. Failed downloads leave the current version
selected. Sessions and authentication files are not replaced. Ripgrep continues
to come from Termux rather than a bundled Linux binary.
`codex update` first downloads the entire installer into its shell process and
executes it only if curl succeeds. It preserves both download and installer
failure statuses without adding retries or temporary script files.

### Shared packages on Termux

Starting with `0.180.0+termux.20`, the CLI and the dedicated background server
can select one copy of each published Android package. For example, both
`packages/standalone/current` and `packages/app-server-daemon/current` can
point to `packages/app-server-daemon/releases/0.180.0+termux.20-aarch64-linux-android`
under `CODEX_HOME`. Each link targets a fixed release. A daemon-only upgrade
leaves the CLI version and its update preference alone. Different versions need
separate files until the two selections agree again.

The first installer to acquire the package lock downloads and verifies the
archive. The other reuses the complete package for that exact revision. Starting
a daemon from this CLI also reuses the installed files. The stable CLI command
remains `~/.local/bin/codex`. Deleting the daemon package directory by hand
can therefore break the CLI.

Older daemons that still share the CLI selector retain their original layout
until a manual daemon update completes migration. The next CLI installation can
adopt the shared release. Unpacked development builds and local pins have their
own lifecycle.

### Install and clean up

For a first installation, run the following commands.

```sh
curl -fsSL https://github.com/shinokiri/codex-termux-native/releases/latest/download/install.sh | sh
# Subsequent updates:
codex update
```

Older manually unpacked candidates need that initial installation once. The
installer prints any required PATH setup instructions.

To update and reclaim unused old installed packages in one command, run:

```sh
codex update --prune
```

The installer verifies the visible command before pruning both the old CLI
directory and the shared store. It preserves the CLI selection, the daemon
selection even when stopped, any pending migration and packages in use by
running processes. A failed installation or executable verification skips pruning.

When upgrading a split installation, the CLI step can finish before the daemon
has moved off its old package. After both have updated and old sessions have
exited, running `codex update --prune` again reclaims that package without
downloading another copy of the current archive.

If the old server still holds the files after your tasks have finished,
you can stop it and repeat the update.

```sh
codex app-server daemon stop
codex update --prune
```

Restart Codex normally after updating. The server starts again when needed.

If your installed CLI predates `codex update --prune`, use the current installer
once to update and clean up:

```sh
codex_installer=$(curl -fsSL https://github.com/shinokiri/codex-termux-native/releases/latest/download/install.sh) &&
  printf '%s\n' "$codex_installer" | CODEX_NON_INTERACTIVE=1 sh -s -- --prune-after-install
```

For cleanup without updating, close all Codex processes and use the installer's
standalone cleanup operation:

```sh
codex_installer=$(curl -fsSL https://github.com/shinokiri/codex-termux-native/releases/latest/download/install.sh) &&
  printf '%s\n' "$codex_installer" | sh -s -- --prune
```

`--prune` removes unused older package and legacy platform-npm installs, along
with temporary files left by interrupted installations. It validates `current`
before cleanup and leaves unrecognized directories alone. Before removing an old
package, it checks the user's processes for executables, working directories,
and mapped files inside that package. A package is retained if it is in use or
process inspection is incomplete. Only the CLI ancestor performing this update
is exempt; running sessions, daemons, helpers, and unrelated update processes
remain protected. After these processes exit, rerun cleanup to remove the package.

This protection is included starting with packaging revision 9. Pruning does not
reserve an extra rollback version. It uses the existing installer lock and does
not download a version, change PATH, or remove sessions, authentication or
configuration. Normal installation and `codex update` without `--prune` retain
older packages. Do not manually launch a binary from an old package during cleanup.

## Status

The first published package, based on official `rust-v0.153.4`, passed the
[release workflow](https://github.com/shinokiri/codex-termux-native/actions/runs/34053785175):
Android CLI/code-mode host/probe linking, ELF and archive checks, selected
CLI/session/update regressions and native compatibility tests. The user has
reported successful installation and ordinary use on Termux. This is not a
record of completing every device smoke scenario.

Packaging revision 2 was published on 2026-09-07 from source
`628e04690892926ae683d00c279df3b91f3864af`, with runtime version `0.153.4`.
Its [build and regression gates](https://github.com/shinokiri/codex-termux-native/actions/runs/34119609682)
all passed. A missing-tag API lookup initially blocked publication; the
[publication recovery](https://github.com/shinokiri/codex-termux-native/actions/runs/34128172122)
used the same verified artifact after testing the controller fix, without
rebuilding Android or V8. All three published asset digests matched the artifact.

| Area                      | Implementation                                                                                                                                                                                | Validation still required                                                                            |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| File locks                | Android `flock`, standard library elsewhere; including rollout writer and publication locks                                                                                                   | Device filesystem tests; 5 Linux semantic tests and Android API compilation passed                   |
| OpenSSL                   | Android-only vendored build feature; Android CLI and network-probe linking passed                                                                                                             | Device handshakes; this does not configure certificate roots                                         |
| DNS                       | Target Android/Bionic so system resolution can follow Android networking                                                                                                                      | Native binary DNS and HTTPS tests with the user's TUN                                                |
| TLS certificates          | Both locked `openssl-probe` versions recognize Termux's CA bundle; nested TLS errors retain their classification                                                                              | Device HTTPS and WSS roots; 10 existing CA integration tests passed                                  |
| V8 / code mode            | Exact `v8 = 150.4.0` Android source compilation, paired cache verification and code-mode host linking passed; Android binding-header patch; NDK compiler builtins selected for the final link | V8 sandbox and code-mode execution on device                                                         |
| PTY                       | Android provides `openpty` since API 23; no replacement added                                                                                                                                 | NDK link probe and Rust Android API checks passed; device shell, resize and interrupt pending        |
| Shell and local MCP tools | Android shell discovery uses validated `$SHELL`; snapshot v2 resolves `env` through `PATH`; stdio MCP children inherit Termux execution variables                                             | Targeted shell tests and Android build passed; broader device subprocess checks remain               |
| Credential storage        | Reject keyring's entry-local mock save so automatic mode uses the existing file fallback                                                                                                      | Real mock-backend regression and existing MCP fallback checks added; device login pending            |
| Process sandbox           | Upstream has no Android process-sandbox backend                                                                                                                                               | Permission and approval behavior on device; executor requests that require a sandbox are unsupported |

The upstream shell snapshot capture finds `env` through `PATH`,
supporting Termux's prefix while bypassing same-named shell functions. A shell
regression covers a prefix containing spaces and NUL-delimited multiline values.

Codex's OS process sandbox is separate from V8's internal sandbox. The upstream
platform selector returns no process-sandbox backend on Android. Local direct
launches can consequently use `SandboxType::None`; a workspace or read-only
profile alone does not establish OS enforcement. The exec-server path instead
rejects explicit sandbox requests with `sandbox intent cannot be enforced on
this executor`. This affects sandboxed snapshot-v2 launches when that feature
is enabled. This branch retains upstream permission defaults and does not add
an Android process-sandbox backend.

The new file-lock crate preserves contention and real I/O errors. Unsupported
filesystems do not silently receive permission to enter critical sections.
Closing the last descriptor or terminating a process releases the kernel lock.
There is no directory-lock fallback or stale-lock cleanup protocol.

Linux tests exercise both the standard-library backend and the actual Android
`flock` implementation, including cross-process interoperability. A separate
Android target check catches conditional-compilation errors. Neither establishes
that every Android filesystem supports locking.

## Responses WebSocket recovery

This fork keeps the provider's fast stream retry budget. With the existing
`unbounded_connection_retries` feature enabled (the default), an interactive
sampling request that still encounters WebSocket stream failures or connection
timeouts waits and retries WebSockets at 5, 10, 20, 40 and then at most 60 second
intervals, honoring an explicit server retry delay. Disabling the feature
restores bounded retries. Terminal API errors retain their existing handling.
The extended stream retries apply only to foreground sampling. For a service
restart (WebSocket close code 1012), the default policy retries the same user
input on a fresh socket. With bounded retries, exhausting the fast retry budget
switches the request to HTTP.

Starting with `rust-v0.178.0`, the upstream client owns fallback, stale socket
invalidation and recovery. On Android the cooldown is 30 seconds, including
when a proxy rejects the WebSocket upgrade with HTTP 426. A longer server retry
deadline takes precedence. Other platforms use the upstream five-minute
cooldown and keep HTTP for the session after an upgrade rejection.

Only a new foreground sampling or compaction request can reopen the socket.
The client replays the conversation without a previous response ID and keeps
the turn's routing token only for the same account. Active HTTP requests finish
normally. No background probe runs while the conversation is idle.

The regression tests cover repeated disconnects beyond the fast retry budget,
both fallback entry paths, cooldown across turns, successful WebSocket recovery,
and preservation of replies received over HTTP. They use local mock endpoints
and no model credentials. Linux checks exercise the upstream cooldown and
session-wide rejection policy. Android checks use the shorter cooldown for
both rejected upgrades and exhausted handshake retries.

## Development checks

The `Termux native checks` workflow runs on relevant pushes to `termux/**`; build
recipe changes use the separate Android source-build workflow. It uses
read-only repository permissions, pinned action revisions, no account credentials
for Codex, and three-day retention for small correction patches. It does not
publish packages or releases.

`Termux formatting and build-script checks` independently runs the build-script
tests and the complete `just fmt` command on code changes, including build recipe
edits. It installs the formatter tools on its own runner and does not wait for
the Android source build. The worktree must remain unchanged after formatting.

The Android source-build workflow builds and links the CLI, code-mode host
and network probe once. The native-check workflow keeps the focused behavior
tests and Android API checks, without duplicating that CLI build. Formatting
must pass before the release controller starts its Android build.

CLI, exec and TUI changes also run selected exec, session-resume and update
regressions on Linux through `just test`.

```sh
just test --locked -p codex-utils-file-lock -p codex-http-client -p codex-shell-command -p codex-keyring-store
# Run in codex-rs:
cargo check --locked -p codex-utils-file-lock -p codex-utils-pty -p codex-keyring-store --tests --target aarch64-linux-android
# Run from the repository:
just fix -p codex-utils-file-lock -p codex-http-client -p codex-shell-command -p codex-keyring-store --locked --examples
just fmt
just bazel-lock-update
# Build-script regressions (Python 3.11+, no V8 compilation or NDK required):
python3 -m unittest discover -s scripts/termux -p 'test_*.py' -v
```

Build-script tests cover repeated preparation with an already-applied patch,
real patch conflicts, clean and reproducible repackaging, and inclusion of the
C++ shared library only when a packaged executable needs it. The Android build
workflow runs these checks before installing tools or compiling sources.

The HTTP tests include both successful custom-CA handshakes and rejection of
malformed or empty CA files. A real certificate-error test exposed a nested
`io::Error` classification bug, which this branch fixes without changing trust.
Five Native-TLS-to-Rustls fallback tests also failed on the unmodified official
baseline. Diagnostic execution showed custom-CA configuration was being
introduced between the outer shell and test process. The check workflow now
scrubs those CA variables at the test-process boundary; this does not affect
Codex's runtime environment or custom-CA support. All five fallback tests then
passed. Temporary diagnostic instrumentation was confined to the baseline
worktree and has been removed from the check workflow.

The locked `keyring` 3.6.3 defaults to an in-memory mock on Android. A save
reports success but the next entry cannot retrieve it, suppressing the existing
file fallback in automatic credential-storage mode. The port rejects saves to
that actual mock backend; real keyring backends keep their existing behavior.
Reads and deletion still report a missing entry so fallback files remain
readable and removable. This is credential persistence, not a new storage format
or an additional encryption layer. Explicit keyring-only mode reports that a
persistent keyring backend is unavailable.

## Reference audit

`DioNanos/codex-termux` is a source of compatibility questions, not our code base.
Its documentation identifies browser login, certificate discovery, PTYs,
dynamic linking, subprocess environments and V8 as areas to investigate.
Its README and patch inventory disagree on whether a TLS-root adaptation is
still present; source and runtime evidence take precedence over those claims.

Model-instruction fallbacks, custom update servers, ignored locking failures and
stubbed operations are not prerequisites for an Android port. Each adaptation
must have an identified upstream limitation and retain real error reporting.

## Android candidate build

`Termux Android source build` uses Ubuntu 26.04, Rust 1.99.1, NDK
28.2.13676358 and Android API 29 (Android 10 or newer, ARM64). The SDK inputs
match the pinned Chromium build files: platform 37.0 and build-tools 37.0.0.
This SDK choice does not raise the runtime API floor to 37.

V8 starts at upstream `denoland/rusty_v8` commit
`2768994f664e8a6e3aba27503606c58339136e2a`; git submodules and the additional
Android repositories use exact commits. Our small patch gives V8's final
bindgen invocation Android target headers. It does not redirect the x64 host
tools to Android headers. Pointer compression and the V8 sandbox remain enabled.

The candidate contains `codex`, `codex-code-mode-host`, a network probe and the
optional smoke script. Rust's Android link command uses `-nodefaultlibs`, while
V8's ARM64 instruction-cache flush calls compiler-rt's `__clear_cache`. The
build therefore asks the target NDK Clang driver for its compiler builtins
archive, verifies that symbol is present, and links the archive statically. This
uses the pinned NDK runtime and adds no device shared-library dependency.
The NDK C++ shared library is included only if an
executable's ELF dependencies require it. ELF checks reject Linux executables and unexpected
shared-library dependencies. Relative library lookup avoids a launcher that
rewrites process-wide proxy or dynamic-library environment variables. The
build strips symbols and retains upstream's cross-crate ThinLTO release setting.
Packaging logs the size of each executable so release size and build time can be
compared with the previous locally optimized build. Device startup time and
memory usage still require measurements on Android.
Only the two delivered binaries and the probe are selected for compilation;
unrelated CLI binaries such as `logs_client` are not built. V8 builds use Cargo's
verbose mode to expose Ninja progress, including completed and running tasks
and elapsed seconds. The public Linux runner uses four compile jobs for V8 and
Codex and prints its CPU, memory and free disk resources before the build.
The upgraded workflow has its own concurrency group so it can run alongside
the initial bootstrap; later pushes to this branch still share one queue.
Changing job counts or progress logging does not invalidate the V8 cache because
the compiler configuration is unchanged. Preparation can be rerun with the same
patch, and repackaging replaces staged copies without deleting compiler outputs.

The build uploads the compressed candidate and checksum, retained for three
days. Its separate Actions cache keeps only this repository's compiled V8
archive, matching Rust binding, GN configuration and checksum manifest. Cache
keys match V8, Rust and NDK versions, target/API, GN settings, the binding patch
and a V8 build revision. Packaging-only edits do not invalidate this cache;
changes to V8 build logic outside those inputs must bump `V8_BUILD_REVISION`.
Required V8 flags are checked when V8 is built, and paired output hashes are
checked once before Codex consumes them. Saving this pair before compiling
Codex lets subsequent Rust fixes reuse it even if Codex compilation fails.
Source trees and other build intermediates are not uploaded. `BUILD-INFO.json`
records source revisions, V8 configuration, hashes and the unverified device
status. A successful compile does not establish working phone behavior.

The bundled `termux_probe` checks system DNS, HTTPS, and the TLS configuration
used for WebSocket clients without an explicit HTTP proxy. It uses no account
credentials. A full WebSocket upgrade, login, sessions, code mode and subprocess
execution still require separate device checks. Normal CA verification stays
enabled; the port does not hard-code a DNS service or disable TLS verification.

## Device smoke check

Once a candidate exists, the optional Python 3.10+ script runs its CLI and actual
code-mode host in a temporary directory, without an account or model calls:

```sh
python scripts/termux_smoke.py /path/to/codex-termux-native
# Additionally exercise Android DNS and verified TLS through the current TUN:
python scripts/termux_smoke.py /path/to/codex-termux-native --network
```

The script checks JavaScript execution, a Promise, a stored value across two
cells and clean host shutdown. The script itself still needs validation with
the candidate. Python is only a dependency of this optional check, not the CLI.
This does not test the interactive UI, MCP servers, account login or session
resume, and does not install the package or alter conversation archives.

Android uses the upstream Responses WebSocket transport, including connection
reuse and heartbeat handling between model requests. Version 0.155.0 removes the
previous ten-second idle disconnect. Traffic observations confirmed that the
old policy reduced idle communication, but did not establish its net battery
benefit. Long tool waits caused a new handshake and full request after expiry;
restoring upstream reuse avoids that cost and reduces transport maintenance.
Persistent idle connections may receive heartbeats again. This is a transport
tradeoff, not a measured battery-life improvement.

The built-in Statsig metrics exporter remains disabled on Android to avoid
periodic background uploads; explicitly configured OTLP exporters remain
available. This exporter sends metrics and does not read feature configurations.
That does not establish whether telemetry affects private server-side experiment
eligibility or analysis.

Android also uses startup, explicit status queries, inference notifications and
recovery events to refresh account usage instead of polling while idle. Analytics
event uploads default to off on Android and continue to honor an explicit choice.
The actual analytics state is sent as `analytics_enabled` in inference request
metadata, so this default is a server-visible difference from upstream.

Quota displays may remain stale while idle; startup, explicit status queries,
inference notifications and recovery events still refresh usage. Analytics can
be explicitly enabled when diagnostic event reporting is wanted. This enables
event uploads but does not override the Android-specific Statsig exporter block.

Release builds require CLI, native compatibility, WebSocket recovery, transport,
telemetry and mobile UI regressions against the same prepared commit. The
recovery test selection fails when the recovery scenarios are absent. Android
package validation also checks connection reuse through a long tool wait.
