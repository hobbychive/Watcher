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
| `src-tauri/src/wake/` | Earliest eligible reset, scoped macOS wake helper, Windows timer and short power requests |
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

The first successful sample establishes a baseline. Each service has independent in-flight state. A reset requires a previously used window, a passed deadline and lower utilization with either an advanced deadline or zero usage and no new timer. A selected reset can wait for a second limit to recover. A later reset of the same window supersedes its pending event. Pending resets expire after seven days.

A delivery requires all known windows and positive availability evidence. The Codex adapter identifies periods by `windowDurationMins` and requires `ordinaryUsageAllowed`. The Claude adapter parses the built-in English usage screen and requires the five-hour and overall weekly rows. It types `/usage` only at a recognized safe-mode prompt and checks the command menu before pressing Enter. Missing or unrecognized data stops dispatch.

SQLite commits the new state and unique delivery claims in the same transaction. The key combines the service, account fingerprint, window duration and previous deadline. Simultaneous resets share one send. A one-shot rule is disabled in that transaction. Unfinished claims become unknown on startup. Successful one-shot text is cleared only if the original rule is unchanged.

Each service’s `usageView` setting is separate from its delivery rule. All thresholds use the original used percentage. Only the presentation layer converts this to the amount left. A displayed weekly limit for Claude Code can delay a pending five-hour delivery but does not independently arm one.

The desktop wake planner requests one event for the earliest eligible deadline plus five seconds. Pause, changes to the rule and cleanup failures invalidate that plan. Waking only lets the ordinary polling path run. On macOS the session helper owns one uniquely identified wake. On Windows the timer ends with the process. See [power options](../README.md#sleep-closed-lids-and-shutdown) for acceptance checks and limitations.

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

Stage the universal DMG, `Watcher.app.tar.gz`, its `.sig`, `Watcher_<version>_x64-setup.exe` and its `.sig` under `artifacts/`. Use `Watcher_<version>_universal.dmg` for the DMG filename. Run `npm run manifest`. It checks the signed bytes, filenames and version before creating `latest.json` and `SHA256SUMS`. For another project, use `npm run manifest -- artifacts https://your-host.example/releases/v1.0.1/` and set `WATCHER_PUBLIC_KEY_PATH` to your public key path.

```sh
cd artifacts
shasum -a 256 -c SHA256SUMS
cd ..
cargo run --locked --manifest-path src-tauri/Cargo.toml --example verify_release -- release/watcher.pub artifacts/Watcher.app.tar.gz artifacts/Watcher_1.0.1_x64-setup.exe
```

The [Tauri updater](https://v2.tauri.app/plugin/updater/) checks the signature and signed version before installation. Apple distribution signing, notarization and Windows Authenticode require separate platform credentials. The first public build uses an ad hoc macOS signature and has no Authenticode certificate.
