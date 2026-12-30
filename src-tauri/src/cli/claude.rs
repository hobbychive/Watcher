//! Read only the built-in /usage dialog, through a real pseudo-terminal.
//! Never pass /usage to print mode: it could be interpreted as a user prompt.
use super::{Client, Failure, Result, HIDDEN_ENV};
use crate::model::{account_key, now, Period, Reading, Sample, Service, Window};
use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, NaiveTime, TimeZone};
use chrono_tz::Tz;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use regex::Regex;
use serde_json::Value;
use std::{
    io::{Read, Write},
    sync::{mpsc, LazyLock},
    thread,
    time::{Duration, Instant},
};

// Claude Code on macOS can return loggedIn=false for an existing Keychain
// login if its parent was launched without USER. Only fill an absent value,
// only in Claude children. Never consult a shell profile or the Keychain.
#[cfg(target_os = "macos")]
pub(super) fn missing_user() -> Option<&'static str> {
    static NAME: LazyLock<Option<String>> = LazyLock::new(|| {
        let result = std::process::Command::new("/usr/bin/id")
            .arg("-un")
            .env_clear()
            .output()
            .ok()?;
        let name = String::from_utf8(result.stdout).ok()?;
        let name = name.trim_end_matches(['\n', '\r']);
        (result.status.success() && !name.is_empty() && !name.contains(['\n', '\r', '\0']))
            .then(|| name.to_owned())
    });
    if std::env::var_os("USER").is_some_and(|s| !s.is_empty()) {
        return None;
    }
    NAME.as_deref()
}

fn first_party(auth: &Value) -> bool {
    (auth["apiKeySource"].is_null() || matches!(auth["apiKeySource"].as_str(), Some("" | "none")))
        && (auth["apiProvider"].is_null() || auth["apiProvider"] == "firstParty")
}

pub(super) fn subscription(auth: &Value) -> bool {
    auth["loggedIn"] == true && auth["authMethod"] == "claude.ai" && first_party(auth)
}

pub(super) async fn auth_status(client: &Client) -> Result<Value> {
    let out = client
        .output(&["auth", "status", "--json"], None, 10)
        .await
        .map_err(|e| match e {
            Failure::Unavailable | Failure::Format => Failure::ClaudeAuth,
            other => other,
        })?;
    let auth: Value = serde_json::from_slice(&out).map_err(|_| Failure::ClaudeAuth)?;
    match auth["loggedIn"].as_bool() {
        Some(false)
            if first_party(&auth)
                && (auth["authMethod"].is_null()
                    || matches!(auth["authMethod"].as_str(), Some("claude.ai" | "none"))) =>
        {
            Err(Failure::Login)
        }
        Some(true) if subscription(&auth) => Ok(auth),
        Some(_) => Err(Failure::OtherLogin),
        None => Err(Failure::ClaudeAuth),
    }
}

