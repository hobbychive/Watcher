# Connecting a web subscription

[Watcher](../README.md) · [한국어](connections.ko.md) · [Data and cleanup](privacy.md)

**Watcher 1.1.3 · 30 December 2026.** Guided setup is experimental and uses the official local client. Watcher has no web automation, password field or cookie import.

![Dashboard showing both connection options with auto-send off, using simulated data](images/connect.png)

## What the connection authorizes

| Step | ChatGPT through Codex | Claude through Claude Code |
| --- | --- | --- |
| Sign in | Codex App Server starts its own ChatGPT flow. Watcher opens the validated provider URL in the default browser and waits for a matching completion. | The unmodified Claude Code program opens its own subscription login. Any first-run or trust step is separate. |
| Read usage | Read the active ChatGPT identity and the Codex usage bucket. Recognize windows of 300 or 10,080 minutes, in either order. | Confirm a Claude subscription, then read the built-in English `/usage` screen in safe mode. Look for the current session and overall weekly allowance. |
| Confirm a reset | Require a previously used window, its previous deadline to pass, lower usage, and either a future deadline or zero usage with no deadline. | Apply the same checks to the five-hour window. Watcher also recognizes [a verified 0% window](../README.md#what-watcher-measures) after a successful send. Weekly capacity can block delivery but cannot start it. |
| Allow a send | Require affirmative `ordinaryUsageAllowed`, all known windows, no active blocker and a second account and allowance check. | Require both supported limits below 100%, a fresh screen, and the same subscription identity immediately before dispatch. |
| Confirm a reply | Require a successful non-interactive process and a completed turn with no reported failure. | Require a successful non-interactive process and a non-error success result. |
| Check the next timer | When a five-hour window was idle, check for a future reset time after delivery. Weekly-only accounts have no five-hour check. | Check for a new session deadline if the session was idle. A deadline already present before sending is reported separately. |

A successful sign-in alone never enables a rule. A new rule needs a recent supported reading for its selected windows. You can arm a rule while an identified limit is exhausted. Dispatch waits for positive availability. If the provider returns incomplete information, leave auto-send off and compare the provider’s own Usage page.

## Claude first run

If Codex works and Claude still asks you to connect, leave Codex as it is. Claude Code can report a valid subscription sign-in before its interactive setup is complete.

<details>
<summary>Find the Claude code and the sign-in check on the dashboard (example data)</summary>

![The Claude card shows CC-SIGNED_OUT and I already signed in. Codex stays connected.](images/claude-sign-in.png)

</details>

1. Unlock the Mac. If you signed in from Terminal, choose **I already signed in** on the Claude card. This checks the selected tool again without opening a browser. If you have multiple copies, compare the executable under **Settings → Account connections** with the one you used.
2. For **CC-SETUP** or **CC-PROMPT**, choose **Open setup**. Check the official executable and empty `usage-workspace` path, then select **Open in terminal**. Finish the prompts yourself. When the message input appears, close that window without sending anything. Select **Check again** in Watcher. If the terminal did not open, choose **Show tool in folder** and open the verified tool manually.
3. For **CC-TRUST**, review **Connect folder**. Approve only the empty folder shown in Watcher. If the path is unexpected or the folder contains files, stop. Do not delete files to make this check pass.
4. Compare the limits with Claude’s Usage page. Leave auto-send off until the account and available limits are clear.

On **v1.1.0**, you can open the same interactive Claude Code client once, finish its prompts, exit without sending a message, and refresh Watcher. Watcher v1.1.1 and later include the macOS login fix.

| Code on the Claude card | What to check |
| --- | --- |
| `CC-SIGNED_OUT`, `CC-EXPIRED` | Check the same Mac user and subscription sign-in. Retry the read first. Sign in through Claude Code if required. |
| `CC-AUTH_STATUS`, `CC-PROFILE`, `CC-LOGIN_METHOD` | The tool did not confirm a usable subscription identity. Unlock the Mac, check the selected tool and use the subscription sign-in. Watcher leaves API credentials alone. |
| `CC-WORKSPACE` | Watcher could not confirm the folder. Check its exact path and contents before trying again. |
| `CC-USAGE_MENU`, `CC-USAGE_FORMAT`, `CC-CACHED` | Check the client version and the built-in usage screen. A changed menu or stale reading can prevent verification. |
| `CC-START`, `CC-READ`, `CC-TIMEOUT` | Check the selected executable and network, then refresh. |

To report a problem, click the code to copy a line such as `Watcher 1.1.3 · macOS · Claude Code · CC-SETUP`. Share only that line. Keep account details, terminal output, logs and login URLs private.

## Why the official tools are needed

### ChatGPT

[Sign in with ChatGPT for local open-source apps](https://developers.openai.com/siwc/token-sharing-open-source) distinguishes identity from permission to use a subscription. An eligible user can separately authorize [Responses API inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference). A completed response verifies one request. The reviewed documentation did not provide an authorized way to obtain the full live quota percentages and reset deadlines from that grant. A quota error cannot substitute for continuous monitoring. The [App Server guide for this grant](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server) also describes inference with an external token. Watcher does not register an OAuth client, store that grant or call the Responses API directly. See the [Sign in with ChatGPT terms](https://openai.com/policies/sign-in-with-chatgpt-terms/).

Watcher instead uses [Codex’s native App Server](https://learn.chatgpt.com/docs/app-server) over standard input and output. The interactive path uses `account/login/start` with type `chatgpt`, a matching `account/login/completed` and cancellation when needed. The official client receives the loopback callback and manages tokens. Scheduled reads use `account/read` and `account/rateLimits/read`. The app does not request reset credit details, redeem a reset or send test prompts to discover remaining capacity.

[Shared allowances](https://help.openai.com/en/articles/20001625-understanding-chatgpt-and-codex-shared-usage-limits) depend on rollout and workspace. Plus and Business Standard can have five-hour and weekly windows. Pro and Business Premium can have only weekly limits. Ordinary Instant text chats do not draw on this shared allowance. The [first qualifying use](https://help.openai.com/en/articles/20001516-managing-usage-with-gpt-6-astra-in-chatgpt-and-codex) matters for a first-use window. A [third-party app’s weekly cap](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites) can be reached before the overall allowance. Watcher displays only the Codex windows the account reports. It cannot infer all ChatGPT features or app-specific limits.

### Claude

[Claude and Claude Code share plan usage](https://support.claude.com/en/articles/11647753-how-do-usage-and-length-limits-work). A qualifying first message starts a five-hour session where one exists. Weekly resets have their own schedule. Verified Ultra accounts can lack a five-hour limit. There can also be model- or organization-specific restrictions beyond the two rows Watcher reads. Check [Claude usage](https://claude.ai/settings/usage) if the account is blocked. [Claude API billing](https://support.claude.com/en/articles/9876003-why-is-claude-api-usage-billed-separately-from-my-paid-claude-plan) is separate.

The user signs in to [Claude Code itself](https://code.claude.com/docs/en/authentication) with `claude auth login --claudeai`. Watcher never offers a Claude identity session of its own, captures the login URL or exchanges a Claude token. The official binary is downloaded directly from the publisher’s package on request and remains unmodified. It is not part of the Watcher installer. Watcher leaves the tool’s own login choices available and supports monitoring subscription mode only.

[Anthropic’s conditions](https://code.claude.com/docs/en/legal-and-compliance) cover products running Claude Code, commercial terms, binary integrity, branding, credential handling and use on behalf of others. A local implementation is not evidence of provider approval. Review the applicable terms and any permissions needed before distributing this integration. Do not turn it into a hosted credential proxy.

## Local verification and remaining tests

| Evidence | Result |
| --- | --- |
| Official packages | Checked the pinned SHA-512, size and extraction of both tools on both architectures for macOS and Windows. Ran the installed versions in temporary directories on Apple Silicon. |
| Sign-in boundary | In an empty Codex profile, an unauthenticated quota request failed, the login flow returned a provider URL with a local callback, and cancellation succeeded. In an offline disposable Linux environment Claude Code requested a browser through a test opener. Neither test approved a real account. |
| Existing tools | Claude five-hour and weekly data and weekly-only Codex data have been observed with existing clients. A later reset time alone cannot establish which request started a new window. |
| macOS first run | With Claude Code 2.1.358, removing `USER` reproduced a missed sign-in. Supplying the OS username to the Claude process restored the sign-in. A new empty workspace stopped for permission. An already trusted workspace returned usage. No message was sent. |
| Automated tests | Synthetic provider processes, SQLite restarts and browser fixtures cover eligibility, cancellations, account changes, stale reads, network recovery, ambiguous replies, clock changes and one-shot delivery. The power test uses a recording substitute. |
| Still open | Clean-profile sign-in through the actual browsers, a live Plus five-hour transition, a new paid subscription turn and its timing, device sleep and closed-lid behavior, and runtime testing on Windows. |

### Reproduce the remaining checks

1. Use a separate OS profile with no existing CLI, or a test device with a known subscription. Disable other senders. Download from a trusted source and follow the [Mac first-launch steps](../README.md#installing-the-mac-app-for-the-first-time) where applicable. Leave auto-send off.
2. Cancel before download and verify no tool was installed. Retry and check the publisher, displayed version and package size. Sign in only in the official browser flow. Close the browser, restart Watcher and refresh. Compare the window names, percentages and reset times with the service. With an existing CLI, confirm that the path and sign-in remain unchanged.
3. Observe a used window across a real deadline without sending. Verify a fresh decrease and exactly one reset event. On a weekly-only plan, verify that no synthetic five-hour timer appears. Check that declining approval or losing authentication does not open a browser during background checks.
4. **Only if you accept actual subscription usage**, enable a single send with success recording, a short plain-text message and a known used window before its next reset. Avoid other requests from this account. Compare the pre-send timer, the single success event and subsequent timer independently. Look for the first follow-up after about 15 seconds and additional checks roughly every 30 seconds for about 90 seconds. A new timer only establishes sequence. Keep any account identifiers, OAuth URLs and messages out of test reports.
5. Check the [power conditions](../README.md#sleep-closed-lids-and-shutdown) first. With external power required, confirm that unplugging while awake withdraws only Watcher’s wake. Reconnecting should recalculate the next eligible time. A manual resume on battery should still check usage. Disconnecting during sleep can leave an existing alarm in place.
6. With permission to interrupt a test device, distinguish screen lock, Mac sleep, a closed MacBook with and without a powered display, and supported Windows standby or hibernation states. Record the requested time, actual resume time, network availability and first fresh reading. Sleep can interrupt a read or send. A powered-off Windows session is out of scope. If the laptop cannot run, use [one always-on sender](runner.md).
7. Simulate delayed networking across a reset, including an outage longer than five hours. A first fresh check on the same account should allow a single send for a verified reset into an unused five-hour window. Repeat with a new timer already running and check that the late send is skipped. Reconnect explicitly if authentication expired. Another account must turn the rule off. Restart after any ambiguous delivery and verify that it never repeats. If a timer or authorization is missing, inspect the reported reason and avoid sending extra probes.

For reproducible commands and package fixtures, see [Development](development.md).
