<p align="center">
  <img src="public/watcher.png" width="88" height="88" alt="Watcher app icon">
</p>

<h1 align="center">Watcher</h1>

<p align="center"><strong>Start your next Claude Code or Codex usage window while you’re away.</strong></p>

<p align="center">
  <a href="https://github.com/hobbychive/Watcher/releases/latest">Download</a> ·
  <a href="#optional-auto-send">Set up auto-send</a> ·
  <a href="docs/privacy.md">Privacy and cleanup</a> ·
  <a href="docs/development.md">Build from source</a> ·
  <a href="docs/README.ko.md">한국어</a>
</p>

Your limit resets at **9 AM**, but you get back to your desk at **11 AM**. If the next five hours start with your first request, the clock sits idle for two hours.

Watcher can send a message you choose through Claude Code or Codex CLI once it confirms the reset and checks that you have usage available.

| First request after the 9 AM reset | Next five-hour reset |
| --- | --- |
| You send it at 11 AM | 4 PM |
| Watcher sends it just after 9 AM | **Just after 2 PM** |

When you sit down at 11 AM, **about three hours remain until the next reset**. This example applies to five-hour windows that start on first use, as described by [Anthropic](https://support.claude.com/en/articles/11647753-how-do-usage-and-length-limits-work) and [OpenAI](https://help.openai.com/en/articles/20001516-managing-usage-with-gpt-6-astra-in-chatgpt-and-codex). Some plans have only a weekly limit. Watcher leaves the size of your allowance and any fixed reset schedules unchanged.

**Auto-send is off by default.** The message and reply count toward your usage. Each send starts a fresh conversation and leaves existing tasks alone.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dashboard-dark.png">
  <img src="docs/images/dashboard.png" alt="Watcher dashboard showing a five-hour limit for Claude Code and five-hour and weekly limits for Codex, with sample activity.">
</picture>

*The screenshot uses sample data. Your dashboard shows the windows reported by your subscription.*

Watcher runs in the macOS menu bar or Windows system tray. It uses your installed CLIs and their existing subscription logins. You can monitor either service on its own. No separate Watcher account, hosted backend, API key or Orca installation is required.

## Download v1.0.1

| Platform | Package | Verification |
| --- | --- | --- |
| macOS 12+ · Apple Silicon and Intel | [Universal DMG](https://github.com/hobbychive/Watcher/releases/download/v1.0.1/Watcher_1.0.1_universal.dmg) | Built for both architectures. Run on Apple Silicon. |
| Windows 10/11 · x64 | [Windows installer](https://github.com/hobbychive/Watcher/releases/download/v1.0.1/Watcher_1.0.1_x64-setup.exe) | Cross-built on macOS. Package and imports checked. Awaiting a Windows runtime test. |

The macOS app has an ad hoc signature and has not been notarized by Apple. The Windows installer has no Authenticode signature. Gatekeeper or SmartScreen may warn you or block installation. Check the release origin and [SHA-256 checksums](https://github.com/hobbychive/Watcher/releases/download/v1.0.1/SHA256SUMS) before opening a download. You can also [build the app yourself](docs/development.md). See [Apple’s app safety guide](https://support.apple.com/en-us/102445).

On macOS, copy **Watcher.app** to Applications before enabling start at login. On Windows, run the per-user installer. The UI uses Microsoft Edge WebView2.

## Get started

1. Install [Claude Code](https://code.claude.com/docs/en/setup) or [Codex CLI](https://developers.openai.com/codex/cli/). Open each CLI you plan to use and complete its subscription sign-in.
2. Launch Watcher. The dashboard checks both services. Turn off any service you do not use. If a CLI is missing, choose **Settings → CLI connection** and enter its absolute executable path.
3. If Claude Code requests folder trust, review the path in **Connect folder**. Watcher only offers to connect its dedicated empty usage folder. You can cancel and keep using Codex.
4. Open the menu bar or tray icon to see usage, refresh, pause or reopen the dashboard. Closing the window keeps monitoring active. Choose **Quit Watcher** to stop it.

Watcher checks every five minutes by default, with an extra check just after a reported reset. Set the interval, notifications, launch at login and appearance under **Settings**. Choose **Settings → Language → English** or **한국어**, then save. The initial language follows the system locale, with English as the fallback.

## What Watcher measures

| CLI | Source | Auto-send triggers |
| --- | --- | --- |
| Claude Code | Subscription login from `claude auth status` and the built-in [`/usage` screen](https://code.claude.com/docs/en/commands) in safe mode | 5-hour reset. Watcher also checks the overall weekly limit before sending. |
| Codex | [App Server](https://developers.openai.com/codex/app-server/) over local stdio, using `account/read` and `account/rateLimits/read` | 5-hour, weekly or both, when the account reports them. |

The percentage is **usage consumed**. The countdown is local time until the reported reset. A timer alone cannot trigger a message. Watcher needs a previous nonzero reading, the old deadline to pass and a fresh decrease with a new deadline or an idle zero. It checks that the service is available. An account change turns off auto-send for that service.

An offline or sleeping computer can miss a reset. Watcher checks again after it wakes or reconnects. It does not send a backlog. Missing windows, an unrecognized screen, stale readings or unclear availability prevent delivery.

## Optional auto-send

**Each send uses quota.** Check your account’s usage and billing settings before enabling auto-send. For timely delivery, leave Watcher running and keep your computer awake and online.

1. Open **Auto-send**, choose a CLI and select the reset windows.
2. Enter a plain-text message. To require a completely exhausted window, enable **Only after reaching 100%**.
3. For a single attempt, enable **Send once and clear the message**. Otherwise the saved text is reused for future qualifying resets.
4. Choose **Save changes** and confirm. The next reading establishes a baseline.

Watcher starts a new, non-persistent conversation through [`claude -p`](https://code.claude.com/docs/en/cli-reference) or [`codex exec --ephemeral`](https://developers.openai.com/codex/noninteractive/). It never resumes an interrupted task or selects an existing conversation. Both Codex windows resetting together cause one delivery. Watcher reserves the event in SQLite before starting the CLI and does not retry an uncertain delivery.

## Privacy and cleanup

- Each attempt has a new private workspace. Watcher removes its verified temporary files after success or failure. An ownership mismatch pauses auto-send and exposes a **Retry cleanup** action.
- The activity list omits message and reply text. Showing a successful delivery is optional. Saved templates are stored in plain text in the local database, so avoid secrets.
- One-shot mode switches off after the attempt and clears the original saved text only on confirmed success. An edit made during delivery is preserved.
- Cleanup leaves existing conversations, shared CLI storage, unrelated files, provider records and organization logs alone. It cannot guarantee erasure from backups, OS storage or external services.

See [the data lifecycle and cleanup checks](docs/privacy.md) for details.

## Updates and compatibility

Official builds can check [GitHub Releases](https://github.com/hobbychive/Watcher/releases) on demand or once a day if you opt in. You approve installation. Updates require a valid signature matching the [release public key](release/watcher.pub) and the announced version.

The adapters were checked against Claude Code 2.1.358 and Codex CLI 0.180.0 on macOS. Claude’s terminal screen and Codex’s App Server schema can change. Watcher reports an error if it can’t read them safely. Integration tests use simulated CLI processes for deliveries, including failures. No live subscription message was used for the release tests.

## Development

Watcher uses Tauri 2, Rust, Tokio and SQLite with React, TypeScript, Vite and Tailwind CSS. With [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), Node.js 22.14+ and Rust 1.93 installed, run the following commands from the repository root.

```sh
npm ci
npm run desktop
```

For tests, packaging and adapter notes, see [Development](docs/development.md) and [Contributing](CONTRIBUTING.md). Please keep real messages, account details and CLI state out of [issue reports](https://github.com/hobbychive/Watcher/issues).

## License

[MIT](LICENSE) © 2026 hobbychive and Watcher contributors. Bundled third-party components retain their [own licenses](src-tauri/THIRD-PARTY-NOTICES.txt).

Watcher is an independent project. Anthropic and OpenAI do not sponsor or endorse it.
