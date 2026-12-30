//! Official-login protocol doubles. The browser callback never opens a URL.
use super::*;
use tokio::sync::watch;

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "explicit opt-in: requires an existing Claude subscription login and a process without USER"]
async fn macos_existing_claude_login_survives_missing_user() {
    assert!(std::env::var_os("USER").is_none_or(|v| v.is_empty()));
    let bin = std::env::var("WATCHER_TEST_CLAUDE").expect("set the absolute path to Claude Code");
    let dir = tempfile::tempdir().unwrap();
    let client = Client::resolve(Service::Claude, &bin, dir.path()).unwrap();
    // Check only authentication. Never log the response, start a login or issue a prompt.
    let out = client
        .output(&["auth", "status", "--json"], None, 10)
        .await
        .unwrap();
    let state = serde_json::from_slice(&out).expect("expected an auth status object");
    assert!(
        claude::subscription(&state),
        "subscription was not recognized"
    );
}

const CODEX_LOGIN: &str = r#"#!/bin/sh
set -eu
test "$*" = "app-server --stdio"
IFS= read -r x
echo "$x" | grep -q '"method":"initialize"'
echo '{"id":1,"result":{}}'
IFS= read -r x
echo "$x" | grep -q '"method":"initialized"'
IFS= read -r x
echo "$x" | grep -q '"method":"account/read"'
echo "$x" | grep -q '"refreshToken":false'
echo '{"id":2,"result":{"account":null}}'
IFS= read -r x || exit 0
echo "$x" | grep -q '"method":"account/login/start"'
echo "$x" | grep -q '"type":"chatgpt"'
touch ../login-started
echo '{"id":3,"result":{"type":"chatgpt","loginId":"right","authUrl":"https://auth.openai.com/oauth/authorize?state=SECRET&redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback"}}'
echo '{"method":"account/login/completed","params":{"loginId":"unrelated","success":true}}'
# finish
IFS= read -r x || exit 0
echo "$x" | grep -q '"method":"account/login/cancel"'
echo "$x" | grep -q '"loginId":"right"'
touch ../cancelled
echo '{"id":4,"result":{"status":"canceled"}}'
"#;

const CLAUDE_LOGIN: &str = r#"#!/bin/sh
set -eu
case "$*" in
 "auth status --json")
    if test -f ../login-started; then
        echo '{"loggedIn":true,"authMethod":"claude.ai"}'
        exit 0
    fi
    echo '{"loggedIn":false}'; exit 1;;
 "auth login --claudeai")
    test -z "$(printenv BROWSER || true)"
    echo 'SECRET provider response'
    echo 'SECRET login URL' >&2
    touch ../login-started
    exit 0;;
 *) touch ../unexpected; exit 44;;
esac
"#;

#[tokio::test]
async fn codex_uses_only_the_matching_completion_and_redacts_denial() {
    for success in [true, false] {
        let completion = format!(
            r#"echo '{{"method":"account/login/completed","params":{{"loginId":"right","success":{success},"error":"SECRET"}}}}'"#
        );
        let f = fixture(
            Service::Codex,
            &CODEX_LOGIN.replace("# finish", &completion),
        );
        let (_tx, mut rx) = watch::channel(false);
        let mut called = false;
        let result = f
            .client
            .sign_in(false, &mut rx, |u| {
                called = true;
                u.host_str() == Some("auth.openai.com")
            })
            .await;
        assert!(called && f.dir.path().join("login-started").is_file());
        assert!(!f.dir.path().join("cancelled").exists());
        if success {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(Failure::Approval)));
            assert!(!result.unwrap_err().to_string().contains("SECRET"));
        }
    }
}

