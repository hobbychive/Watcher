use super::{terminate, Client, Failure, Result};
use crate::model::{account_key, now, Period, Reading, Sample, Service, Window};
use serde_json::{json, Value};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
    time::timeout,
};

struct Rpc {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Rpc {
    async fn write(&mut self, call: Value) -> Result<()> {
        self.input
            .write_all(format!("{call}\n").as_bytes())
            .await
            .map_err(|_| Failure::Unavailable)
    }
    async fn request(&mut self, id: u64, method: &str, params: Value) -> Result<Value> {
        self.write(json!({"id":id,"method":method,"params":params}))
            .await?;
        loop {
            let mut buf = Vec::new();
            let size = (&mut self.output)
                .take(1_048_576)
                .read_until(b'\n', &mut buf)
                .await
                .map_err(|_| Failure::Unavailable)?;
            if size == 0 || size == 1_048_576 {
                return Err(Failure::Unavailable);
            }
            let msg: Value = serde_json::from_slice(&buf).map_err(|_| Failure::Format)?;
            if msg.get("method").is_some() || msg["id"].as_u64() != Some(id) {
                continue;
            }
            if msg.get("error").is_some() {
                return Err(Failure::Unavailable);
            }
            return msg.get("result").cloned().ok_or(Failure::Format);
        }
    }
    async fn limits(&mut self, version: String) -> Result<Reading> {
        self.request(1,"initialize",json!({"clientInfo":{"name":"watcher","title":"Watcher","version":env!("CARGO_PKG_VERSION")}})).await?;
        self.write(json!({"method":"initialized","params":{}}))
            .await?;
        let identity = self
            .request(2, "account/read", json!({"refreshToken":false}))
            .await?;
        let account = &identity["account"];
        if account["type"] != "chatgpt" {
            return Err(Failure::Login);
        }
        let limits = self
            .request(
                3,
                "account/rateLimits/read",
                json!({"excludeResetCreditDetails":true}),
            )
            .await?;
        parse(account, &identity, &limits, version, now())
    }
}

pub async fn read(client: &Client, version: String) -> Result<Reading> {
    let mut server = client.command(&["app-server", "--stdio", "--forced-login-method", "chatgpt"]);
    if let Some(dir) = &client.run_root {
        server.arg("--log-dir").arg(dir.join("logs"));
    }
    let mut child = server
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| Failure::Start)?;
    let mut rpc = Rpc {
        input: child.stdin.take().ok_or(Failure::Start)?,
        output: BufReader::new(child.stdout.take().ok_or(Failure::Start)?),
    };
    let result = timeout(Duration::from_secs(20), rpc.limits(version)).await;
    drop(rpc);
    if timeout(Duration::from_secs(1), child.wait()).await.is_err() {
        terminate(&mut child).await;
    }
    result.unwrap_or(Err(Failure::Timeout))
}

fn parse(
    account: &Value,
    identity: &Value,
    data: &Value,
    version: String,
    at: i64,
) -> Result<Reading> {
    let bucket = data["rateLimitsByLimitId"]
        .get("codex")
        .unwrap_or(&data["rateLimits"]);
    if !bucket.is_object() || bucket["limitId"].as_str().is_some_and(|id| id != "codex") {
        return Err(Failure::NoLimits);
    }
    let email = account["email"].as_str().unwrap_or("");
    let user = identity["userId"].as_str().unwrap_or("");
    let workspace = data["accountId"]
        .as_str()
        .or_else(|| account["workspaceName"].as_str())
        .unwrap_or("");
    if user.is_empty() && email.is_empty() && workspace.is_empty() {
        return Err(Failure::Login);
    }
    let key = account_key(Service::Codex, &[user, email, workspace]);
    let mut windows = Vec::new();
    let mut blocked =
        !bucket["rateLimitReachedType"].is_null() || bucket["spendControlReached"] == true;
    let mut unknown = false;
    for w in [&bucket["primary"], &bucket["secondary"]] {
        if w.is_null() {
            continue;
        }
        let used = w["usedPercent"]
            .as_u64()
            .filter(|p| *p <= 100)
            .ok_or(Failure::Format)? as u8;
        blocked |= used == 100;
        let period = match w["windowDurationMins"].as_i64() {
            Some(300) => Period::FiveHour,
            Some(10080) => Period::Weekly,
            _ => {
                unknown = true;
                continue;
            }
        };
        if windows.iter().any(|known: &Window| known.period == period) {
            return Err(Failure::Format);
        }
        let resets_at = if w["resetsAt"].is_null() {
            None
        } else {
            Some(
                w["resetsAt"]
                    .as_i64()
                    .filter(|t| *t > 0 && *t <= at + period.seconds() + 3600)
                    .ok_or(Failure::Format)?,
            )
        };
        windows.push(Window {
            period,
            used,
            resets_at,
        });
    }
    if windows.is_empty() {
        return Err(Failure::NoLimits);
    }
    windows.sort_by_key(|w| w.period.seconds());
    // A null flag is intentionally not upgraded to true using percentages or the clock.
    let available = if blocked {
        Some(false)
    } else if unknown {
        None
    } else {
        data["ordinaryUsageAllowed"].as_bool()
    };
    let plan = account["planType"]
        .as_str()
        .filter(|s| s.len() < 45)
        .unwrap_or("chatgpt")
        .to_owned();
    Ok(Reading {
        account: key,
        sample: Sample {
            checked_at: at,
            version,
            plan,
            windows,
            available,
        },
    })
}

