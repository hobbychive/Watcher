# Data and cleanup

[Back to Watcher](../README.md)

Watcher checks subscription limits locally. The CLIs still communicate with their providers. If you enable a message, its text is sent to that provider and the response counts toward usage. Watcher cannot remove server-side conversations, provider retention, audit records, backups or operating system traces.

## What is saved

| Data | Location and lifetime |
| --- | --- |
| Settings and saved message text | Plain text in Watcher’s local SQLite database. Editing or clearing the message replaces the saved value. |
| Latest usage and reset state | Last reading, CLI version, plan, timestamps and account fingerprint. To track a Claude window that shows 0%, Watcher also keeps the successful dispatch time until it can associate a single deadline, then keeps that deadline until the window changes or the rule is disarmed. No token, email address or raw CLI response is stored by Watcher. |
| Delivery receipts | Service, account fingerprint, window, previous deadline, time and outcome. Kept for up to 90 days, pruned during later checks to prevent repeat deliveries. |
| Activity | Up to 500 connection, settings, reset and error events. A successful delivery marker is optional. Clear activity in the app. |
| Cleanup receipts | A randomly generated identifier and ownership evidence. Removed after successful cleanup. |
| Reply text | Process memory while checking CLI success. Watcher does not display or save it in activity. |
| Optional tool installs | After approval, Watcher keeps the official tool in a new versioned folder under `tools` and saves its executable path in settings. A completed install survives a cancelled login. Download staging is temporary. |
| Login and post-send status | The tool manages authentication. Watcher holds connection progress and the temporary post-send notice in memory. A neutral sign-in or setup status and the latest usage reading can persist across launches. |

**Clear activity** clears the visible activity list. Saved messages and duplicate prevention receipts are separate. For a one-time message, enable **Send once and clear the message**. Watcher consumes this permission immediately before dispatch, then clears the unmodified template only after success. If the app crashes after claiming the event, delivery fails or the result is unclear, the text stays available for review and the one-shot rule stays off. An interrupted read before that claim requires fresh verification. A confirmed five-hour reset may still trigger one send after a long absence if the next window remains unused. On upgrade, the last successful receipt on the same account can help identify a previously observed Claude timer at 0%. Watcher never infers a reset solely from elapsed time.

