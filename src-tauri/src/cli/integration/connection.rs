//! Official-login protocol doubles. The browser callback never opens a URL.
use super::*;
use tokio::sync::watch;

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
 "auth status --json") echo '{"loggedIn":false}'; exit 1;;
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
async fn a_locked_credential_store_is_not_a_request_to_start_another_login() {
    for replacement in ["exit 1", "echo 'not json'; exit 2", "echo '{}'; exit 0"] {
        let program = CLAUDE_LOGIN.replace(r#"echo '{"loggedIn":false}'; exit 1"#, replacement);
        let f = fixture(Service::Claude, &program);
        let (_tx, mut rx) = watch::channel(false);
        let result = f.client.sign_in(true, &mut rx, |_| unreachable!()).await;
        assert!(matches!(
            result,
            Err(Failure::Unavailable | Failure::Format)
        ));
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
