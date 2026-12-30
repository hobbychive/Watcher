//! End-to-end child process tests. These only run locally generated CLI doubles.
//! No account, network, API key, or installed provider CLI is involved.
use super::*;
use crate::model::{account_key, Period};
use crate::private_run::PrivateRun;
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::TempDir;

const CODEX: &str = r#"#!/bin/sh
set -eu
case "$1" in
--version) echo 'codex-cli 0.180.0';;
app-server)
    test "$2" = --stdio
    test "$3" = --forced-login-method
    test "$4" = chatgpt
    if test -n "$(printenv CODEX_SQLITE_HOME || true)"; then
        test "$5" = --log-dir
        echo 'log' > "$6/side-effect.log"
    fi
    IFS= read -r a
    echo "$a" | grep -q '"method":"initialize"'
    echo '{"id":1,"result":{}}'
    IFS= read -r ack
    echo "$ack" | grep -q '"method":"initialized"'
    IFS= read -r a
    echo "$a" | grep -q '"method":"account/read"'
    echo '{"method":"event","params":{"ignored":true}}'
    echo '{"id":2,"result":{"userId":"U1","account":{"type":"chatgpt","email":"user@example.invalid","planType":"plus"}}}'
    IFS= read -r a
    echo "$a" | grep -q '"method":"account/rateLimits/read"'
    echo '{"id":3,"result":{"accountId":"A1","ordinaryUsageAllowed":true,"rateLimits":{"primary":{"usedPercent":0,"windowDurationMins":300,"resetsAt":null},"secondary":{"usedPercent":0,"windowDurationMins":10080,"resetsAt":null}}}}'
    ;;
exec)
    case "$*" in *resume*|*SECRET*|*--trust*) exit 20;; esac
    for f in --ephemeral --ignore-user-config 'sandbox read-only' 'web-search disabled' --no-subagents --no-read-memories 'history.persistence="none"' 'forced_login_method="chatgpt"' 'disable shell_tool' 'disable image_generation' 'disable shell_snapshot' 'disable apps' 'disable plugins' --json; do
        case "$*" in *"$f"*) :;; *) exit 22;; esac
    done
    test "$(basename "$PWD")" = work
    test -d "$TMPDIR"
    test -d "$CODEX_SQLITE_HOME"
    cat > "$PWD/input"
    echo 'SECRET response' > "$TMPDIR/reply"
    echo 'new file' > "$CODEX_SQLITE_HOME/answer.db"
    echo '{"type":"thread.started","thread_id":"example"}'
    echo '{"type":"item.completed","item":{"text":"SECRET response"}}'
    echo '{"type":"turn.completed"}'
    ;;
*) exit 19;;
esac
"#;

const CLAUDE: &str = r#"#!/bin/sh
set -eu
test "$CLAUDE_CODE_SKIP_PROMPT_HISTORY" = 1
case "$1" in
--version) echo '2.1.358 (Claude Code)';;
auth)
    test "$2" = status
    test "$3" = --json
    echo '{"loggedIn":true,"authMethod":"claude.ai","orgId":"company","email":"user@example.invalid","subscriptionType":"team"}'
    ;;
--safe-mode)
    stty raw -echo
    printf '\033[2J\033[HTrust this folder?\r\n %s\r\n ❯ No, exit\r\n   Yes, I trust this folder\r\n' "$PWD"
    test "$(dd bs=1 count=3 2>/dev/null)" = "$(printf '\033[B')"
    printf '\033[2J\033[HTrust this folder?\r\n %s\r\n   No, exit\r\n ❯ Yes, I trust this folder\r\n' "$PWD"
    test "$(dd bs=1 count=1 2>/dev/null)" = "$(printf '\r')"
    printf '\033[2J\033[HClaude Code\r\nSafe mode: on\r\n❯ \r\n'
    test "$(dd bs=1 count=6 2>/dev/null)" = /usage
    printf '\033[2J\033[H❯ /usage   Show session cost, plan usage, and activity stats\r\n'
    test "$(dd bs=1 count=1 2>/dev/null)" = "$(printf '\r')"
    printf '\033[2J\033[HCurrent session\r\n0%% used\r\nCurrent week (all models)\r\n0%% used\r\n'
    exec sleep 6
    ;;
