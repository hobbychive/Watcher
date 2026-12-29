# An optional always-on host

[한국어](runner.ko.md) · [Sleep and closed lids](../README.md#sleep-closed-lids-and-shutdown)

If macOS suspends your closed MacBook, an always-on computer you control can run Watcher independently. For a second Mac with a graphical session, you can also use the desktop app there. **Turn off auto-send on the MacBook before enabling it elsewhere.** Each device has a separate database. Two active senders can send twice.

The command-line edition runs without a desktop session. It has no inbound network listener. It uses local subscription logins and queries the providers itself, even while the laptop is offline. No laptop pairing, cloud relay or copied account files are required.

## Set up a dedicated runner on Linux or macOS

1. As a regular user, install Rust (tested with 1.93), a C compiler, and the CLI you use. Sign in to that CLI on this host and check its subscription and quota. Keep the host online. The runner does not manage sleep or wake timers.
2. Build from the release and initialize a **new private directory**. Skip the first two lines inside an existing checkout of this version.

```sh
git clone --branch v1.1.0-beta.1 --depth 1 https://github.com/hobbychive/Watcher.git
cd Watcher
cargo build --release --locked --no-default-features --manifest-path src-tauri/Cargo.toml
bin="$PWD/src-tauri/target/release/watcher"
dir="$HOME/.watcher-runner"
"$bin" init "$dir"
```

3. Edit `$dir/runner.json` in a local editor. Both services start disabled. This example monitors only the Codex five-hour window. To select a weekly-only account, set `fiveHour` to false and `weekly` to true. For Claude Code, set `claude.monitor` to true and keep `claude.weekly` false.

```json
{
  "interval": 300,
  "claude": { "monitor": false, "weekly": false },
  "codex": {
    "monitor": true,
    "autoSend": false,
    "fiveHour": true,
    "weekly": false,
    "message": "Reply with OK."
  }
}
```

4. Import your changes and try a read. No message is sent by `check`. If Claude requests trust, inspect the empty `$dir/usage-workspace` directory and use `"$bin" connect-claude "$dir"` only if you approve it. Then check again.

```sh
chmod 600 "$dir/runner.json"
"$bin" configure "$dir"
"$bin" check "$dir"
```

5. To enable sending, set the chosen service’s `autoSend` to true and enter the text in `message`. Each prompt and reply uses quota. Keep secrets out of the template. Use `exhaustedOnly: true` in the rule if you want to send only after full exhaustion. Repeat `configure`, then run in the foreground.

```sh
"$bin" configure "$dir"
"$bin" run "$dir"
```

The first successful read establishes a baseline. Leave the process running in a persistent terminal session or under your usual user-level service manager with the same home directory and CLI path. If you restart it, run only `run`. Reimporting the file automatically could undo an account-change safety stop.

## Operating notes

- The command-line edition uses reusable messages. For one-shot text and automatic template removal, use the desktop edition.
- Stop the runner before configuring it. Use `"$bin" history "$dir"` to inspect recent events and `"$bin" clear-history "$dir"` to clear them while keeping delivery claims. Successful sends are omitted unless `recordSuccess` is true.
- The configuration and SQLite database store the saved message in plain text. Use a private folder on local disk and never commit or synchronize it. Avoid interrupting a delivery. On restart, Watcher checks cleanup receipts and suppresses a duplicate after an uncertain send.
- Changes to `runner.json` take effect only on explicit `configure`. Keep the same directory across restarts. Each instance takes an exclusive lock on its directory.
