# Release automation checks

## Android privacy and request metadata

Starting with package revision 17, only an **unset** `analytics.enabled` selects
Android's privacy defaults. In this mode inference request metadata retains
`analytics_enabled=true`, while analytics collection and uploads, built-in
Statsig, custom OTLP exports and feedback uploads remain disabled. No analytics
queue, capture file or upload worker is created. Local feedback ZIP saving still
works. On an enrolled device, a gateway exporter explicitly required by the
organization for a given signal uses the upstream gateway authentication path.
A locally selected gateway follows the Android privacy default.

An explicit `analytics.enabled` value opts into the official interpretation of
that value, without an additional port-specific switch:

| User configuration | Request metadata | Analytics events | Built-in Statsig metrics | Custom OTLP and feedback |
| --- | --- | --- | --- | --- |
| Unset | `true` | Disabled | Disabled | Disabled by Android privacy defaults |
| `true` | `true` | Official enabled behavior | Official configured/default behavior | Follow their independent official settings |
| `false` | `false` | Disabled | Disabled | Follow their independent official settings |

To try official default reporting, put this in the user-level config and restart
Codex processes using that config:

```toml
[analytics]
enabled = true
```

Leave `otel` and `feedback` unconfigured for their official defaults. Explicit
OTLP collectors are independent of `analytics.enabled`; setting it to `false`
does not disable a configured collector. Feedback is also independently
controlled by `feedback.enabled`. To return to the Android privacy defaults,
remove the `analytics.enabled` entry and restart. CLI configuration overrides
follow the same rules; existing clients preserve their selected policy when
cloned or rebound to another authentication context.

Ordinary inference, authentication and feature configuration remain separate
from optional telemetry. Matching request metadata or enabling reporting does
not establish eligibility for a private model experiment. Normal inference
still sends task context, and account data-use settings remain separate.

## Release scheduling

`termux-release.yml` requests a check for the latest official stable release at
minute 37 of each hour. It skips the build if the corresponding Termux package
is already published. GitHub can [delay or drop scheduled events](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule).

`termux-upstream.yml` checks the release scheduler at minute 17 of each hour,
after a release workflow finishes, on relevant pushes, or on manual dispatch.
It retains `termux-release-schedule.json` as an artifact for 14 days. The job
summary lists the latest scheduled run, observed intervals and links to failed
jobs. Both workflows use GitHub Actions, so an outage can delay the monitor too.

Run the same read-only diagnosis locally with the following command.

```sh
python3 scripts/termux/check_release_schedule.py --output release-schedule.json
```

The diagnostic uses `GH_TOKEN` when available. It exits with status 1 if no
scheduled run arrived within the last 480 minutes (eight hours). This default
allows for GitHub delivery delays. The September 28, 2026 audit of 100 scheduled
runs found intervals of 111–403 minutes. Use `--max-age-minutes` to change the
alert threshold. A disabled workflow, an unresolved failure of the latest
scheduled run or a GitHub API error also returns status 1 regardless of the
threshold. A recent queued or running release counts as pending.

Only `event=schedule` with its original `created_at` timestamp advances the
scheduler's clock. A manual check, push-triggered run or retry can confirm release
logic. A failed run and its job links stay in the report. The monitor clears
its release alert when the exact Termux tag recorded in the prepare log has a
stable release published after that failure, with the Android archive, checksum
file and installer all uploaded. The summary links to the recovered release.
The original scheduled event continues to determine the timer's age.

When a scheduled check reports `release-needs-maintenance`, inspect the original
failed release run and repair its prepared source before dispatching a retry.
An `already-published` result should skip all build and publish jobs. Verify these
results in the release run's prepare log, rather than inferring them from the
monitor's success alone.