-p)
    case "$*" in *resume*|*continue*|*SECRET*) exit 20;; esac
    for f in --safe-mode --no-session-persistence --disable-slash-commands --no-chrome 'permission-mode dontAsk' 'output-format json'; do
        case "$*" in *"$f"*) :;; *) exit 22;; esac
    done
    while test "$1" != --tools; do shift; done
    test -z "$2"
    test "$(basename "$PWD")" = work
    cat > "$PWD/input"
    echo 'SECRET response' > "$TMPDIR/reply"
    echo 'transient' > "$CLAUDE_CODE_DEBUG_LOGS_DIR/debug.log"
    echo '{"type":"result","subtype":"success","is_error":false,"result":"SECRET response"}'
    ;;
*) exit 19;;
esac
"#;

struct Fixture {
    dir: TempDir,
    client: Client,
}
fn fixture(svc: Service, script: &str) -> Fixture {
    let dir = tempfile::Builder::new()
        .prefix("watcher 확인 ")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let executable = root.join(svc.id());
    let workspace = root.join("usage-workspace");
    fs::create_dir(&workspace).unwrap();
    fs::create_dir(root.join("deliveries")).unwrap();
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let client = Client::resolve(svc, executable.to_str().unwrap(), &workspace).unwrap();
    Fixture { dir, client }
}

fn codex_script() -> String {
    CODEX.to_owned()
}

fn owner(svc: Service) -> String {
    match svc {
        Service::Codex => account_key(svc, &["U1", "user@example.invalid", "A1"]),
        Service::Claude => account_key(svc, &["user@example.invalid", "company"]),
    }
}

#[tokio::test]
async fn codex_stdio_rpc_ignores_unrelated_events() {
    let f = fixture(Service::Codex, &codex_script());
    let r = f.client.read().await.unwrap();
    assert_eq!(r.account, owner(Service::Codex));
    assert_eq!(r.sample.version, "0.180.0");
    assert_eq!(r.sample.windows.len(), 2);
    assert_eq!(r.sample.windows[0].period, Period::FiveHour);
    assert_eq!(r.sample.windows[1].period, Period::Weekly);
}

#[tokio::test]
async fn claude_pty_requires_consent_and_empty_directory() {
    let f = fixture(Service::Claude, CLAUDE);
    assert!(matches!(f.client.read().await, Err(Failure::TrustRequired)));
    let r = f.client.connect_claude().await.unwrap();
    assert_eq!(r.account, owner(Service::Claude));
    assert_eq!(r.sample.version, "2.1.358");
    assert_eq!(r.sample.available, Some(true));
    let keep = f.client.cwd.join("existing");
    fs::write(&keep, "keep").unwrap();
    assert!(matches!(
        f.client.connect_claude().await,
        Err(Failure::ClaudeWorkspace)
    ));
    assert_eq!(fs::read_to_string(&keep).unwrap(), "keep");
}

#[tokio::test]
async fn both_senders_pass_text_only_as_stdin_and_isolate_all_outputs() {
    for (service, script) in [
        (Service::Codex, codex_script()),
        (Service::Claude, CLAUDE.to_owned()),
    ] {
        let f = fixture(service, &script);
        let prev = f.dir.path().join("reply");
        fs::write(&prev, "keep").unwrap();
        let area = PrivateRun::create(f.dir.path()).unwrap();
        let root = area.root();
        let message = "SECRET 문구 \"$(touch injected)\" &\n두 번째 줄";
        f.client
            .send(
                &owner(service),
                &[Period::FiveHour, Period::Weekly],
                message,
                &area,
                |_| true,
            )
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("work/input")).unwrap(),
            message
        );
        assert!(!root.join("work/injected").exists());
        assert!(root.join("tmp/reply").exists());
        area.cleanup().unwrap();
        assert!(!root.exists());
        assert_eq!(fs::read_to_string(prev).unwrap(), "keep");
    }
}

#[tokio::test]
async fn preflight_cancels_before_dispatch_when_account_or_rule_changes() {
    for (service, script) in [
        (Service::Codex, codex_script()),
        (Service::Claude, CLAUDE.to_owned()),
    ] {
        let f = fixture(service, &script);
        let area = PrivateRun::create(f.dir.path()).unwrap();
        for (id, enabled) in [("other".to_string(), true), (owner(service), false)] {
            let result = f
                .client
                .send(
                    &id,
                    &[Period::FiveHour, Period::Weekly],
                    "SECRET",
                    &area,
                    |_| enabled,
                )
                .await;
            if enabled {
                assert!(matches!(result, Err(Failure::AccountChanged)));
            } else {
                assert!(matches!(result, Err(Failure::Changed)));
            }
        }
        assert!(!area.root().join("work/input").exists());
        area.cleanup().unwrap();
    }
}