#[tokio::test]
async fn codex_cancels_a_rejected_url_a_browser_failure_or_user_cancellation() {
    for mode in ["origin", "browser", "cancel"] {
        let script = if mode == "origin" {
            CODEX_LOGIN.replace("auth.openai.com", "invalid.example")
        } else {
            CODEX_LOGIN.to_owned()
        };
        let f = fixture(Service::Codex, &script);
        let (tx, mut rx) = watch::channel(false);
        let outcome = f
            .client
            .sign_in(false, &mut rx, |_| {
                assert_ne!(mode, "origin");
                if mode == "cancel" {
                    tx.send(true).unwrap();
                    true
                } else {
                    false
                }
            })
            .await;
        if mode == "cancel" {
            assert!(matches!(outcome, Err(Failure::Cancelled)));
        } else {
            assert!(matches!(outcome, Err(Failure::Browser)));
        }
        assert!(f.dir.path().join("cancelled").is_file());
    }
}

#[tokio::test]
async fn claude_launches_its_own_flow_only_on_request_and_never_sends_a_prompt() {
    let f = fixture(Service::Claude, CLAUDE_LOGIN);
    let (stop, mut rx) = watch::channel(false);
    f.client
        .sign_in(false, &mut rx, |_| {
            panic!("Claude Code handles its own browser")
        })
        .await
        .unwrap();
    assert!(f.dir.path().join("login-started").is_file());
    assert!(!f.dir.path().join("unexpected").exists());
    let f = fixture(
        Service::Claude,
        &CLAUDE_LOGIN.replace("    exit 0;;", "    exec sleep 12;;"),
    );
    let cancel = async {
        for _ in 0..100 {
            if f.dir.path().join("login-started").exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stop.send(true).unwrap();
    };
    let (res, ()) = tokio::join!(f.client.sign_in(false, &mut rx, |_| unreachable!()), cancel);
    assert!(matches!(res, Err(Failure::Cancelled)));
    assert!(!f.dir.path().join("unexpected").exists());
}

#[tokio::test]
async fn claude_rechecks_delayed_login_without_restarting_the_browser() {
    for persisted in [true, false] {
        let script = CLAUDE_LOGIN
            .replace("touch ../login-started", "echo start >> ../login-started")
            .replace("if test -f ../login-started; then", if persisted {
                "if test -f ../login-started && test ! -f ../pending; then touch ../pending; echo '{\"loggedIn\":false}'; exit 1; fi\n    if test -f ../pending; then"
            } else { "if false; then" });
        let f = fixture(Service::Claude, &script);
        let (_stop, mut rx) = watch::channel(false);
        let result = f.client.sign_in(false, &mut rx, |_| unreachable!()).await;
        if persisted {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(Failure::ClaudeNotSaved)));
        }
        assert_eq!(
            fs::read_to_string(f.dir.path().join("login-started")).unwrap(),
            "start\n"
        );
        assert!(!f.dir.path().join("unexpected").exists());
    }
}

