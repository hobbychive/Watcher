<p align="center">
  <img src="public/watcher.png" width="88" height="88" alt="Watcher app icon">
</p>

<h1 align="center">Watcher</h1>

<p align="center"><strong>Start your next Claude Code or Codex usage window while you’re away.</strong></p>

<p align="center">
  <a href="https://github.com/hobbychive/Watcher/releases/latest">Download</a> ·
  <a href="#optional-auto-send">Set up auto-send</a> ·
  <a href="#sleep-closed-lids-and-shutdown">Sleep and shutdown</a> ·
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
  <img src="docs/images/dashboard.png" alt="Five-hour and weekly limits side by side. Claude Code shows 62% and 33% used. Codex shows 14% and 63% left.">
</picture>

*The screenshot uses sample data. Your dashboard shows the windows reported by your subscription.*

Watcher runs in the macOS menu bar or Windows system tray. It uses the official tools and their subscription logins on your computer. You can monitor either service on its own. No separate Watcher account, hosted backend, API key or Orca installation is required.

## Downloads

### [Watcher v1.1.1](https://github.com/hobbychive/Watcher/releases/tag/v1.1.1)

This update fixes a case where Watcher on macOS missed an existing Claude Code sign-in. If Codex connects and Claude still needs attention, follow the [Claude first-run guide](docs/connections.md#claude-first-run). Guided setup is experimental. Wake scheduling and auto-send are optional and start off.

Already using Watcher? Choose **Settings → Updates → Check for updates**. The check leaves the app running. Only **Install and restart** applies the update.

| Platform | Package | Verification |
| --- | --- | --- |
| macOS 12+ · Apple Silicon and Intel | [Universal DMG](https://github.com/hobbychive/Watcher/releases/download/v1.1.1/Watcher_1.1.1_universal.dmg) | Universal package and local signature verified. |
| Windows 10/11 · x64 | [Windows installer](https://github.com/hobbychive/Watcher/releases/download/v1.1.1/Watcher_1.1.1_x64-setup.exe) | Cross-built on macOS. Package and imports checked. Awaiting a Windows runtime test. |

### Installing the Mac app for the first time

Watcher has a local ad hoc signature. It has no Apple Developer ID signature or Apple notarization. Gatekeeper may block the first launch.

1. Download the DMG and `SHA256SUMS` from the **same version** of [hobbychive/Watcher on GitHub Releases](https://github.com/hobbychive/Watcher/releases). Find the line for your DMG in the [v1.1.1 checksum file](https://github.com/hobbychive/Watcher/releases/download/v1.1.1/SHA256SUMS) or the equivalent file for your version.
2. Compare all 64 hexadecimal characters with the SHA-256 of your download. In the Mac **Shortcuts** app, create a shortcut with **Select File → Generate Hash** (choose **SHA256**) **→ Show Result**, run it and select the DMG. If you prefer Terminal, type `shasum -a 256` followed by a space, drag the DMG into the window and press Return. Stop if the source or checksum does not match.
3. Open the verified DMG, drag **Watcher.app** into **Applications**, then eject the disk image. Open Watcher from **Applications** once before enabling **Start at login**.
4. If macOS says it cannot verify the developer or check for malware, dismiss the warning. Only if you trust this copy, go to **System Settings → Privacy & Security → Security** and click **Open Anyway** beside Watcher. Authenticate if requested, check the app name again and confirm **Open**. The button appears after a blocked launch. A managed Mac may prohibit exceptions.

**Stop if macOS reports a damaged app, detected malware or an app that will harm your Mac.** Do not override these warnings. Check the source again or [build from source](docs/development.md). Keep Gatekeeper on. See [Apple’s guidance on opening apps](https://support.apple.com/en-us/102445).

On Windows, verify the installer against its matching release checksum before running the per-user installer. The UI uses Microsoft Edge WebView2. The installer has no Authenticode signature and SmartScreen may block it.

## Get started

### Connect from Watcher

If you normally use Claude or ChatGPT in a browser, you can now start in Watcher. The guided path uses the provider’s official software locally. You do not need to type installer commands. **This flow is experimental.** Check that your plan includes Claude Code or Codex.

1. Select **Connect Claude** or **Connect ChatGPT**. Review the existing tool path. If no tool is found, **Install and connect** downloads the displayed version from the provider’s official npm package after you approve. Watcher verifies it and installs it in its own data folder. No Node.js installation, system PATH change or global package manager is needed.
2. Complete the official Claude Code or Codex sign-in in your default browser if prompted. Return to Watcher within five minutes. Approval belongs to that tool. If you cancel, a completed installation stays on this computer. Watcher never asks for a password, cookie or login code.
3. Claude Code may need a few more steps. Select **Open setup → Open in terminal**, review the tool path and follow the prompts. Once the message input appears, close that terminal window without sending anything and select **Check again**. If asked to **Connect folder**, approve only the dedicated empty Watcher folder.
4. Verify the actual percentages and reset times on the dashboard against the provider’s Usage page. If no supported limits are available, use **Check usage** to consult the provider. Monitoring does not require auto-send. To opt in, [configure a message](#optional-auto-send) only after a fresh, supported reading.

Existing subscription sign-ins are reused. **Settings → Account connections** keeps the executable override for advanced users. If your tool uses an API key, Watcher leaves those credentials alone and cannot monitor that connection. See [connection details and verification](docs/connections.md).

### Use an existing CLI

1. If you have already signed in to [Claude Code](https://code.claude.com/docs/en/setup) or [Codex CLI](https://developers.openai.com/codex/cli/), open Watcher. If Claude still asks you to sign in, select **I already signed in** to recheck just Claude. If needed, share the **CC-…** code on the Claude card. No logs or account details are needed.
2. Check the service on the dashboard and turn off any service you do not use. If the tool is missing, choose **Settings → Account connections** and enter its absolute executable path.
3. If Claude Code requests folder trust, review the path in **Connect folder**. Watcher only offers to connect its dedicated empty usage folder. You can cancel and keep using Codex.
4. Open the menu bar or tray icon to see usage, refresh, pause or reopen the dashboard. Closing the window keeps monitoring active. Choose **Quit Watcher** to stop it.

Watcher checks every five minutes by default, with an extra check just after a reported reset. Set the interval, notifications, launch at login and appearance under **Settings**. Choose **Settings → Language → English** or **한국어**, then save. The initial language follows the system locale, with English as the fallback.

## What Watcher measures

| CLI | Source | Auto-send triggers |
| --- | --- | --- |
| Claude Code | Subscription login from `claude auth status` and the built-in [`/usage` screen](https://code.claude.com/docs/en/commands) in safe mode | 5-hour reset. Watcher also checks the overall weekly limit before sending. |
| Codex | [App Server](https://developers.openai.com/codex/app-server/) over local stdio, using `account/read` and `account/rateLimits/read` | 5-hour, weekly or both, when the account reports them. |

Claude’s [subscription allowance](https://support.claude.com/en/articles/11647753-how-do-usage-and-length-limits-work) is shared across Claude surfaces. A verified Ultra account can have only weekly usage. Watcher displays a weekly-only Claude reading without offering a five-hour trigger. Anthropic’s [API billing](https://support.claude.com/en/articles/9876003-why-is-claude-api-usage-billed-separately-from-my-paid-claude-plan) is separate.

On accounts with [shared ChatGPT and Codex usage](https://help.openai.com/en/articles/20001625-understanding-chatgpt-and-codex-shared-usage-limits), Plus has five-hour and weekly limits, while Pro has weekly usage only. Ordinary Instant text chats are excluded. A ChatGPT login alone does not establish which limits apply. Watcher uses the windows reported by Codex. The [weekly cap for a connected third-party app](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites) is a separate control on shared spending.

The dashboard, menu and tooltip show the five-hour window first and the weekly window second whenever both are reported. Claude Code’s weekly percentage covers all models. Its weekly reset alone does not trigger a message. When a service reports only one window, the dashboard uses a single gauge.

Choose **Used** or **Left** on each connected service’s card. Claude Code can show 62% used for five hours and 33% used for the week while Codex shows 14% and 63% left. Watcher saves each choice immediately and applies it to both windows across the dashboard and tray. The default is **Used**. This changes the display only. **Only after reaching 100%** always means 100% consumed, or 0% left.

The countdown is local time until the reported reset. A timer alone cannot trigger a message. Watcher needs a previous nonzero reading, the old deadline to pass and a fresh decrease with a new deadline or an idle zero. It checks that the service is available. An account change turns off auto-send for that service.

An offline or sleeping computer can miss a reset. Watcher checks again after it wakes or reconnects. It does not send a backlog. Missing windows, an unrecognized screen, stale readings or unclear availability prevent delivery.

## Optional auto-send

**Each send uses quota.** Check your account’s usage and billing settings before enabling auto-send. The sending device needs to be awake and online at delivery time. See [power options](#sleep-closed-lids-and-shutdown) if you step away.

1. Open **Auto-send**, choose a CLI and select the reset windows.
2. Enter a plain-text message. To require a completely exhausted window, enable **Only after reaching 100%**.
3. For a single attempt, enable **Send once and clear the message**. Otherwise the saved text is reused for future qualifying resets.
4. Choose **Save changes** and confirm. The next reading establishes a baseline.

Watcher starts a new, non-persistent conversation through [`claude -p`](https://code.claude.com/docs/en/cli-reference) or [`codex exec --ephemeral`](https://developers.openai.com/codex/noninteractive/). It never resumes an interrupted task or selects an existing conversation. Both Codex windows resetting together cause one delivery. Watcher records a unique delivery claim in SQLite before handing the message to the CLI. It never retries an uncertain delivery.

**Message completed** and **a new five-hour timer appeared** are separate observations. If the timer was idle, Watcher checks again after about 15 seconds and briefly follows up. A timer can already be running, remain unconfirmed or appear after another device’s activity. No second message is sent to test it. Watcher never enables paid API access, buys credits or redeems a reset. Check any paid overage or workspace policies already active on your account.

## Sleep, closed lids and shutdown

Watcher can request a wake from supported sleep states. **A shut-down Windows PC cannot send.** Watcher leaves shutdown, boot and sign-in settings alone.

| Device state | What happens with wake support enabled |
| --- | --- |
| Locked screen or display off, computer awake | Watcher continues checking while you stay signed in. |
| Mac asleep, lid open | With approval, Watcher requests a one-time wake for the next eligible reset. |
| MacBook closed on a desk | The most reliable local setup is [Apple’s closed-display configuration](https://support.apple.com/en-us/102501) with power, external display, keyboard and mouse. **Closed-lid assist** can request awake time on AC. macOS can still suspend the app or network, especially without a display. |
| MacBook closed without a display or on battery | Lid assist uses an AC-only request. macOS can keep the Mac asleep or cut connectivity. Expect the next check on resume if the wake does not run. |
| Windows sleep (S3) | Watcher requests a [wake timer](https://learn.microsoft.com/en-us/windows/win32/power/system-wake-up-events). Firmware and the active power plan, including battery policy, determine whether it fires. |
| Windows hibernation (S4) | A wake requires hardware and policy support for restoring the hibernated user session. The app can run once that session and its network are restored. |
| Windows [Modern Standby (S0 low-power idle)](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/integrating-apps-with-modern-standby) | Windows can suspend desktop applications and network traffic. A timer on the dashboard does not guarantee execution during standby. |
| Windows shutdown, including Fast Startup, or sign-out | [Shutdown ends the user session](https://learn.microsoft.com/en-us/windows/win32/power/system-power-states). The local app and timer stop. Enable **Start at login** to check after you next sign in. |

If your MacBook stays asleep with the lid closed, you can optionally run the [same delivery engine on an always-on host](docs/runner.md). Sign in to the CLI on that host and disable auto-send on the MacBook. Use one sender per account as machines do not share delivery history.

### Set up a local wake

1. Configure **Auto-send** first. Leave Watcher running in the menu bar or tray.
2. Open **Settings → Sleep and auto-send → Wake for auto-send**, then **Save changes**. This setting is off by default. It never enables a message rule.
3. **macOS** — Click **Allow this session** and approve the macOS administrator prompt. Repeat after each app launch, including login and updates. A temporary helper schedules only a one-time `wake` using the [macOS power scheduler](https://developer.apple.com/documentation/iokit/1557076-iopmschedulepowerevent). It exits when you turn the feature off or quit Watcher. For a plugged-in MacBook, **Closed-lid assist** requests that macOS stay awake for up to five hours before each eligible reset. This can increase heat and power use. Use a ventilated desk and turn it off before putting the laptop in a bag.
4. **Windows** — Keep the user session signed in. Check “Allow wake timers” in advanced power options if available. In an elevated terminal, [`powercfg /a`, `powercfg /waketimers` and `powercfg /lastwake`](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/powercfg-command-line-options) show available sleep states, pending timers and the last wake source.
5. Look for **Wake requested for** in Settings. On macOS, `pmset -g sched` lists entries named `app.hobbychive.watcher.*`. An eligible window needs prior usage and a known reset time. **Only after reaching 100%** also affects scheduling. Pausing or turning off the rule removes its wake request.

Watcher aims for five seconds after the reported reset. The OS decides whether to wake. A wake can light up the display. Watcher verifies the account, lower usage and availability before sending. If the network is slow, it can retry the **read** every 20 seconds for up to three minutes after the reset. A successful send with a previously idle timer can keep the computer awake for up to another 90 seconds for the follow-up check. Watcher then releases its temporary power requests and leaves sleep timing to the OS. It never forces the computer back to sleep.

If a wake fails, the next launch or resume checks again. A newly observed reset can qualify only within its own period, so a five-hour reset missed by five hours or more is skipped. Watcher never replays a backlog or retries an uncertain send. A first message sent at 11 AM cannot start the clock retroactively at 9 AM.

After initial approval you can close the browser. Background checks and sends use the official tool’s local session. An expired sign-in stops wake requests for that service. If the credential store is locked, unlock the computer and refresh. Use **Sign in again** if needed. Watcher never opens a login page on wake. A same-account recovery still requires fresh limits and an unexpired event. Changing the account or executable turns off that rule. A pending five-hour event expires after five hours and a weekly event after one week.

Automated tests cover scheduling, cancellation, recovery and duplicate prevention. Physical closed-lid wake and Windows sleep transitions still need hardware testing. The macOS app is ad hoc signed and unnotarized. The Windows installer is cross-built and unsigned.

## Privacy and cleanup

- Each attempt has a new private workspace. Watcher removes its verified temporary files after success or failure. An ownership mismatch pauses auto-send and exposes a **Retry cleanup** action.
- The activity list omits message and reply text. Showing a successful delivery is optional. Saved templates are stored in plain text in the local database, so avoid secrets.
- One-shot mode switches off after the attempt and clears the original saved text only on confirmed success. An edit made during delivery is preserved.
- Cleanup leaves existing conversations, shared CLI storage, unrelated files, provider records and organization logs alone. It cannot guarantee erasure from backups, OS storage or external services.

See [the data lifecycle and cleanup checks](docs/privacy.md) for details.

## Updates and compatibility

Official builds use the [latest stable release](https://github.com/hobbychive/Watcher/releases/latest) by default. Open **Settings → Updates → Check for updates** to check immediately or turn on daily checks. A dot beside Settings marks an available version. Review it and select **Install → Install and restart** when ready. The app keeps your settings. If you use wake scheduling on macOS, grant permission again after restarting. Updates require a valid signature matching the [release public key](release/watcher.pub) and the announced version.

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
