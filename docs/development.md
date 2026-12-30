# Development

[Watcher](../README.md) · [Privacy](privacy.md) · [Contributing](../CONTRIBUTING.md)

## Set up

The project uses Node.js 22.14, npm, Rust 1.93 and Tauri 2. Install the [Tauri toolchain for your OS](https://v2.tauri.app/start/prerequisites/) including Xcode Command Line Tools on macOS or the MSVC C++ build tools and WebView2 on Windows.

```sh
git clone https://github.com/hobbychive/Watcher.git
cd Watcher
npm ci
npm run desktop
```

A development app can use the same local data directory as a packaged build. Quit the running copy first. For isolated testing, use a separate OS account or the automated tests. A browser opened directly on the Vite server does not have the Tauri bridge.

## Layout

| Directory | Purpose |
| --- | --- |
| `src/` | React views, TypeScript bindings, Tailwind and styles |
| `src/messages.json` | UI labels in Korean and English, in that order |
| `src/native.json` | English equivalents of native events, errors and tray messages |
| `src-tauri/src/cli/` | CLI discovery, subscription checks, PTY and JSON-RPC adapters, senders and process tests |
| `src-tauri/src/detector.rs` | Baselines, reset confirmation, blocked windows and pending delivery |
| `src-tauri/src/engine.rs` | Per-service ownership of checks, settings revisions and delivery lifecycle |
| `src-tauri/src/store.rs` | SQLite state, activity, delivery claims and cleanup receipts |
| `src-tauri/src/private_run.rs` | Exclusive workspaces, ownership checks and crash recovery |
| `src-tauri/src/desktop.rs` | Tauri commands, timer, tray, notifications and graceful quit |
| `src-tauri/src/desktop/connect/` | User consent, pinned platform packages, verification, private installation, progress and cancellation |
| `src-tauri/src/cli/login.rs` | Desktop-only Codex login protocol, URL validation and Claude Code native login |
| `src/Connection.tsx` | Localized connection dialog and explicit installer approval |
| `src-tauri/src/wake/` | Eligible resets, external power detection, a scoped macOS wake helper and a Windows timer |
| `src-tauri/src/delivery.rs` | Shared preflight, delivery and cleanup for both editions |
| `src-tauri/src/runner.rs` | Optional command-line edition for an always-on host |
| `src-tauri/src/updates.rs` | HTTPS update checks and user-approved installation |
| `tests/` | Playwright tests with simulated Tauri events and synthetic usage data |

## Tests

```sh
npx playwright install chromium webkit
npm test
npm run format:check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --no-default-features --lib
```

`npm test` runs the frontend build, Rust tests and Playwright suite. The Unix process tests create temporary CLI doubles, including a pseudo-terminal for Claude. They exercise stdin handling, cancellation, partial output, auth mismatches, timeouts and temporary files without sending any message to an external provider.

The last command tests the [runner](runner.md) without building the desktop UI. The macOS power test substitutes a recorder for `pmset` and checks the session protocol over a temporary Unix socket. It never requests administrator access or wakes the machine. The Playwright fixtures include reversed display modes, missing weekly data and both limits on each card. Test real sleep and wake separately on supported hardware before making a stable release.

The following optional diagnostics use installed CLIs and their normal subscription connections. They report only version and schema shape. They do not send a model prompt or approve trust requests. Pass the path of a trusted empty folder as the last argument for a Claude usage check. Without one, a temporary directory can cause a trust prompt that Watcher declines.

```sh
cargo run --locked --manifest-path src-tauri/Cargo.toml --example check_limits -- codex
cargo run --locked --manifest-path src-tauri/Cargo.toml --example check_limits -- claude /absolute/path/to/empty-folder
```

## Reset logic

The first successful sample establishes a baseline. Each service has independent in-flight state. A reset normally requires a previously used window, a passed deadline and lower utilization with either an advanced deadline or zero usage and no new timer. A selected reset can wait for a second limit to recover. A later reset of the same window supersedes its pending event. Weekly resets and resets into a running window expire one corresponding period after the original deadline, seven days or five hours. Backward wall-clock jumps invalidate pending events that would now lie in the future.

Claude can report a running five-hour timer at 0% after a short turn. For recurring sends from idle, a successful receipt and the same rule and account allow the tracker to associate one observed deadline with that turn. The dispatch timestamp comes from the SQLite claim, even when sleep delays the reply. The deadline must be in the future, no more than five hours after dispatch, and present in a complete reading. A subsequent fresh 0% reading with no timer after that deadline confirms the reset. A moving deadline, an unconfirmed send or a first idle reading cannot qualify by itself. The marker survives a restart and is cleared on disarm or a change of account. Scheduling still requires an observed deadline and the normal power checks.

A confirmed reset into an idle five-hour window keeps the original deadline for deduplication. The first fresh, complete reading that shows 0% with no timer and available capacity can trigger a send, including more than five hours after the deadline. A missing row cannot authorize it. Any observed use or new timer cancels this pending start, including a timer seen in the final Codex check. An expired weekly event does not gain this exception. The send gate applies the same rule immediately before the atomic claim.

For v1.1.2 state without the Claude timer marker, Watcher can restore a retained zero-percent deadline only when the same account’s latest claim succeeded, the deadline falls within the following five hours, the enabled rule permits recurring sends and the last sample is consistent. No new deadline is inferred from the receipt. Explicitly cleared state is never imported again.

A delivery requires all known windows and positive availability evidence. The Codex adapter identifies periods by `windowDurationMins` and requires `ordinaryUsageAllowed`. The Claude adapter parses the built-in English usage screen and requires the five-hour and overall weekly rows. It types `/usage` only at a recognized safe-mode prompt and checks the command menu before pressing Enter. Missing or unrecognized data stops dispatch.

The first transaction persists the reset as pending, with no permission to dispatch. Final read-only preflight can fail or be interrupted without spending a one-shot permission. The single-use callback before dispatch checks ownership, freshness and rule generation, then transfers the matching pending set to unique SQLite claims and disables a one-shot rule in a single transaction. The key combines service, account fingerprint, duration and previous deadline. Simultaneous resets share one send. Unfinished claims become unknown on startup. Successful one-shot text is cleared only if the original rule is unchanged.

A successful turn and a new deadline are separate signals. A previously idle five-hour limit gets a follow-up after 15 seconds, then roughly every 30 seconds until a timer appears or about 90 seconds pass. Long gaps and account changes cannot prove a new timer. This dashboard notice is transient. It disappears on restart and cannot trigger a message.

Each service’s `usageView` setting is separate from its delivery rule. All thresholds use the original used percentage. Only the presentation layer converts this to the amount left. A displayed weekly limit for Claude Code can delay a pending five-hour delivery but does not independently arm one.

## Power management

The desktop defaults are `wakeForSend: false` and `wakeOnlyOnAc: true`. Serde supplies missing fields on upgrade, ignores the former `lidAssist` value and omits it on the next state write. Power preferences live outside the service rules, so editing them preserves active rules, baselines, pending resets and in-flight claims. The headless runner has no power helper.

The desktop loop reconciles the earliest eligible selected reset plus five seconds roughly every four seconds while running, and on settings or reading changes. It samples the supply before comparing deadlines, even when the next reset has not changed. Past resets, blocked jobs and timer observations can shorten an ordinary read interval but cannot arm another wake by themselves.

- macOS uses [IOKit power sources](https://developer.apple.com/documentation/iokit/iopowersources_h). `IOPSCopyPowerSourcesInfo` and `IOPSGetProvidingPowerSourceType` supply AC, battery or UPS. Null or unrecognized results are unknown. The temporary helper owns one uniquely named wake. Cancelling the wake leaves the current approval usable until scheduling is disabled or Watcher quits.
- Windows reads [`GetSystemPowerStatus`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getsystempowerstatus). Only an online [`ACLineStatus`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-system_power_status) confirms external power, including on a desktop without a battery. An offline value, failed call or unknown value blocks AC-only scheduling. The [absolute one-shot timer](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-setwaitabletimer) belongs to this process.
- On battery, UPS or an unknown supply, the default policy withdraws the current alarm. Reconnecting recomputes the next qualifying time. Switching off the external-power option bypasses that condition. Pause, disabled rules, lost authentication, changes of account, cleanup problems and exit still take precedence. While suspended the process may miss an unplug until resume.

There is no sleep assertion, forced sleep, display wake request or simulated system input. A wake only gives normal monitoring a chance to run. The app discards readings older than a minute or spanning a backward clock change. A scheduler gap of 30 seconds or more can advance a delayed quota check for a tracked overdue five-hour timer. It grants no permission to send. While awake, Watcher may retry reads roughly every 20 seconds for up to three minutes near a reset or after such a gap, independently of the power source. It may also briefly check for a new timer after a successful delivery. Sending always requires fresh quota and authentication checks and an unclaimed reset.

### Verification without changing power settings

`npm test` uses a recording scheduler, temporary SQLite databases, simulated CLIs, browser fixtures and an unprivileged substitute for the macOS scheduling command. The suite checks cancellation, failed cancellation, replugging, unknown sources, legacy settings, manual resume on battery, account changes, expiry, deduplication and the absence of extra alarms for follow-up work. The following optional check only reads the current Mac's power source. It does not authorize or schedule a wake.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib read_macos_power_source_without_authorizing_or_scheduling -- --ignored --nocapture
```

On a designated test device with an eligible rule, compare the [wake status and OS schedule](../README.md#sleep-closed-lids-and-shutdown) before unplugging, while on battery and after reconnecting. Keep other applications’ timers in place. Check a locked screen separately from sleep and a closed MacBook with and without an external display. Test S3, S4 and Modern Standby only where supported. Verify that the device can sleep normally during a check and that returning to work never causes Watcher to put it back to sleep. Live sleep, physical unplugging, real wake requests and Windows runtime behavior remain hardware checks.

## Connection checks and pinned packages

See [supported connections and manual checks](connections.md). The default test suite runs with synthetic accounts. Three opt-in tests check real packages and the boundary of the sign-in flow. The first requires a directory containing the eight public provider archives named by the keys in [packages.json](../src-tauri/src/desktop/connect/packages.json) with a `.tgz` suffix. The second downloads two packages for the current platform to temporary storage and runs only their version commands. The third runs on macOS with a verified native Codex binary. It uses an empty temporary profile and a local callback port, cancels before opening a browser and checks that no credentials were saved.

```sh
WATCHER_PACKAGE_FIXTURES=/path/to/archives cargo test --manifest-path src-tauri/Cargo.toml --locked --lib inspect_all_pinned_archives -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib download_and_check_host_versions -- --ignored --nocapture
WATCHER_TEST_CODEX=/absolute/path/to/codex cargo test --manifest-path src-tauri/Cargo.toml --locked --lib official_codex_empty_profile -- --ignored --nocapture
```

Three additional macOS checks use your existing Claude Code subscription. Run them only with an authorized account, a trusted official executable, and Watcher’s existing empty, already approved usage folder. The checks remove `USER` for the child process, verify the saved login, stop before trust in a new temporary folder and read the built-in `/usage` in the existing folder. They do not grant trust, sign in or send a model message. Keep raw account and terminal output private.

```sh
env -u USER WATCHER_TEST_CLAUDE="$HOME/.local/bin/claude" \
  WATCHER_TEST_CLAUDE_WORKSPACE="$HOME/Library/Application Support/app.hobbychive.watcher/usage-workspace" \
  cargo test --manifest-path src-tauri/Cargo.toml --locked --lib cli::integration::connection::macos_ -- --ignored --test-threads=1
```

To test the first-run handoff on a clean Mac, use a separate OS profile, leave auto-send off and sign in through the official tool. Follow the [first-run guide](connections.md#claude-first-run). Confirm that dismissing setup leaves the service paused, choosing **Open in terminal** opens the reviewed executable and directory, and completing setup followed by **Check again** either requests folder permission or displays fresh limits. The automated launcher test uses a substitute executable. A human still needs to verify the actual Terminal window and any provider approvals.

Each entry pins an official scoped npm URL, release version, compressed byte count and SHA-512 in hex. Review the publisher, package metadata, platform, license, digest and executable layout when changing any pin. Never publish the provider archives in a Watcher release. Watcher fetches a single archive over HTTPS after approval, rejects redirects, verifies it before extraction and accepts only regular files in a new private directory. No npm lifecycle scripts run. Existing CLI installations and system PATH remain untouched. The pinned copy is not silently upgraded. To use an independently updated tool, select its trusted executable in Settings, refresh the limits and approve the rule again.

## Build locally

An unsigned local build needs no private key. Use the command for your platform.

```sh
# macOS universal
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri -- build --target universal-apple-darwin --bundles app,dmg -- --locked

# Windows x64 in a Windows developer shell
npm run tauri -- build --target x86_64-pc-windows-msvc --bundles nsis -- --locked
```

Output is under `src-tauri/target/<target>/release/bundle/`. The generated third-party notice is checked in. Regenerate it after dependency changes with `npm run notices`. The script reads package licenses from the npm installation, local crate sources and `third-party/`.

## Signed releases

Only maintainers with the release private key can publish updates accepted by official builds. The [public key](../release/watcher.pub) can verify updates. Keep all private keys outside version control. Forks should use their own app identifier, feed URL and key pair.

Use `npm run tauri -- signer generate --help` for key creation options. Set `TAURI_SIGNING_PRIVATE_KEY` to the signing key path, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` as needed and `WATCHER_UPDATE_PUBLIC_KEY` to the contents of its public counterpart. The helper also recognizes a private local pair at `.local/signing/watcher.key` and `.local/signing/watcher.key.pub`. For a fork, set `WATCHER_UPDATE_URL` to an HTTPS feed you control.

```sh
# macOS host
npm run release -- universal-apple-darwin app,dmg
# Windows host
npm run release -- x86_64-pc-windows-msvc nsis
```

Build one target at a time in a checkout because each build regenerates the shared `dist` directory. The release helper checks the embedded frontend asset names in every target binary, including both architectures in a universal Mac build.

The macOS CLI can also cross-build the Windows package with `npm run release -- x86_64-pc-windows-gnullvm nsis`. This requires the Rust target, LLVM-MinGW for the host architecture and NSIS. Point `LLVM_MINGW_HOME` and `NSIS_HOME` at their installation roots. The helper stages the matching x64 WebView2 loader, LLVM unwind runtime and license. Check the installer on Windows before relying on a cross-build.

Stage the universal DMG, `Watcher.app.tar.gz`, its `.sig`, `Watcher_<version>_x64-setup.exe` and its `.sig` under `artifacts/`. Use `Watcher_<version>_universal.dmg` for the DMG filename. Run `npm run manifest`. It checks the signed bytes, filenames and version before creating `latest.json` and `SHA256SUMS`. For another project, use `npm run manifest -- artifacts https://your-host.example/releases/v1.1.3/` and set `WATCHER_PUBLIC_KEY_PATH` to your public key path.

```sh
cd artifacts
shasum -a 256 -c SHA256SUMS
cd ..
cargo run --locked --manifest-path src-tauri/Cargo.toml --example verify_release -- release/watcher.pub artifacts/Watcher.app.tar.gz artifacts/Watcher_1.1.3_x64-setup.exe
```

The [Tauri updater](https://v2.tauri.app/plugin/updater/) checks the signature and signed version before installation. Apple distribution signing, notarization and Windows Authenticode require separate platform credentials. Watcher 1.1.3 uses an ad hoc macOS signature and has no Authenticode certificate.

### Check the update path

The default feed is [latest.json](https://github.com/hobbychive/Watcher/releases/latest/download/latest.json) on the latest stable release. Upload the two installers, Mac updater archive, both update signatures, manifest and checksums together in a draft. Check the asset digests before publishing. Keep prereleases separate from the stable feed.

After publishing, fetch the default URL without credentials. Compare the manifest with the staged copy and verify the downloaded packages and signatures against the release key. Test **Settings → Updates → Check for updates** in a running older build. A new version should appear without a restart or a change to the automatic check preference. Test installation separately on a disposable profile. The upgrade tests cover persistence of rules, the update preference, opt-in wake settings and duplicate suppression.