#[tokio::test]
async fn existing_subscriptions_are_reused_and_other_auth_is_never_overwritten() {
    for (svc, script, other) in [
        (
            Service::Codex,
            CODEX_LOGIN.replace(r#""account":null"#, r#""account":{"type":"chatgpt"}"#),
            false,
        ),
        (
            Service::Codex,
            CODEX_LOGIN.replace(r#""account":null"#, r#""account":{"type":"apiKey"}"#),
            true,
        ),
        (Service::Claude, CLAUDE.to_owned(), false),
        (
            Service::Claude,
            CLAUDE.replace("claude.ai", "api_key"),
            true,
        ),
        (
            Service::Claude,
            CLAUDE.replace(
                r#""loggedIn":true"#,
                r#""loggedIn":true,"apiKeySource":"apiKeyHelper""#,
            ),
            true,
        ),
    ] {
        let f = fixture(svc, &script);
        let (_tx, mut rx) = watch::channel(false);
        let result = f
            .client
            .sign_in(other, &mut rx, |_| panic!("no browser expected"))
            .await;
        if other {
            assert!(matches!(result, Err(Failure::OtherLogin)));
        } else {
            result.unwrap();
        }
        assert!(!f.dir.path().join("login-started").exists());
    }
}

#[tokio::test]
async fn an_unauthorized_limit_read_does_not_start_a_background_login() {
    let script=CODEX.replace(
        "    echo '{\"id\":3,\"result\":",
        "    echo '{\"id\":3,\"error\":{\"code\":401,\"message\":\"SECRET user@example.invalid\"}}'\n    exit 0\n    echo '{\"id\":3,\"result\":"
    ).replace("case \"$1\" in","echo \"$1\" >> ../methods\ncase \"$1\" in");
    let f = fixture(Service::Codex, &script);
    let outcome = f.client.read().await;
    assert!(matches!(outcome, Err(Failure::Login)));
    assert!(!outcome.err().unwrap().to_string().contains("SECRET"));
    assert_eq!(
        fs::read_to_string(f.dir.path().join("methods")).unwrap(),
        "--version\napp-server\n"
    );
}

#[tokio::test]
async fn a_signed_out_api_credential_is_not_replaced_with_a_subscription_login() {
    for field in [
        r#""authMethod":"api_key""#,
        r#""apiKeySource":"apiKeyHelper""#,
        r#""apiProvider":"bedrock""#,
    ] {
        let script = CLAUDE_LOGIN.replace(
            r#""loggedIn":false"#,
            &format!(r#""loggedIn":false,{field}"#),
        );
        let f = fixture(Service::Claude, &script);
        let (_tx, mut rx) = watch::channel(false);
        let result = f.client.sign_in(false, &mut rx, |_| unreachable!()).await;
        assert!(matches!(result, Err(Failure::OtherLogin)));
        assert!(!f.dir.path().join("login-started").exists());
    }
}

#[tokio::test]
async fn a_locked_credential_store_is_not_a_request_to_start_another_login() {
    for replacement in ["exit 1", "echo 'not json'; exit 2", "echo '{}'; exit 0"] {
        let program = CLAUDE_LOGIN.replace(r#"echo '{"loggedIn":false}'; exit 1"#, replacement);
        let f = fixture(Service::Claude, &program);
        let (_tx, mut rx) = watch::channel(false);
        let result = f.client.sign_in(true, &mut rx, |_| unreachable!()).await;
        assert!(matches!(result, Err(Failure::ClaudeAuth)));
        assert!(!f.dir.path().join("login-started").exists());
    }
}

#[tokio::test]
async fn renewed_codex_credentials_are_probed_before_a_reauth_request() {
    for mode in ["expired", "recovered", "offline"] {
        let answer = match mode {
            "expired" => r#"{"id":5,"error":{"code":401}}"#,
            "recovered" => r#"{"id":5,"result":{"ordinaryUsageAllowed":true}}"#,
            _ => r#"{"id":5,"error":{"code":503}}"#,
        };
        let script=CODEX_LOGIN.replace(r#""account":null"#,r#""account":{"type":"chatgpt"}"#)
            .replace("IFS= read -r x || exit 0\necho \"$x\" | grep -q '\"method\":\"account/login/start\"'",
            &format!(r#"IFS= read -r x
echo "$x" | grep -q '"method":"account/rateLimits/read"'
echo '{answer}'
IFS= read -r x || exit 0
echo "$x" | grep -q '"method":"account/login/start"'"#))
            .replace("# finish",r#"echo '{"method":"account/login/completed","params":{"loginId":"right","success":true}}'"#);
        let f = fixture(Service::Codex, &script);
        let (_tx, mut rx) = watch::channel(false);
        let mut called = false;
        let result = f
            .client
            .sign_in(true, &mut rx, |_| {
                called = true;
                true
            })
            .await;
        assert_eq!(mode == "expired", called);
        assert_eq!(f.dir.path().join("login-started").exists(), called);
        if mode == "offline" {
            assert!(matches!(result, Err(Failure::Unavailable)));
        } else {
            result.unwrap();
        }
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires an official Codex binary in WATCHER_TEST_CODEX and a loopback socket"]
async fn official_codex_empty_profile_stops_before_browser_approval() {
    use std::os::unix::fs::symlink;
    let exe = std::path::PathBuf::from(
        std::env::var_os("WATCHER_TEST_CODEX")
            .expect("set WATCHER_TEST_CODEX to a verified native CLI"),
    );
    assert!(exe.is_absolute() && exe.is_file());
    let f = fixture(
        Service::Codex,
        r#"#!/bin/sh
set -eu
case "$*" in
    --version|"app-server --stdio"|"app-server --stdio --forced-login-method chatgpt") ;;
    *) exit 41;;
esac
exec /usr/bin/env -i HOME="$PWD" CODEX_HOME="$PWD" PATH=/usr/bin:/bin BROWSER=/usr/bin/false DISABLE_TELEMETRY=1 "$PWD/../official/codex" "$@"
"#,
    );
    let official = f.dir.path().join("official");
    fs::create_dir(&official).unwrap();
    symlink(exe, official.join("codex")).unwrap();
    fs::write(
        f.client.cwd.join("config.toml"),
        "cli_auth_credentials_store = \"file\"\n",
    )
    .unwrap();
    assert!(matches!(f.client.read().await, Err(Failure::Login)));
    let (_stop, mut rx) = watch::channel(false);
    let mut reached = false;
    let outcome = f
        .client
        .sign_in(false, &mut rx, |_| {
            reached = true;
            false
        })
        .await;
    assert!(
        reached,
        "Provider handoff stopped in native code with {outcome:?}"
    );
    assert!(matches!(outcome, Err(Failure::Browser)));
    assert!(!f.client.cwd.join("auth.json").exists());
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires explicit read-only access to the current Claude subscription"]
async fn macos_first_launch_recognizes_existing_login_and_waits_for_trust() {
    let bin = std::env::var("WATCHER_TEST_CLAUDE").expect("set the absolute path to Claude Code");
    let root = tempfile::tempdir().unwrap();
    let dir = root
        .path()
        .join("Library/Application Support/Watcher/usage-workspace");
    fs::create_dir_all(&dir).unwrap();
    let client = Client::resolve(Service::Claude, &bin, &dir).unwrap();
    // Never opt in to folder trust during a test, even for a temporary directory.
    assert!(matches!(client.read().await, Err(Failure::TrustRequired)));
    assert!(dir.read_dir().unwrap().next().is_none());
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires explicit read-only access to Claude Code and an existing trusted Watcher workspace"]
async fn macos_official_claude_reads_trusted_usage_without_login_or_a_prompt() {
    let bin = std::env::var("WATCHER_TEST_CLAUDE").expect("set the absolute path to Claude Code");
    let dir = PathBuf::from(
        std::env::var_os("WATCHER_TEST_CLAUDE_WORKSPACE").expect("set the authorized workspace"),
    );
    assert!(dir.is_absolute());
    claude::empty_workspace(&dir).unwrap();
    let client = Client::resolve(Service::Claude, &bin, &dir).unwrap();
    let reading = client.read().await.expect("read-only usage screen");
    assert!(!reading.sample.windows.is_empty());
    assert!(!reading.account.is_empty());
}

#[tokio::test]
async fn subscribed_claude_waits_for_first_run_and_keeps_missing_identity_distinct() {
    for (message, issue) in [
        ("Welcome to Claude Code v2.1.358\\r\\nChoose the text style that looks best with your terminal", "setup"),
        ("OAuth token has expired. Please run /login", "expired"),
    ] {
        let script = CLAUDE.replace("    stty raw -echo", &format!(
            "    stty raw -echo\n    printf '{message}\\r\\n'\n    dd bs=1 count=1 > ../unexpected-input 2>/dev/null\n    exit 64"
        ));
        let f = fixture(Service::Claude,&script);
        let result = f.client.read().await;
        match issue {
            "setup" => assert!(matches!(result,Err(Failure::Interactive))),
            _ => assert!(matches!(result,Err(Failure::ClaudeExpired))),
        }
        assert!(!f.dir.path().join("login-started").exists());
        assert!(fs::metadata(f.dir.path().join("unexpected-input")).map_or(true, |m| m.len()==0));
    }
    let script = CLAUDE.replace(r#""email":"user@example.invalid""#, r#""email":null"#);
    let f = fixture(Service::Claude, &script);
    assert!(matches!(f.client.read().await, Err(Failure::ClaudeProfile)));
    assert!(!f.dir.path().join("login-started").exists());
}

#[tokio::test]
async fn a_missing_plan_label_allows_reading_but_never_a_send() {
    let script = CLAUDE.replace(r#""subscriptionType":"team""#, r#""subscriptionType":null"#);
    let f = fixture(Service::Claude, &script);
    let r = f.client.connect_claude().await.unwrap();
    assert_eq!(r.sample.windows.len(), 2);
    assert!(r.sample.available.is_none());
    let area = PrivateRun::create(f.dir.path()).unwrap();
    assert!(matches!(
        f.client
            .send(&r.account, &[Period::FiveHour], "test", &area, |_| panic!(
                "no dispatch without a verified plan"
            ))
            .await,
        Err(Failure::ClaudeProfile)
    ));
    assert!(!area.root().join("work/input").exists());
    area.cleanup().unwrap();
}

#[tokio::test]
async fn first_claude_connection_recovers_in_order_without_reauth_or_a_model_turn() {
    use crate::{
        engine::Engine,
        model::{now, ClaudeIssue, ConnectionIssue},
    };
    let script = CLAUDE
        .replace(
            "auth)\n",
            r#"auth)
    if test "$2" != status; then touch ../unexpected; exit 64; fi
    if test ! -f ../signed-in; then echo '{"loggedIn":false,"authMethod":"none"}'; exit 1; fi
"#,
        )
        .replace(
            "    stty raw -echo",
            r#"    stty raw -echo
    if test ! -f ../configured; then
        printf 'Welcome to Claude Code v2.1.358\r\nChoose the text style\r\n'
        exec sleep 4
    fi"#,
        )
        .replace("-p)\n", "-p)\n    touch ../unexpected; exit 64\n");
    let f = fixture(Service::Claude, &script);
    let svc = Service::Claude;
    let mut engine = Engine::open(&f.dir.path().join("first.sqlite3")).unwrap();
    for issue in [
        ClaudeIssue::SignedOut,
        ClaudeIssue::Setup,
        ClaudeIssue::Trust,
    ] {
        let check = engine.begin(svc, true, false, now()).unwrap();
        assert!(engine
            .complete(&check, f.client.read().await)
            .unwrap()
            .delivery
            .is_none());
        engine.release(svc, None);
        let status = engine.status(svc);
        assert_eq!(status.claude_issue, Some(issue));
        assert!(!engine.data.settings.services.claude.auto_send);
        assert!(engine.status(Service::Codex).claude_issue.is_none());
        match issue {
            ClaudeIssue::SignedOut => {
                fs::write(f.dir.path().join("signed-in"), b"").unwrap();
                let (_tx, mut rx) = watch::channel(false);
                f.client
                    .sign_in(false, &mut rx, |_| unreachable!())
                    .await
                    .unwrap();
            }
            ClaudeIssue::Setup => {
                assert_eq!(status.connection, Some(ConnectionIssue::Setup));
                assert!(engine.begin(svc, true, true, now()).is_none());
                fs::write(f.dir.path().join("configured"), b"").unwrap();
            }
            ClaudeIssue::Trust => {
                assert!(status.needs_trust);
                assert!(engine.begin(svc, false, false, now() + 3600).is_none());
            }
            _ => unreachable!(),
        }
    }
    let check = engine.begin(svc, true, true, now()).unwrap();
    assert!(engine
        .complete(&check, f.client.connect_claude().await)
        .unwrap()
        .delivery
        .is_none());
    engine.release(svc, None);
    let status = engine.status(svc);
    assert!(status.error.is_none() && status.connection.is_none() && !status.needs_trust);
    assert!(status.claude_issue.is_none());
    assert_eq!(status.sample.unwrap().windows.len(), 2);
    assert!(!f.dir.path().join("unexpected").exists());
    let history = serde_json::to_string(&engine.history().unwrap()).unwrap();
    assert!(!history.contains("user@example.invalid") && !history.contains("company"));
}
