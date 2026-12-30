# Changelog

## [1.1.3](https://github.com/hobbychive/Watcher/releases/tag/v1.1.3) · 2026-12-30

- Send once on the first eligible check after wake or reconnection, even more than five hours after a tracked reset if the next five-hour window is still unused. Keep the original deadline for duplicate prevention.
- Recover a saved Claude timer from v1.1.2 when the same account’s latest successful send and usage records match. Recheck current limits before sending.
- Recognize the end of a Claude five-hour window that still shows 0% after a successful automatic message. Watcher must observe the new timer before it ends and confirm that the window is idle afterward.
- Show the last successful Claude usage check when the five-hour timer is idle. Keep the normal expiry rules for weekly resets and windows already in use.

## [1.1.2](https://github.com/hobbychive/Watcher/releases/tag/v1.1.2) · 2026-12-29

- Keep scheduled wakes optional and require external power by default on macOS and Windows. Show the current source, cancel Watcher’s wake on battery or uncertain power, and recalculate on reconnection. Allow users to opt out of the power condition.
- Remove closed-lid assistance and all temporary sleep prevention. Watcher leaves sleep and display behavior to the OS throughout checks, delivery and follow-up. Existing wake choices and automatic message rules survive the upgrade.
- Reserve wake requests for the next eligible selected reset. When already awake, including on battery, normal account checks, bounded read retries and duplicate protection still apply.
- Preserve sign-in failures and account changes detected during a check interrupted by sleep. Discard outdated usage readings.

## [1.1.1](https://github.com/hobbychive/Watcher/releases/tag/v1.1.1) · 2026-12-29

- Fix a macOS launch environment where Claude Code could miss a saved subscription sign-in when `USER` was absent. Recheck an external sign-in without starting another browser login.
- Separate first-run setup, folder trust and usage discovery. Review the executable and dedicated folder, open Claude Code in a terminal on request and return to check usage. No test message is required.
- Show short, copyable Claude failure codes. The report contains the Watcher version, platform, service and stage. No diagnostic data is uploaded automatically.
- Keep other authentication methods intact. If the account is identified but the plan label is missing, show supported usage in read-only mode and block delivery.

## [1.1.0](https://github.com/hobbychive/Watcher/releases/tag/v1.1.0) · 2026-12-29

This release includes the weekly limits, per-service quota display, optional wake scheduling and standalone runner introduced in 1.1.0-beta.1. Existing users can check **Settings → Updates** and choose when to install. Guided setup and wake scheduling remain experimental.

- Connect an existing Claude Code or Codex sign-in from the dashboard. If the official client is missing, approve a verified local download and sign in through the provider’s browser flow. Existing CLI paths remain available.
- Gate new auto-send rules on fresh subscription readings. Show only reported windows, including weekly-only plans. A new five-hour timer is tracked separately from a successful message.
- Keep confirmed resets pending across preflight failures. Claim them once, immediately before dispatch. Discard stale reads after sleep, stop wake requests on expired authentication and turn off auto-send on account changes.
- Add English and Korean Mac first-launch instructions, [connection verification](docs/connections.md) and device-specific sleep guidance.

## [1.1.0-beta.1](https://github.com/hobbychive/Watcher/releases/tag/v1.1.0-beta.1) · 2026-12-29

- Show Claude Code’s all-model weekly limit alongside its five-hour limit on the dashboard and in the menu. The weekly limit still gates five-hour sends.
- Choose **Used** or **Left** independently for each service. Both windows follow the selection, including in the tray. Changing this setting preserves queued checks and delivery rules.
- Optionally request a wake near eligible resets on macOS and Windows. macOS requires approval each launch. Closed-lid assist on AC power is optional. Windows shutdown ends the session.
- Retry reads for a short period while the network reconnects. A timer cannot authorize a message. Each delivery still needs fresh verification.
- Add a [standalone runner](docs/runner.md) for a separate always-on Linux or macOS host. Use only one sender per account.

Physical closed-lid wake and Windows sleep transitions remain unverified. See [power options and limitations](README.md#sleep-closed-lids-and-shutdown).

## [1.0.1](https://github.com/hobbychive/Watcher/releases/tag/v1.0.1) · 2026-12-29

- Keep service names on the left and line up usage or status at the right edge of the macOS menu and Windows tray menu.
- Size macOS rows with the system menu font so Korean and English text, single percentages and both Codex windows fit.

## [1.0.0](https://github.com/hobbychive/Watcher/releases/tag/v1.0.0) · 2026-12-29

The first standalone release of Watcher for macOS and Windows.

- Monitor Claude Code’s 5-hour window and the 5-hour and weekly Codex windows your account reports.
- See usage, local reset times, availability and recent activity. Pause either service or both from the dashboard.
- Run from the macOS menu bar or Windows system tray. Optionally start at login and receive notifications.
- Send a new message after a confirmed reset. Auto-send starts off and never resumes a previous conversation. One-shot delivery and a 100% exhaustion requirement are optional.
- Keep message and reply content out of activity. Verify per-delivery workspace ownership before cleanup and recover registered workspaces after interruptions.
- Choose English or Korean, light or dark appearance and an optional signed update check.

### Release checks

The macOS package is universal. It was run on Apple Silicon with Claude Code 2.1.358 and Codex CLI 0.180.0. Delivery tests used local CLI doubles. The Windows x64 NSIS installer was cross-compiled and inspected on macOS. A Windows runtime test is still pending.

The macOS app is ad hoc signed and lacks Apple notarization. The Windows installer is unsigned by Authenticode. Tauri update signatures and SHA-256 checksums are included.