#[tokio::test]
async fn a_process_exit_code_alone_cannot_confirm_a_delivery() {
    for (service, script) in [
        (
            Service::Codex,
            codex_script().replace("turn.completed", "turn.failed"),
        ),
        (
            Service::Claude,
            CLAUDE.replace("\"is_error\":false", "\"is_error\":true"),
        ),
    ] {
        let f = fixture(service, &script);
        let area = PrivateRun::create(f.dir.path()).unwrap();
        let result = f
            .client
            .send(
                &owner(service),
                &[Period::FiveHour, Period::Weekly],
                "SECRET",
                &area,
                |_| true,
            )
            .await;
        assert!(matches!(result, Err(Failure::Unconfirmed)));
        let root = area.root();
        assert!(root.join("work/input").exists());
        area.cleanup().unwrap();
        assert!(!root.exists());
    }
}

#[tokio::test]
async fn api_key_auth_is_rejected_before_any_prompt() {
    let c = fixture(
        Service::Codex,
        &codex_script().replace("\"type\":\"chatgpt\"", "\"type\":\"apiKey\""),
    );
    let a = fixture(Service::Claude, &CLAUDE.replace("claude.ai", "api_key"));
    assert!(matches!(c.client.read().await, Err(Failure::Login)));
    assert!(matches!(a.client.read().await, Err(Failure::OtherLogin)));
}

#[tokio::test]
async fn process_and_output_sizes_are_bounded() {
    let f = fixture(Service::Codex, "#!/bin/sh\nexec sleep 8\n");
    assert!(matches!(
        f.client.output(&["--version"], None, 1).await,
        Err(Failure::Timeout)
    ));
    let big = fixture(
        Service::Codex,
        "#!/bin/sh\nexec dd if=/dev/zero bs=1024 count=2050\n",
    );
    assert!(matches!(
        big.client.output(&["--version"], None, 4).await,
        Err(Failure::Format)
    ));
}

#[tokio::test]
async fn preflight_requires_all_previously_observed_limits() {
    let script = CODEX.replace(
        r#","secondary":{"usedPercent":0,"windowDurationMins":10080,"resetsAt":null}"#,
        "",
    );
    let f = fixture(Service::Codex, &script);
    let area = PrivateRun::create(f.dir.path()).unwrap();
    let result = f
        .client
        .send(
            &owner(Service::Codex),
            &[Period::FiveHour, Period::Weekly],
            "SECRET",
            &area,
            |_| true,
        )
        .await;
    assert!(matches!(result, Err(Failure::Changed)));
    assert!(!area.root().join("work/input").exists());
    area.cleanup().unwrap();
}

#[tokio::test]
async fn resumed_host_confirms_fresh_limits_and_only_sends_once_across_restarts() {
    for delay in [1800, 20_321] {
        verify_codex_resume(delay, false).await;
    }
}

#[tokio::test]
async fn codex_resume_is_cancelled_when_the_last_read_shows_a_new_timer_at_zero() {
    verify_codex_resume(20_321, true).await;
}

