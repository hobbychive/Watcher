# Data and cleanup

[Back to Watcher](../README.md)

Watcher checks subscription limits locally. The CLIs still communicate with their providers. If you enable a message, its text is sent to that provider and the response counts toward usage. Watcher cannot remove server-side conversations, provider retention, audit records, backups or operating system traces.

## What is saved

| Data | Location and lifetime |
| --- | --- |
| Settings and saved message text | Plain text in Watcher’s local SQLite database. Editing or clearing the message replaces the saved value. |
| Latest usage and reset state | Last reading, CLI version, plan, timestamps and account fingerprint. No token, email address or raw CLI response is stored by Watcher. |
| Delivery receipts | Service, account fingerprint, window, previous deadline, time and outcome. Kept for up to 90 days, pruned during later checks to prevent repeat deliveries. |
| Activity | Up to 500 connection, settings, reset and error events. A successful delivery marker is optional. Clear activity in the app. |
| Cleanup receipts | A randomly generated identifier and ownership evidence. Removed after successful cleanup. |
| Reply text | Process memory while checking CLI success. Watcher does not display or save it in activity. |

**Clear activity** clears the visible activity list. Saved messages and duplicate prevention receipts are separate. For a one-time message, enable **Send once and clear the message**. Watcher consumes this permission before starting the CLI, then clears the unmodified template only after success. If the app crashes, delivery fails or the result is unclear, the text stays available for review and the one-shot rule stays off.

Local data lives under `~/Library/Application Support/app.hobbychive.watcher/` on macOS or `%LOCALAPPDATA%\app.hobbychive.watcher\` on Windows. The app uses SQLite secure deletion and requests a WAL checkpoint when a saved message is removed. Filesystem snapshots, external database readers and device backups can retain older data. Avoid storing secrets.

## What happens during a delivery

1. Watcher verifies that monitoring and the rule are active, the account matches and the reported limits permit ordinary usage. Settings or account changes can cancel a pending send. It claims each reset before dispatch so an ambiguous failure never causes an automatic retry for that reset.
2. Watcher creates a fresh, exclusive directory beneath `deliveries`. It records a random marker and the file identities of the directory and its four child folders in SQLite. A stored receipt cannot specify an arbitrary deletion path.
3. The CLI runs inside the new `work` folder. The prompt is passed over stdin. Watcher redirects supported temporary, log and SQLite locations into the private area. It never builds a shell command from prompt text.
4. Claude Code runs with `--no-session-persistence`, `CLAUDE_CODE_SKIP_PROMPT_HISTORY=1`, safe mode and an empty built-in tool list. Codex runs with `--ephemeral`, a read-only sandbox, history persistence off, user configuration ignored and shell, snapshots, web search, image generation, apps, plugins, memories and subagents disabled for this command.
5. After success, failure or timeout, Watcher verifies ownership again. It only removes its matching run directory. It never searches user projects or CLI homes for files with a matching name or modification time.

The [Claude CLI reference](https://code.claude.com/docs/en/cli-reference), [Claude environment variables](https://code.claude.com/docs/en/env-vars) and [Codex non-interactive mode](https://developers.openai.com/codex/noninteractive/) describe the provider-side options. Your installed CLI and organization policies still control login, billing, managed hooks and shared logs. Do not rely on Watcher for forensic erasure.

## What makes cleanup stop

The app checks a live file handle during normal operation and a registered receipt during recovery. Missing or changed ownership evidence, a replacement top-level folder, an unexpected sibling, an unsafe filesystem boundary or a file lock can prevent automatic deletion. It checks older creation times when the filesystem exposes them. Nested symbolic links are unlinked without walking their targets. Do not move your own files into the private delivery folders.

If an app exits unexpectedly, Watcher attempts cleanup on the next launch. When verification fails, it keeps the questionable items, pauses new automatic deliveries and shows **Retry cleanup**. Wait until no delivery is active, close any program holding the folder open and retry. If a folder appears unrelated, preserve it and inspect its ownership. Avoid deleting a shared CLI home.

## CLI access

Watcher uses the CLI’s own login flow and removes common API-key overrides from its child environment. The Claude usage probe may request trust for the dedicated empty `usage-workspace`. An explicit confirmation in Watcher, the displayed path and the expected CLI selection are required before it accepts that prompt. Existing projects are not selected.

The terminal UI, provider behavior and account restrictions can change. A script or executable you supply under Settings runs with your OS user’s privileges. Use an official, trusted local CLI. Watcher’s private directory checks assume a trusted operating system and CLI. They do not defend against a malicious process with the same user privileges.

## Power requests and other devices

Wake scheduling is off by default. On macOS, **Allow this session** opens a system authorization dialog. A temporary administrator process accepts only a wake timestamp or cancellation over a private local socket. It schedules a single event using `pmset` with a random owner name, and requests cancellation of its own pending event when the connection closes. No password, CLI login or prompt is sent over that socket. The app and both CLIs keep running as the logged-in user. Watcher installs no permanent privileged service.

The operating system may record scheduled wake times and power requests. Windows uses a process-owned timer. Watcher never changes firmware, enables automatic login or arranges a boot after shutdown. The optional Mac lid setting can increase power use and heat. Follow the [power guidance](../README.md#sleep-closed-lids-and-shutdown).

The optional [command-line edition](runner.md) has its own local folder, CLI logins, plaintext settings file and database. It does not synchronize messages, settings or delivery receipts with the laptop. Disable other senders for that account to prevent duplicate sends.

## Network access

The monitoring engine has no Watcher analytics endpoint. The CLIs use their normal service connections. The optional update checker requests an HTTPS manifest and, on approval, the signed release from GitHub or the feed you configure. No history or message content is included in that request.
