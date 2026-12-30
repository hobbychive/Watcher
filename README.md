<p align="center">
  <img src="public/watcher.png" width="88" height="88" alt="Watcher app icon">
</p>

<h1 align="center">Watcher</h1>

<p align="center"><strong>Start your next Claude Code or Codex usage window while you’re away.</strong></p>

<p align="center">
  <a href="https://hobbychive.github.io/Watcher/">Watcher website</a> ·
  <a href="https://github.com/hobbychive/Watcher/releases/latest">Download</a> ·
  <a href="#optional-auto-send">Set up auto-send</a> ·
  <a href="#sleep-closed-lids-and-shutdown">Sleep and shutdown</a> ·
  <a href="docs/privacy.md">Privacy and cleanup</a> ·
  <a href="docs/development.md">Build from source</a> ·
  <a href="docs/README.ko.md">한국어</a>
</p>

Your limit resets at **9 AM**, but you get back to your desk at **11 AM**. If the next five hours start with your first request, the clock sits idle for two hours.

With auto-send enabled, Watcher sends your first prompt through Claude Code or Codex CLI after it confirms a rate limit reset and checks that you have usage available. [Try the 5-hour example](https://hobbychive.github.io/Watcher/#example) with your own return time.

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

### [Watcher v1.1.3](https://github.com/hobbychive/Watcher/releases/tag/v1.1.3)

Watcher can now send on the first eligible check after [waking up](#sleep-closed-lids-and-shutdown), even if the previous reset was more than five hours ago. It also tracks Claude timers that still show 0% after a successful automatic message.

**Upgrading with auto-send on?** If Watcher can verify a missed reset and the five-hour window is still unused, your saved rule can send one message immediately after the update. This uses subscription capacity. Disable auto-send before updating if you want to skip it.

Wake scheduling and auto-send start off on new installations. Guided setup is experimental. See the [Claude first-run guide](docs/connections.md#claude-first-run) if you need help connecting.

Already using Watcher? Choose **Settings → Updates → Check for updates**. The check leaves the app running. Only **Install and restart** applies the update.

| Platform | Package | Verification |
| --- | --- | --- |
| macOS 12+ · Apple Silicon and Intel | [Universal DMG](https://github.com/hobbychive/Watcher/releases/download/v1.1.3/Watcher_1.1.3_universal.dmg) | Universal package and local signature verified. |
| Windows 10/11 · x64 | [Windows installer](https://github.com/hobbychive/Watcher/releases/download/v1.1.3/Watcher_1.1.3_x64-setup.exe) | Cross-built on macOS. Package and imports checked. Awaiting a Windows runtime test. |

### Installing the Mac app for the first time

Watcher has a local ad hoc signature. It has no Apple Developer ID signature or Apple notarization. Gatekeeper may block the first launch.

1. Download the DMG and `SHA256SUMS` from the **same version** of [hobbychive/Watcher on GitHub Releases](https://github.com/hobbychive/Watcher/releases). Find the line for your DMG in the [v1.1.3 checksum file](https://github.com/hobbychive/Watcher/releases/download/v1.1.3/SHA256SUMS) or the equivalent file for your version.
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

The countdown is local time until the reported reset. A timer alone cannot trigger a message. Normally Watcher needs a previous nonzero reading, the old deadline to pass and a fresh decrease with a new deadline or an idle zero. It checks that the service is available. An account change turns off auto-send for that service.

**Claude showing 0%** · A future reset time means a timer is running even when the percentage is zero. With no timer and no pending send, the next request can start a window. A first reading of 0% never starts an automatic message.

The idle row shows the time of the last successful Claude check. Checking usage alone does not start a five-hour window. Watcher can also recognize a 0% window after its own successful send. It must see a new five-hour timer on the same account, then see that timer end and the limit return to idle. The weekly check and **Only after reaching 100%** still apply.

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

**Wake computer when a limit resets** is off by default. Turn it on to request one wake about five seconds after the next eligible reset. **Wake only on external power** is on by default. It controls scheduled wakes only. If the computer is already awake or you wake it yourself, Watcher can check and send on battery.

### Set up a local wake

1. Configure **Auto-send** and leave Watcher running in the menu bar or tray. Enabling a wake does not enable sending.
2. Open **Settings → Sleep and auto-send**, enable **Wake computer when a limit resets**, choose the power condition and select **Save changes**.
3. On **macOS**, choose **Allow this session** and approve the administrator prompt. Repeat after each launch, including login and updates. A temporary helper manages only Watcher’s one-time [wake request](https://developer.apple.com/documentation/iokit/1557076-iopmschedulepowerevent). Turning off scheduling or quitting ends the helper.
4. On **Windows**, stay signed in. Hardware and power policy must support [wake timers](https://learn.microsoft.com/en-us/windows/win32/power/system-wake-up-events). Watcher does not change these settings.
5. Check **Wake schedule** for the power source and requested time. The selected window needs prior usage and a known deadline. **Only after reaching 100%** also applies. Pausing monitoring, disabling the relevant rule, losing authentication or quitting removes that wake. Other apps’ timers stay intact.

Upgrading keeps your wake choice, rules and other preferences. If the external-power option is missing, it defaults to on. The previous closed-lid setting has no effect.

### How external power affects scheduling

| What the OS reports | With the external-power option on |
| --- | --- |
| External power, including a plugged-in desktop or a full battery | Watcher schedules the next eligible reset. It uses the power source, independent of battery percentage and charging activity. |
| Battery, UPS power reported by macOS, or unknown source | Watcher requests cancellation of its own pending wake and shows the reason. When external power returns it calculates the next eligible time again. |
| Charger removed during sleep | Watcher may be suspended and unable to cancel immediately. A previously scheduled wake can still occur. |

Turn off **Wake only on external power** to allow requests on battery or when power status is unknown. The OS can still decline them. To inspect requests, look for `app.hobbychive.watcher.*` in `pmset -g sched` on Mac. On Windows, [`powercfg /a`, `/waketimers` and `/lastwake`](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/powercfg-command-line-options) show supported states, pending timers and the last wake source.

### What happens while you are away

| Device state | Expected behavior |
| --- | --- |
| Screen locked or off, computer awake | Checks continue while signed in. A locked credential store can require you to unlock and refresh. |
| Mac asleep, lid open | With session approval, macOS decides whether the requested wake runs. |
| MacBook with lid closed | For [Apple’s closed-display setup](https://support.apple.com/en-us/102501), connect power, an external display, keyboard and mouse. macOS can keep the Mac asleep or limit networking, especially without an external display. |
| Windows sleep (S3) or hibernation (S4) | The timer can request a wake if supported. The user session and network must be restored to send. |
| Windows [Modern Standby](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/integrating-apps-with-modern-standby) | Windows can suspend desktop apps and networking. A timer does not guarantee that Watcher runs. |
| Windows shutdown, including Fast Startup, or sign-out | [The user session ends](https://learn.microsoft.com/en-us/windows/win32/power/system-power-states). The app and timer stop. **Start at login** lets Watcher check after the next sign-in. |

**Watcher never blocks or forces sleep.** It does not request display activation, unlock the session, simulate user input or change system power settings. The OS may light the screen when waking. Watcher finishes each check or send and leaves sleep timing to the OS. The computer can sleep again during a check or stay awake because of user activity or other apps.

**When the computer wakes up** · With five-hour auto-send enabled, Watcher sends once on the first successful check that confirms a missed reset and an unused window. This also works after more than five hours asleep. If the last timer ended at 3 AM and you wake the computer at 9 AM, Watcher can send at 9 AM without waiting another polling interval. The first request starts the new window at that point. The missed time cannot be recovered.

Watcher must have tracked the previous window. It checks the same account, 0% used with no new timer, available capacity and your rule. Another request starting the window cancels this catch-up. The first reading on a new account never triggers a message. On upgrade from v1.1.2, Watcher can recover a saved 0% timer if it matches the latest successful Claude delivery on that account. It always checks the current state before sending.

If networking is slow, Watcher can retry **reads only** about every 20 seconds for up to three minutes after a reset or after resuming with an overdue window. It can also check for a new five-hour timer after a successful send. Both run only while awake. Watcher never schedules another wake just to retry the same event, check an unselected limit or observe a timer.

An expired sign-in requires a successful recheck. Watcher never opens a login page on wake. An account or executable change disables that rule. Other pending sends expire after their own period, five hours or one week. Watcher never sends a backlog or repeats a send with an uncertain result.

For a laptop that stays asleep, use [one always-on sender](docs/runner.md) and disable auto-send on the laptop. Each device keeps its own delivery history. [Verification and limits](docs/development.md#power-management) distinguish simulated transitions from hardware checks.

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