async fn identity(client: &Client) -> Result<(String, Option<String>)> {
    let auth = auth_status(client).await?;
    let email = auth["email"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(Failure::ClaudeProfile)?;
    let org = auth["orgId"]
        .as_str()
        .or_else(|| auth["storedLoginOrganizationUuid"].as_str())
        .unwrap_or("");
    let plan = auth["subscriptionType"]
        .as_str()
        .filter(|s| {
            !s.trim().is_empty()
                && s.len() < 40
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_ ".contains(&b))
        })
        .map(str::to_owned);
    Ok((account_key(Service::Claude, &[email, org]), plan))
}

pub async fn read(client: &Client, version: String, consent: bool) -> Result<Reading> {
    let (account, plan) = identity(client).await?;
    let thread_client = client.clone();
    let windows = tokio::task::spawn_blocking(move || usage_dialog(&thread_client, consent))
        .await
        .map_err(|_| Failure::Unavailable)??;
    // A Team weekly cap may still block the 5h window. Missing values must not be interpreted as free capacity.
    let available =
        (plan.is_some() && windows.len() == 2).then(|| windows.iter().all(|w| w.used < 100));
    Ok(Reading {
        account,
        sample: Sample {
            checked_at: now(),
            version,
            plan: plan.unwrap_or_default(),
            windows,
            available,
        },
    })
}

pub async fn send(
    client: &Client,
    account: &str,
    text: &str,
    permitted: impl FnOnce() -> bool,
) -> Result<()> {
    let (current, plan) = identity(client).await?;
    if current != account {
        return Err(Failure::AccountChanged);
    }
    if plan.is_none() {
        return Err(Failure::ClaudeProfile);
    }
    if !permitted() {
        return Err(Failure::Changed);
    }
    let output = client
        .output(
            &[
                "-p",
                "--safe-mode",
                "--no-chrome",
                "--no-session-persistence",
                "--permission-mode",
                "dontAsk",
                "--tools",
                "",
                "--disable-slash-commands",
                "--output-format",
                "json",
            ],
            Some(text),
            120,
        )
        .await
        .map_err(|_| Failure::Unconfirmed)?;
    let result: Value = serde_json::from_slice(&output).map_err(|_| Failure::Unconfirmed)?;
    if result["type"] == "result" && result["subtype"] == "success" && result["is_error"] == false {
        Ok(())
    } else {
        Err(Failure::Unconfirmed)
    }
}

pub(super) const SAFE_ARGS: &[&str] = &[
    "--safe-mode",
    "--no-chrome",
    "--tools",
    "",
    "--permission-mode",
    "dontAsk",
];
const ROWS: u16 = 54;
const COLS: u16 = 132;
fn usage_dialog(client: &Client, consent: bool) -> Result<Vec<Window>> {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: ROWS,
            cols: COLS,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|_| Failure::Start)?;
    let mut cmd = CommandBuilder::new(&client.path);
    cmd.args(SAFE_ARGS);
    cmd.cwd(&client.cwd);
    for key in HIDDEN_ENV {
        cmd.env_remove(key);
    }
    cmd.env("PATH", &client.path_env);
    #[cfg(target_os = "macos")]
    if let Some(name) = missing_user() {
        cmd.env("USER", name);
    }
    cmd.env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1");
    for (k, v) in [
        ("TERM", "xterm-256color"),
        ("NO_COLOR", "1"),
        ("DISABLE_AUTOUPDATER", "1"),
        ("DISABLE_TELEMETRY", "1"),
        ("LANG", "en_US.UTF-8"),
        ("LC_ALL", "en_US.UTF-8"),
        ("TZ", "UTC"),
    ] {
        cmd.env(k, v);
    }
    let mut reader = pair.master.try_clone_reader().map_err(|_| Failure::Start)?;
    let mut writer = pair.master.take_writer().map_err(|_| Failure::Start)?;
    let mut child = pair.slave.spawn_command(cmd).map_err(|_| Failure::Start)?;
    drop(pair.slave);
    let (tx, rx) = mpsc::sync_channel(64);
    // Keep draining output during shutdown. Closing the PTY too early can deadlock on macOS.
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = tx.send(buf[..n].to_vec());
        }
    });
    let result = read_frames(rx, &mut writer, consent.then_some(client.cwd.as_path()));
    #[cfg(unix)]
    if let Some(pid) = child.process_id() {
        // This is a dedicated, non-persistent UI probe with no active model turn.
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    let _ = child.kill();
    drop(writer);
    let _ = child.wait();
    drop(pair.master);
    result
}