Local data lives under `~/Library/Application Support/app.hobbychive.watcher/` on macOS or `%LOCALAPPDATA%\app.hobbychive.watcher\` on Windows. The app uses SQLite secure deletion and requests a WAL checkpoint when a saved message is removed. Filesystem snapshots, external database readers and device backups can retain older data. Avoid storing secrets.

## What happens during a delivery

1. Watcher verifies that monitoring and the rule are active, the account matches and the reported limits permit ordinary usage. Settings or account changes can cancel a pending send.
2. Watcher creates a fresh, exclusive directory beneath `deliveries`. It records a random marker and the file identities of the directory and its four child folders in SQLite. A stored receipt cannot specify an arbitrary deletion path.
3. After a final check, Watcher records a unique claim in SQLite. The CLI runs inside the new `work` folder. The prompt is passed over stdin. Watcher redirects supported temporary, log and SQLite locations into the private area. It never builds a shell command from prompt text.
4. Claude Code runs with `--no-session-persistence`, `CLAUDE_CODE_SKIP_PROMPT_HISTORY=1`, safe mode and an empty built-in tool list. Codex runs with `--ephemeral`, a read-only sandbox, history persistence off, user configuration ignored and shell, snapshots, web search, image generation, apps, plugins, memories and subagents disabled for this command.
5. After success, failure or timeout, Watcher verifies ownership again. It only removes its matching run directory. It never searches user projects or CLI homes for files with a matching name or modification time.

The [Claude CLI reference](https://code.claude.com/docs/en/cli-reference), [Claude environment variables](https://code.claude.com/docs/en/env-vars) and [Codex non-interactive mode](https://developers.openai.com/codex/noninteractive/) describe the provider-side options. Your installed CLI and organization policies still control login, billing, managed hooks and shared logs. Do not rely on Watcher for forensic erasure.

## What makes cleanup stop

The app checks a live file handle during normal operation and a registered receipt during recovery. Missing or changed ownership evidence, a replacement top-level folder, an unexpected sibling, an unsafe filesystem boundary or a file lock can prevent automatic deletion. It checks older creation times when the filesystem exposes them. Nested symbolic links are unlinked without walking their targets. Do not move your own files into the private delivery folders.

If an app exits unexpectedly, Watcher attempts cleanup on the next launch. When verification fails, it keeps the questionable items, pauses new automatic deliveries and shows **Retry cleanup**. Wait until no delivery is active, close any program holding the folder open and retry. If a folder appears unrelated, preserve it and inspect its ownership. Avoid deleting a shared CLI home.

## CLI access

In the [guided connection](connections.md), only an explicit action starts installation or sign-in. Codex supplies a short-lived authorization URL to the native process. Watcher validates the provider origin and local return address, then opens the system browser. The URL, state and login ID are never sent to the WebView or written to Watcher’s database or activity. Codex owns the callback and token exchange. Claude Code handles its own browser flow with output discarded. Browser history and the tools’ own credential stores are outside Watcher cleanup. Cancelling a connection cannot revoke an approval already completed at the provider. Manage or revoke access in the official tool or provider settings.

Watcher does not read browser profiles or scrape websites. It compares local fingerprints derived from account identifiers reported by the tools. An expired sign-in pauses sending and scheduled wakes for the affected service. A user can still see the last successful reading with a warning. A successful sign-in on another account disables the rule. Changing a tool path also resets the baseline. To stop using an account on this computer, turn off its monitoring and auto-send. Watcher will not delete its shared credentials or installed executable.

Watcher uses the CLI’s own login flow and removes common API-key overrides from its child environment. The Claude usage probe may request trust for the dedicated empty `usage-workspace`. An explicit confirmation in Watcher, the displayed path and the expected CLI selection are required before it accepts that prompt. Existing projects are not selected.

If `USER` is absent or empty on macOS, Watcher uses the current OS username for Claude Code child processes. Claude Code reads its own credentials. Watcher does not query Keychain entries. If the tool can identify the account but omits the plan label, Watcher can display verified usage and blocks sending.

**Open in terminal** is a manual step. On macOS, Watcher creates an owner-only temporary `.command` launcher for Terminal with local paths, environment settings and fixed startup flags. It contains no prompt or login token. Watcher normally removes the launcher after 90 seconds. Quitting unexpectedly can leave the file in the OS temporary folder. Windows opens the selected executable in a new console. Watcher does not capture that session’s input or output. Review any prompts yourself. Terminal and Claude Code may keep their own history.

The Claude card can display a fixed error code from the latest check. Watcher keeps this code in local status and clears it on a successful read. Choosing the code copies the Watcher version, OS family, service and code, or selects that text for manual copying if the clipboard is unavailable. This does not upload a report. The text excludes account information, local paths, CLI output and messages.

The terminal UI, provider behavior and account restrictions can change. A script or executable you supply under Settings runs with your OS user’s privileges. Use an official, trusted local CLI. Watcher’s private directory checks assume a trusted operating system and CLI. They do not defend against a malicious process with the same user privileges.

## Power requests and other devices

Wake scheduling is off by default. On macOS, **Allow this session** opens a system authorization dialog. A temporary administrator process accepts only a wake timestamp or cancellation over a private local socket. It schedules a single event using `pmset` with a random owner name, and requests cancellation of its own pending event when the connection closes. No password, CLI login or prompt is sent over that socket. The app and both CLIs keep running as the logged-in user. Watcher installs no permanent privileged service.

While wake scheduling is enabled, Watcher checks the power source locally on macOS and Windows. It stores your wake preferences. The source indicator stays in memory and is not uploaded or logged. The external-power requirement defaults to on. It gates only wake requests. Checks and eligible sends can still run on battery while the computer is awake.

The operating system may record scheduled wake times. Windows uses a process-owned timer. Watcher never prevents or forces sleep, requests display activation, unlocks your session or changes system power settings. The OS controls actual wake and sleep timing. Disconnecting a charger during sleep can leave an earlier request in place. See the [power guidance](../README.md#sleep-closed-lids-and-shutdown).

The optional [command-line edition](runner.md) has its own local folder, CLI logins, plaintext settings file and database. It does not synchronize messages, settings or delivery receipts with the laptop. Disable other senders for that account to prevent duplicate sends.

## Network access

The monitoring engine has no Watcher analytics endpoint. The CLIs use their normal service connections. A user-approved tool installation contacts `registry.npmjs.org` for the selected pinned archive. The registry sees the requesting network address and package choice. No Watcher account data, subscription token, message or history is sent to the registry. Provider help links open in the default browser on request. The optional update checker requests an HTTPS manifest and, on approval, the signed release from GitHub or the feed you configure. No history or message content is included in that request.
