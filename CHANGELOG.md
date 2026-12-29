# Changelog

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