fn read_frames(
    rx: mpsc::Receiver<Vec<u8>>,
    writer: &mut impl Write,
    consent: Option<&std::path::Path>,
) -> Result<Vec<Window>> {
    let mut terminal = vt100::Parser::new(ROWS, COLS, 0);
    let deadline = Instant::now() + Duration::from_secs(24);
    let mut typed = None;
    let mut submitted = None;
    let mut screen = String::new();
    let mut candidate = None;
    let mut last_candidate = Instant::now();
    let mut bytes = 0;
    let mut accepted = false;
    let mut moved = false;
    let mut trust_since = None;
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => {
                bytes += chunk.len();
                if bytes > 2_097_152 {
                    return Err(Failure::Format);
                }
                if chunk.windows(4).any(|p| p == b"\x1b[6n") {
                    writer
                        .write_all(b"\x1b[1;1R")
                        .map_err(|_| Failure::Unavailable)?;
                }
                terminal.process(&chunk);
                screen = terminal.screen().contents().to_lowercase();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Failure::Unavailable),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if screen.contains("trust this folder") || screen.contains("trust the files") {
            let dir = consent.ok_or(Failure::TrustRequired)?;
            // The terminal can draw a path across several frames. If it
            // stays abbreviated or differs, never approve or infer onboarding.
            if !accepted
                && trust_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3)
            {
                return Err(Failure::ClaudeWorkspace);
            }
            if !accepted && typed.is_none() && trust_target(&terminal.screen().contents(), dir)? {
                // This approval is only reachable after a fresh, explicit UI action.
                // Current Claude versions initially select "No, exit".
                let mut lines = screen.lines().map(dialog_line);
                if lines
                    .clone()
                    .any(|s| s.starts_with('❯') && s.contains("yes, i trust this folder"))
                {
                    writer.write_all(b"\r").map_err(|_| Failure::Unavailable)?;
                    accepted = true;
                } else if !moved
                    && lines.any(|s| s.starts_with('❯') && s.contains("no, exit"))
                    && screen.contains("yes, i trust this folder")
                {
                    writer
                        .write_all(b"\x1b[B")
                        .map_err(|_| Failure::Unavailable)?;
                    moved = true;
                }
            }
            continue;
        }
        if login_required(&screen) {
            return Err(Failure::ClaudeExpired);
        }
        if screen.contains("unable to connect to anthropic")
            || screen.contains("failed to connect to api.anthropic")
        {
            return Err(Failure::Unavailable);
        }
        if screen.contains("choose the text style")
            || screen.contains("choose your theme")
            || (screen.contains("welcome to claude code") && screen.contains("let's get started"))
        {
            return Err(Failure::Interactive);
        }
        if typed.is_none() {
            if ready_for_usage(&screen) {
                writer
                    .write_all(b"/usage")
                    .map_err(|_| Failure::Unavailable)?;
                typed = Some(Instant::now());
            }
            continue;
        }
        if submitted.is_none() {
            // Enter only after Claude's own menu confirms this is the built-in usage command.
            if typed.is_some_and(|t: Instant| t.elapsed() >= Duration::from_millis(180))
                && usage_selected(&screen)
            {
                writer.write_all(b"\r").map_err(|_| Failure::Unavailable)?;
                submitted = Some(Instant::now());
            }
            continue;
        }
        if stale(&screen) {
            candidate = None;
            continue;
        }
        if let Ok(parsed) = parse_screen(&screen, now()) {
            if candidate.as_ref() != Some(&parsed) {
                last_candidate = Instant::now();
                candidate = Some(parsed);
            }
            if last_candidate.elapsed() >= Duration::from_millis(700)
                && submitted.is_some_and(|t| t.elapsed() >= Duration::from_millis(1400))
            {
                return candidate.ok_or(Failure::Format);
            }
        } else {
            candidate = None;
        }
    }
    if stale(&screen) {
        Err(Failure::Cached)
    } else if typed.is_none() {
        Err(Failure::ClaudeScreen)
    } else if submitted.is_none() {
        Err(Failure::ClaudeMenu)
    } else {
        Err(Failure::Format)
    }
}

fn dialog_line(line: &str) -> &str {
    // The official macOS prompt uses a non-breaking space after ❯.
    line.trim_matches(|c: char| c == '│' || c.is_whitespace())
}

fn ready_for_usage(screen: &str) -> bool {
    screen.contains("safe mode:")
        && screen.lines().any(|line| {
            // A new installation may display a suggestion in an empty prompt.
            dialog_line(line).strip_prefix('❯').is_some_and(|text| {
                let hint = text.trim();
                hint.is_empty() || hint.starts_with("try \"") || hint.starts_with("try “")
            })
        })
}

fn usage_selected(screen: &str) -> bool {
    screen.contains("show session cost")
        && screen.lines().any(|line| {
            dialog_line(line)
                .strip_prefix('❯')
                .and_then(|text| text.trim_start().strip_prefix("/usage"))
                .is_some_and(|rest| {
                    // The menu description may be on the selected line or
                    // below the input. Never submit arguments or a near match.
                    rest.is_empty()
                        || (rest.starts_with(char::is_whitespace)
                            && rest.trim_start().starts_with("show session cost"))
                })
        })
}