async fn verify_codex_resume(delay: i64, started_elsewhere: bool) {
    use crate::{delivery::run_check, engine::Engine, model::*};
    use std::sync::Mutex;
    let mut script = codex_script().replace(
        "exec)\n",
        "exec)\n    echo attempt >> \"$(dirname \"$0\")/outgoing\"\n",
    );
    if started_elsewhere {
        let response = CODEX
            .lines()
            .find(|line| line.contains("ordinaryUsageAllowed"))
            .unwrap();
        let active = response.replacen("null", &(now() + 12_000).to_string(), 1);
        script = script.replace(response, &format!(
            "    if test -n \"$(printenv CODEX_SQLITE_HOME || true)\"; then\n{active}\n    else\n{response}\n    fi"
        ));
    }
    let f = fixture(Service::Codex, &script);
    let root = f.dir.path();
    let db = root.join("host.sqlite3");
    let at = now();
    let svc = Service::Codex;
    {
        let mut engine = Engine::open(&db).unwrap();
        let mut cfg = engine.data.settings.clone();
        // Even when OS wakes are restricted, a normal resume must run the
        // full quota and preflight path. No real power API is invoked here.
        cfg.wake_for_send = true;
        assert!(cfg.wake_only_on_ac);
        cfg.services.codex = Rule {
            auto_send: true,
            message: "Sample only".into(),
            record_success: true,
            executable: root.join("codex").to_string_lossy().into_owned(),
            ..Default::default()
        };
        engine.save(cfg, engine.revision).unwrap();
        let check = engine.begin(svc, false, false, at - delay - 1800).unwrap();
        let earlier = Reading {
            account: owner(svc),
            sample: Sample {
                checked_at: at - delay - 1800,
                version: "0.180.0".to_string(),
                plan: "plus".to_string(),
                windows: vec![Window {
                    period: Period::FiveHour,
                    used: 97,
                    resets_at: Some(at - delay),
                }],
                available: Some(true),
            },
        };
        assert!(engine
            .complete(&check, Ok(earlier))
            .unwrap()
            .delivery
            .is_none());
    }
    assert!(!root.join("outgoing").exists());
    for round in 0..2 {
        let engine = Mutex::new(Engine::open(&db).unwrap());
        let check = engine
            .lock()
            .unwrap()
            .begin(svc, false, false, now())
            .unwrap();
        run_check(&engine, root, &root.join("usage-workspace"), check)
            .await
            .unwrap();
        let engine = engine.lock().unwrap();
        if started_elsewhere {
            assert!(!root.join("outgoing").exists());
            let status = engine.status(svc);
            assert!(!status.pending && status.error.is_none());
            if round == 0 {
                let sample = status.sample.unwrap();
                assert!(sample.windows[0].resets_at.is_some());
                assert!(!sample.version.is_empty());
            }
            assert_eq!(fs::read_dir(root.join("deliveries")).unwrap().count(), 0);
            continue;
        }
        let events = engine.history().unwrap();
        assert_eq!(events.iter().filter(|a| a.kind == "sent").count(), 1);
        assert!(events
            .iter()
            .all(|a| !a.detail.contains("Sample only") && !a.detail.contains("SECRET")));
        assert_eq!(
            fs::read_to_string(root.join("outgoing")).unwrap(),
            "attempt\n"
        );
        assert_eq!(fs::read_dir(root.join("deliveries")).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn claude_idle_after_a_timed_zero_dispatches_once_through_the_official_cli_flow() {
    for delay in [300, 20_321] {
        verify_claude_resume(delay).await;
    }
}

async fn verify_claude_resume(delay: i64) {
    use crate::{delivery::run_check, engine::Engine, model::*};
    use std::sync::Mutex;
    // A previously trusted workspace opens straight to the safe-mode prompt.
    let start = CLAUDE.find("    printf '\\033[2J\\033[HTrust").unwrap();
    let end = CLAUDE
        .find("    printf '\\033[2J\\033[HClaude Code")
        .unwrap();
    let mut script = CLAUDE.replace(
        "-p)\n",
        "-p)\n    echo attempt >> \"$(dirname \"$0\")/outgoing\"\n",
    );
    script.replace_range(start..end, "");
    let svc = Service::Claude;
    let f = fixture(svc, &script);
    let root = f.dir.path();
    let db = root.join("host.sqlite3");
    let at = now();
    {
        let mut e = Engine::open(&db).unwrap();
        let mut cfg = e.data.settings.clone();
        cfg.services.claude = Rule {
            auto_send: true,
            weekly: false,
            message: "Temporary request".into(),
            executable: root.join("claude").to_string_lossy().into_owned(),
            ..Default::default()
        };
        e.save(cfg, e.revision).unwrap();
        e.data.trackers.claude.account = Some(owner(svc));
        let reset = at - delay;
        e.data.trackers.claude.note_claude_send(reset - 17_700);
        let check = e.begin(svc, false, false, reset - 600).unwrap();
        let active = Reading {
            account: owner(svc),
            sample: Sample {
                checked_at: reset - 600,
                version: "2.1.358".into(),
                plan: "team".into(),
                windows: vec![
                    Window {
                        period: Period::FiveHour,
                        used: 0,
                        resets_at: Some(reset),
                    },
                    Window {
                        period: Period::Weekly,
                        used: 15,
                        resets_at: Some(at + 200_000),
                    },
                ],
                available: Some(true),
            },
        };
        assert!(e.complete(&check, Ok(active)).unwrap().delivery.is_none());
    }
    for _ in 0..2 {
        let engine = Mutex::new(Engine::open(&db).unwrap());
        let check = engine
            .lock()
            .unwrap()
            .begin(svc, false, false, now())
            .unwrap();
        run_check(&engine, root, &root.join("usage-workspace"), check)
            .await
            .unwrap();
        let e = engine.lock().unwrap();
        assert!(e.status(svc).error.is_none());
        assert!(!e.status(svc).pending);
        assert_eq!(
            fs::read_to_string(root.join("outgoing")).unwrap(),
            "attempt\n"
        );
        assert_eq!(fs::read_dir(root.join("deliveries")).unwrap().count(), 0);
        let entries = e.history().unwrap();
        assert_eq!(entries.iter().filter(|a| a.kind == "reset").count(), 1);
        assert!(entries.iter().all(|a| a.kind != "sent"
            && !a.detail.contains("Temporary request")
            && !a.detail.contains("SECRET")));
    }
}

#[cfg(feature = "desktop")]
mod connection;

#[tokio::test]
async fn resume_handles_network_and_auth_before_stdin_but_never_replays_an_uncertain_turn() {
    use crate::{delivery::run_check, engine::Engine, model::*};
    use std::sync::Mutex;
    for mode in ["network", "expired", "uncertain"] {
        let err = if mode == "expired" { 401 } else { 503 };
        let mut script = CODEX.replace(
            "exec)\n",
            "exec)\n    echo attempt >> \"$(dirname \"$0\")/outgoing\"\n",
        );
        if mode == "uncertain" {
            script = script.replace("turn.completed", "turn.failed");
        } else {
            // Simulate failure on the *second* read, after the reset was observed.
            script=script.replace("    echo '{\"id\":3,\"result\":",&format!(r#"    if test -n "$(printenv CODEX_SQLITE_HOME || true)" && test ! -e "$(dirname "$0")/once"; then
        touch "$(dirname "$0")/once"
        echo '{{"id":3,"error":{{"code":{err},"message":"SECRET auth failure"}}}}'
        exit 0
    fi
    echo '{{"id":3,"result":"#));
        }
        let f = fixture(Service::Codex, &script);
        let root = f.dir.path();
        let db = root.join("recover.sqlite3");
        let svc = Service::Codex;
        let at = now();
        {
            let mut e = Engine::open(&db).unwrap();
            let mut cfg = e.data.settings.clone();
            cfg.wake_for_send = true;
            cfg.services.codex = Rule {
                auto_send: true,
                forget_after_send: true,
                message: "Private".into(),
                record_success: true,
                executable: root.join("codex").to_string_lossy().into_owned(),
                ..Default::default()
            };
            e.save(cfg, 0).unwrap();
            let c = e.begin(svc, true, false, at - 120).unwrap();
            e.complete(
                &c,
                Ok(Reading {
                    account: owner(svc),
                    sample: Sample {
                        checked_at: at - 120,
                        version: "0.180.0".into(),
                        plan: "plus".into(),
                        windows: vec![Window {
                            period: Period::FiveHour,
                            used: 77,
                            resets_at: Some(at - 3),
                        }],
                        available: Some(true),
                    },
                }),
            )
            .unwrap();
        }
        for attempt in 0..3 {
            let engine = Mutex::new(Engine::open(&db).unwrap());
            let c = engine
                .lock()
                .unwrap()
                .begin(svc, true, false, now())
                .unwrap();
            run_check(&engine, root, &f.client.cwd, c).await.unwrap();
            let e = engine.lock().unwrap();
            let s = e.status(svc);
            let entries = e.history().unwrap();
            let rule = &e.data.settings.services.codex;
            let before = attempt == 0 && mode != "uncertain";
            assert_eq!(s.pending, before);
            assert_eq!(rule.auto_send, before);
            if before {
                assert!(!root.join("outgoing").exists());
                assert_eq!(
                    s.connection,
                    if mode == "expired" {
                        Some(ConnectionIssue::Login)
                    } else {
                        None
                    }
                );
                assert_eq!(rule.message, "Private");
            } else {
                assert_eq!(
                    fs::read_to_string(root.join("outgoing")).unwrap(),
                    "attempt\n"
                );
                assert_eq!(
                    rule.message,
                    if mode == "uncertain" { "Private" } else { "" }
                );
            }
            assert_eq!(
                entries.iter().filter(|a| a.kind == "sent").count(),
                usize::from(!before && mode != "uncertain")
            );
            assert!(entries
                .iter()
                .all(|a| !a.detail.contains("SECRET") && !a.detail.contains("Private")));
            assert_eq!(fs::read_dir(root.join("deliveries")).unwrap().count(), 0);
        }
    }
}