pub async fn send(
    client: &Client,
    account: &str,
    expected_periods: &[Period],
    text: &str,
    permitted: impl Fn() -> bool,
) -> Result<()> {
    let fresh = read(client, String::new()).await?;
    if fresh.account != account
        || fresh.sample.available != Some(true)
        || expected_periods
            .iter()
            .any(|p| !fresh.sample.windows.iter().any(|w| w.period == *p))
        || fresh.sample.windows.iter().any(|w| {
            w.resets_at
                .is_some_and(|deadline| deadline <= fresh.sample.checked_at)
        })
        || !permitted()
    {
        return Err(Failure::Changed);
    }
    let dir = client.run_root.as_ref().ok_or(Failure::Isolation)?;
    let path_option = |name: &str, sub: &str| {
        let path = dir.join(sub);
        let value = serde_json::to_string(path.to_str().ok_or(Failure::Isolation)?)
            .map_err(|_| Failure::Isolation)?;
        Ok::<_, Failure>(format!("{name}={value}"))
    };
    let db = path_option("sqlite_home", "db")?;
    let logs = path_option("log_dir", "logs")?;
    let output = client
        .output(
            &[
                "exec",
                "--ignore-user-config",
                "--skip-git-repo-check",
                "--ephemeral",
                "--sandbox",
                "read-only",
                "--web-search",
                "disabled",
                "--no-subagents",
                "--no-read-memories",
                "--disable",
                "shell_tool",
                "--disable",
                "shell_snapshot",
                "--disable",
                "image_generation",
                "--disable",
                "memories",
                "--disable",
                "apps",
                "--disable",
                "plugins",
                "--disable",
                "multi_agent_v2",
                "-c",
                "forced_login_method=\"chatgpt\"",
                "-c",
                "history.persistence=\"none\"",
                "-c",
                &db,
                "-c",
                &logs,
                "--json",
                "-",
            ],
            Some(text),
            120,
        )
        .await
        .map_err(|_| Failure::Unconfirmed)?;
    let mut done = false;
    for line in output.split(|c| *c == b'\n').filter(|l| !l.is_empty()) {
        let event: Value = serde_json::from_slice(line).map_err(|_| Failure::Unconfirmed)?;
        match event["type"].as_str() {
            Some("turn.completed") => done = true,
            Some("turn.failed" | "error") => return Err(Failure::Unconfirmed),
            _ => {}
        }
    }
    if done {
        Ok(())
    } else {
        Err(Failure::Unconfirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_fixture(data: Value) -> Result<Reading> {
        parse(
            &json!({"email":"member@example.invalid","planType":"plus"}),
            &json!({"userId":"user"}),
            &data,
            "0.180.0".into(),
            1000,
        )
    }

    #[test]
    fn two_codex_windows_use_durations_even_if_reversed() {
        let r = parse_fixture(json!({"ordinaryUsageAllowed":true,"rateLimitsByLimitId":{
            "unrelated":{"primary":{"usedPercent":100}},
            "codex":{"primary":{"usedPercent":10,"windowDurationMins":10080,"resetsAt":600000},
                     "secondary":{"usedPercent":84,"windowDurationMins":300,"resetsAt":14000}}
        }}))
        .unwrap();
        assert_eq!(r.sample.windows[0].period, Period::FiveHour);
        assert_eq!(r.sample.windows[0].used, 84);
        assert_eq!(r.sample.windows[1].period, Period::Weekly);
        assert_eq!(r.sample.available, Some(true));
        assert!(!r.account.contains("member"));
    }

    #[test]
    fn weekly_only_and_five_hour_only_do_not_invent_other_limits() {
        for (mins, expected) in [(10080, Period::Weekly), (300, Period::FiveHour)] {
            let r = parse_fixture(json!({"rateLimits":{"primary":{
                "usedPercent":0,"windowDurationMins":mins,"resetsAt":null},"secondary":null}}))
            .unwrap();
            assert_eq!(r.sample.windows.len(), 1);
            assert_eq!(r.sample.windows[0].period, expected);
            assert_eq!(r.sample.available, None);
        }
    }

    #[test]
    fn conflicting_or_unknown_codex_limits_fail_closed() {
        let w = json!({"usedPercent":4,"windowDurationMins":300,"resetsAt":15000});
        for extra in [
            json!({"rateLimitReachedType":"quota"}),
            json!({"spendControlReached":true}),
            json!({"secondary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":600000}}),
        ] {
            let mut data = json!({"ordinaryUsageAllowed":true,"rateLimits":{"primary":w}});
            data["rateLimits"]
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert_eq!(parse_fixture(data).unwrap().sample.available, Some(false));
        }
        for bad in [
            json!({"usedPercent":999,"windowDurationMins":300}),
            json!({"usedPercent":-1,"windowDurationMins":300}),
            json!({"usedPercent":50,"windowDurationMins":300,"resetsAt":999999999}),
            json!({"usedPercent":1,"windowDurationMins":1200}),
        ] {
            assert!(parse_fixture(json!({"rateLimits":{"primary":bad}})).is_err());
        }
        assert!(parse_fixture(json!({"rateLimits":{"primary":w,"secondary":w}})).is_err());
        assert!(parse_fixture(json!({"rateLimits":{"limitId":"review","primary":w}})).is_err());
        let r = parse_fixture(json!({"ordinaryUsageAllowed":true,"rateLimits":{
            "primary":w,"secondary":{"usedPercent":0,"windowDurationMins":600}}}))
        .unwrap();
        assert_eq!(r.sample.available, None);
    }
}