pub(super) fn empty_workspace(dir: &std::path::Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(dir).map_err(|_| Failure::ClaudeWorkspace)?;
    if dir.file_name() != Some(std::ffi::OsStr::new("usage-workspace"))
        || !metadata.is_dir()
        || metadata.is_symlink()
        || std::fs::read_dir(dir)
            .map_err(|_| Failure::Start)?
            .next()
            .is_some()
    {
        return Err(Failure::ClaudeWorkspace);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(Failure::ClaudeWorkspace);
        }
    }
    Ok(())
}

fn trust_target(screen: &str, dir: &std::path::Path) -> Result<bool> {
    empty_workspace(dir)?;
    let mut names = vec![
        dir.to_owned(),
        dir.canonicalize().map_err(|_| Failure::ClaudeWorkspace)?,
    ];
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        if let Ok(relative) = dir.strip_prefix(home) {
            names.push(std::path::Path::new("~").join(relative));
        }
    }
    // Ignore decorative vertical borders, never accept a partial path.
    Ok(names.iter().filter_map(|n| n.to_str()).any(|n| {
        screen.lines().any(|line| {
            let value = line.trim_matches(['│', ' ']);
            #[cfg(windows)]
            {
                let target = n.trim_start_matches(r"\\?\").replace('\\', "/");
                value.replace('\\', "/").eq_ignore_ascii_case(&target)
            }
            #[cfg(not(windows))]
            {
                value == n
            }
        })
    }))
}

fn login_required(s: &str) -> bool {
    [
        "select login method",
        "please run /login",
        "not logged in",
        "please sign in again",
        "oauth token has expired",
        "authentication token expired",
    ]
    .iter()
    .any(|message| s.contains(message))
}

fn stale(s: &str) -> bool {
    [
        "refreshing usage",
        "as of ",
        "last known",
        "failed to load",
        "error loading",
        "couldn't load",
        "rate limited",
        "rate-limited",
        "unable to load",
        "couldn't refresh",
        "could not fetch",
        "failed to fetch",
        "usage data is temporarily unavailable",
        "cached usage",
        "error fetching",
    ]
    .iter()
    .any(|word| s.contains(word))
}

static PERCENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,3})(?:\.\d+)?\s*%\s*(used|remaining|left)\b").unwrap());
static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^(?:resets?\s+(?:at\s+)?)?(?:(?:(tomorrow|today)|([a-z]{3,9})\s+(\d{1,2})(?:,\s*(\d{4}))?)\s+(?:at\s+)?)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?(?:\s*\(([^)]+)\))?$"
).unwrap()
});

fn parse_screen(screen: &str, at: i64) -> Result<Vec<Window>> {
    let lower = screen.to_lowercase();
    if login_required(&lower) {
        return Err(Failure::Login);
    }
    if stale(&lower) {
        return Err(Failure::Cached);
    }
    let lines: Vec<_> = lower
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut windows = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let label = line.trim_start_matches(['│', ' ']);
        let period = if label == "current session"
            || label == "5-hour limit"
            || label == "current 5-hour limit"
        {
            Period::FiveHour
        } else if label == "current week (all models)"
            || label == "current week"
            || label == "weekly limit (all models)"
        {
            Period::Weekly
        } else {
            continue;
        };
        if windows.iter().any(|w: &Window| w.period == period) {
            return Err(Failure::Format);
        }
        let mut used = None;
        let mut resets_at = None;
        for text in lines.iter().skip(i + 1).take(4) {
            let v = text
                .trim_start_matches(['│', ' '])
                .trim_end_matches(['│', ' ']);
            if v.starts_with("current ") || v.starts_with("what's") || v.contains("limit (") {
                break;
            }
            if let Some(cap) = PERCENT.captures(v) {
                let n: u8 = cap[1].parse().map_err(|_| Failure::Format)?;
                if n > 100 || used.is_some() {
                    return Err(Failure::Format);
                }
                used = Some(if &cap[2] == "used" { n } else { 100 - n });
            } else if v.starts_with("resets ") {
                resets_at = Some(parse_deadline(v, at, period)?);
                break;
            } else if v.contains("not started")
                || v.starts_with("you haven't used")
                || v.starts_with("no usage yet")
            {
                used = Some(0);
                break;
            }
        }
        let used = used.ok_or(Failure::Format)?;
        if resets_at.is_none() && used > 0 {
            return Err(Failure::Format);
        }
        windows.push(Window {
            period,
            used,
            resets_at,
        });
    }
    // Some subscriptions have no five-hour allowance. A weekly-only
    // reading is display-only, even if it came from a partially drawn UI.
    if windows.is_empty() {
        return Err(Failure::NoLimits);
    }
    Ok(windows)
}

fn parse_deadline(line: &str, now: i64, period: Period) -> Result<i64> {
    let m = CLOCK.captures(line.trim()).ok_or(Failure::Format)?;
    let timezone = if let Some(z) = m.get(8) {
        chrono_tz::TZ_VARIANTS
            .iter()
            .copied()
            .find(|t| t.name().eq_ignore_ascii_case(z.as_str()))
            .ok_or(Failure::Format)?
    } else {
        Tz::UTC
    };
    let current = timezone
        .timestamp_opt(now, 0)
        .single()
        .ok_or(Failure::Format)?;
    let mut hour: u32 = m[5].parse().map_err(|_| Failure::Format)?;
    if let Some(ampm) = m.get(7) {
        if hour == 0 || hour > 12 {
            return Err(Failure::Format);
        }
        hour = hour % 12
            + if ampm.as_str().eq_ignore_ascii_case("pm") {
                12
            } else {
                0
            };
    }
    let minute = m
        .get(6)
        .map(|m| m.as_str())
        .unwrap_or("0")
        .parse()
        .map_err(|_| Failure::Format)?;
    let time = NaiveTime::from_hms_opt(hour, minute, 0).ok_or(Failure::Format)?;
    let mut date = current.date_naive();
    if let Some(month) = m.get(2) {
        let months = [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ];
        let month = months
            .iter()
            .position(|s| month.as_str().to_lowercase().starts_with(s))
            .ok_or(Failure::Format)? as u32
            + 1;
        let day = m[3].parse().map_err(|_| Failure::Format)?;
        let year = m
            .get(4)
            .and_then(|s| s.as_str().parse().ok())
            .unwrap_or(date.year() + i32::from(month < date.month()));
        date = NaiveDate::from_ymd_opt(year, month, day).ok_or(Failure::Format)?;
    } else if m
        .get(1)
        .is_some_and(|s| s.as_str().eq_ignore_ascii_case("tomorrow"))
        || (m.get(1).is_none() && time < current.time())
    {
        date += ChronoDuration::days(1);
    }
    let ts = timezone
        .from_local_datetime(&date.and_time(time))
        .single()
        .ok_or(Failure::Format)?
        .timestamp();
    if ts < now - 60 || ts > now + period.seconds() + 3600 {
        return Err(Failure::Format);
    }
    Ok(ts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_suggested_prompts_still_require_the_exact_builtin_menu() {
        for p in ["❯", "❯\u{a0} ", "│ ❯\u{a0}try \"an example\" │"] {
            assert!(ready_for_usage(&format!(
                "welcome to claude code!\nsafe mode: on\n{p}"
            )));
        }
        for p in ["❯ no, exit", "❯ accept", "❯ /login", "❯ previous text"] {
            assert!(!ready_for_usage(&format!("safe mode: on\n{p}")));
        }
        assert!(!ready_for_usage("❯\u{a0}"));
        assert!(usage_selected(
            "❯\u{a0}/usage   show session cost, plan usage, and activity stats"
        ));
        assert!(usage_selected("❯ /usage\n show session cost, plan usage"));
        for other in [
            "❯ /usage-credits",
            "❯ text/usage",
            "❯ /usageMore",
            "/usage",
            "❯ /usage extra",
            "❯ /usageshow session cost",
        ] {
            assert!(!usage_selected(&format!("{other}\nshow session cost")));
        }
        assert!(!usage_selected("❯ /usage"));
    }

    fn ts(date: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(date)
            .unwrap()
            .timestamp()
    }

    #[test]
    fn distinguishes_a_zero_percent_timer_across_midnight_from_an_idle_session() {
        let at = ts("2026-12-29T22:20:00+09:00");
        let weekly = "Current week (all models)\n15% used\nResets Jan 2 at 7am (Asia/Seoul)";
        let active = parse_screen(
            &format!("Current session\n0% used\nResets 3am (Asia/Seoul)\n{weekly}"),
            at,
        )
        .unwrap();
        let reset = ts("2026-12-30T03:00:00+09:00");
        assert_eq!(active[0].used, 0);
        assert_eq!(active[0].resets_at, Some(reset));
        for idle in ["You haven't used your session yet", "0% used"] {
            let expired =
                parse_screen(&format!("Current session\n{idle}\n{weekly}"), reset + 360).unwrap();
            assert_eq!(expired[0].used, 0);
            assert_eq!(expired[0].resets_at, None);
            assert_eq!(expired[1], active[1]);
        }
    }

    #[test]
    fn local_clock_midnight_and_year_rollover() {
        let at = ts("2026-12-31T22:00:00+09:00");
        let sample="Current session\n ━━ 31% used\n Resets 12:30am (Asia/Seoul)\nCurrent week (all models)\n ━━━ 20% left\n Resets Jan 3 at 7am (Asia/Seoul)\nCurrent week (Sonnet only)\n 100% used";
        let parsed = parse_screen(sample, at).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].used, 31);
        assert_eq!(parsed[1].used, 80);
        assert_eq!(parsed[0].resets_at, Some(ts("2027-01-01T00:30:00+09:00")));
        assert_eq!(parsed[1].resets_at, Some(ts("2027-01-03T07:00:00+09:00")));
    }

    #[test]
    fn rejects_cached_partial_and_ambiguous_rows() {
        let at = ts("2026-12-29T11:00:00Z");
        let good = "Current session\n 12% used\n Resets 2pm (UTC)";
        for stale in [
            "Refreshing usage",
            "As of 5 minutes ago",
            "Couldn't load",
            "Failed to fetch",
            "Rate limited",
        ] {
            assert!(matches!(
                parse_screen(&format!("{good}\n{stale}"), at),
                Err(Failure::Cached)
            ));
        }
        for bad in [
            "Current session\n 20% used",
            "Current session\n 101% used\n Resets 2pm (UTC)",
            "Current session\n 90% left\n Resets 7pm (UTC)",
            "Current session\n 25% used\n Resets 2pm (Moon/Sea)",
            "Current session\n Current week\n 99% used\n Resets 12pm (UTC)",
        ] {
            assert!(parse_screen(bad, at).is_err());
        }
        assert!(parse_screen(&format!("{good}\n{good}"), at).is_err());
        assert_eq!(
            parse_screen("Current session\n You haven't used your session yet", at).unwrap()[0]
                .used,
            0
        );
    }

    #[test]
    fn weekly_only_is_visible_without_claiming_a_five_hour_timer() {
        let at = ts("2026-12-29T12:00:00Z");
        let screen = "Current week (all models)\n13% used\nResets Dec 31 at 1pm (UTC)";
        let parsed = parse_screen(screen, at).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].period, Period::Weekly);
        assert_eq!(parsed[0].used, 13);
        for text in [
            "Please run /login",
            "OAuth token has expired",
            "Not logged in",
        ] {
            assert!(matches!(
                parse_screen(&format!("{screen}\n{text}"), at),
                Err(Failure::Login)
            ));
        }
        assert!(parse_screen(
            "Current week (Sonnet only)\n14% used\nResets Dec 31 at 1pm (UTC)",
            at
        )
        .is_err());
    }

    #[test]
    fn handles_12h_24h_and_rejects_dst_ambiguity() {
        let at = ts("2026-12-29T10:15:00Z");
        for clock in [
            "Resets 12pm",
            "Resets today at 12:00",
            "Resets at 12:00 (UTC)",
        ] {
            assert_eq!(
                parse_deadline(clock, at, Period::FiveHour).unwrap(),
                ts("2026-12-29T12:00:00Z")
            );
        }
        let fall = ts("2026-11-01T00:40:00-04:00");
        assert!(
            parse_deadline("Resets 1:30am (America/New_York)", fall, Period::FiveHour).is_err()
        );
        let spring = ts("2026-03-08T00:40:00-05:00");
        assert!(
            parse_deadline("Resets 2:30am (America/New_York)", spring, Period::FiveHour).is_err()
        );
    }
}
