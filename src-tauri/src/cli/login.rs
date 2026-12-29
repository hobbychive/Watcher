//! Only a user-initiated desktop command can get here. The official tools
//! own OAuth, their callback listeners, token refresh and credential storage.
use super::{codex::Rpc, terminate, Client, Failure, Result};
use crate::model::Service;
use serde_json::{json, Value};
use std::{
    process::Stdio,
    time::{Duration, Instant, SystemTime},
};
use tokio::{sync::watch, time::timeout};
use url::Url;

pub(crate) type Cancel = watch::Receiver<bool>;
pub(crate) async fn cancelled(rx: &mut Cancel) {
    let _ = rx.wait_for(|v| *v).await;
}

// A Mac can suspend the monotonic clock while the browser is open.
async fn expired() {
    let clock = Instant::now();
    let wall = SystemTime::now();
    let limit = Duration::from_secs(300);
    while clock.elapsed() < limit && wall.elapsed().is_ok_and(|d| d < limit) {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

fn openai_url(value: &str) -> Result<Url> {
    if value.len() > 12_288 || value.contains(['\r', '\n', '\0', '\\']) {
        return Err(Failure::Browser);
    }
    let u = Url::parse(value).map_err(|_| Failure::Browser)?;
    if u.scheme() != "https"
        || !matches!(u.host_str(), Some("auth.openai.com" | "chatgpt.com"))
        || !matches!(u.path(), "/oauth/authorize" | "/auth/authorize")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.fragment().is_some()
        || u.query_pairs().any(|(key, _)| {
            matches!(
                key.as_ref(),
                "access_token" | "refresh_token" | "client_secret" | "id_token" | "code"
            )
        })
    {
        return Err(Failure::Browser);
    }
    // Only the official local app-server may receive a callback.
    {
        let mut redirects = u.query_pairs().filter(|(key, _)| key == "redirect_uri");
        let (_, addr) = redirects.next().ok_or(Failure::Browser)?;
        let cb = Url::parse(&addr).map_err(|_| Failure::Browser)?;
        if redirects.next().is_some()
            || cb.scheme() != "http"
            || !matches!(cb.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
            || cb.port().is_none_or(|port| port < 1024)
            || cb.path() != "/auth/callback"
            || cb.fragment().is_some()
            || cb.query().is_some()
            || !cb.username().is_empty()
            || cb.password().is_some()
        {
            return Err(Failure::Browser);
        }
    }
    Ok(u)
}

async fn codex(
    client: &Client,
    reauth: bool,
    cancel: &mut Cancel,
    open: impl FnOnce(&Url) -> bool,
) -> Result<()> {
    // Inspect the existing auth mode before requesting managed auth. Do not
    // sign out or overwrite a different credential source (including API keys).
    let mut child = client
        .command(&["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| Failure::Start)?;
    let mut rpc = Rpc::attach(&mut child)?;
    let mut pending = None;
    let mut stop = cancel.clone();
    let flow = async {
        rpc.initialize().await?;
        let account = rpc
            .request(2, "account/read", json!({"refreshToken":false}))
            .await?;
        match account.get("account") {
            Some(Value::Null) => {}
            Some(a) if a["type"] == "chatgpt" => {
                if !reauth {
                    return Ok(());
                }
                // A user may have signed back in outside Watcher while its
                // dashboard was displaying an old authentication error.
                match rpc
                    .request(
                        5,
                        "account/rateLimits/read",
                        json!({"excludeResetCreditDetails":true}),
                    )
                    .await
                {
                    Ok(_) => return Ok(()),
                    Err(Failure::Login) => {}
                    Err(e) => return Err(e),
                }
            }
            Some(_) => return Err(Failure::OtherLogin),
            None => return Err(Failure::Format),
        }
        let result = rpc
            .request(3, "account/login/start", json!({"type":"chatgpt"}))
            .await?;
        if result["type"] != "chatgpt" {
            return Err(Failure::Approval);
        }
        let id = result["loginId"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or(Failure::Approval)?;
        pending = Some(id.to_owned());
        let url = openai_url(result["authUrl"].as_str().ok_or(Failure::Browser)?)?;
        if *cancel.borrow() {
            return Err(Failure::Cancelled);
        }
        if !open(&url) {
            return Err(Failure::Browser);
        }
        loop {
            let msg = rpc.next().await?;
            if msg["method"] != "account/login/completed" || msg["params"]["loginId"] != id {
                continue;
            }
            pending = None;
            return if msg["params"]["success"] == true {
                Ok(())
            } else {
                Err(Failure::Approval)
            };
        }
    };
    let outcome = tokio::select! {
        biased;
        _=cancelled(&mut stop)=>Err(Failure::Cancelled),
        _=expired()=>Err(Failure::Approval),
        r=flow=>r,
    };
    if let Some(id) = pending {
        let _ = timeout(
            Duration::from_secs(2),
            rpc.request(4, "account/login/cancel", json!({"loginId":id})),
        )
        .await;
    }
    drop(rpc);
    if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        terminate(&mut child).await
    }
    outcome
}

async fn claude(client: &Client, reauth: bool, cancel: &mut Cancel) -> Result<()> {
    match super::claude::auth_status(client).await {
        // A previous signed-out result can be stale after a terminal login.
        Ok(_) if !reauth => return Ok(()),
        Ok(_) | Err(Failure::Login) => {}
        Err(error) => return Err(error),
    }
    if *cancel.borrow() {
        return Err(Failure::Cancelled);
    }
    // Anthropic opens the browser itself. Do not capture the URL, an
    // authorization code, CLI output, or any token in Watcher.
    let mut child = client
        .command(&["auth", "login", "--claudeai"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("BROWSER")
        .spawn()
        .map_err(|_| Failure::Start)?;
    let outcome = tokio::select! {
        biased;
        _=cancelled(cancel)=>Err(Failure::Cancelled),
        _=expired()=>Err(Failure::Approval),
        exit=child.wait()=> {
            if !exit.is_ok_and(|s| s.success()) {
                return Err(Failure::Approval);
            }
            return confirm_claude_sign_in(client, cancel).await;
        }
    };
    terminate(&mut child).await;
    outcome
}

// Successful browser approval can precede a readable credential store.
// Retry only status, never the login command or a provider request.
async fn confirm_claude_sign_in(client: &Client, cancel: &mut Cancel) -> Result<()> {
    for delay in [0, 350, 1000] {
        let check = async {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            super::claude::auth_status(client).await
        };
        let result = tokio::select! {
            biased;
            _ = cancelled(cancel) => return Err(Failure::Cancelled),
            result = check => result,
        };
        match result {
            Ok(_) => return Ok(()),
            Err(Failure::Login) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(Failure::ClaudeNotSaved)
}

impl Client {
    pub(crate) async fn sign_in(
        &self,
        reauth: bool,
        cancel: &mut Cancel,
        open: impl FnOnce(&Url) -> bool,
    ) -> Result<()> {
        if *cancel.borrow() {
            return Err(Failure::Cancelled);
        }
        match self.service {
            Service::Codex => codex(self, reauth, cancel, open).await,
            Service::Claude => claude(self, reauth, cancel).await,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_official_oauth_with_a_single_local_callback_can_open() {
        let ok="https://auth.openai.com/oauth/authorize?state=private&redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback";
        assert!(openai_url(ok).is_ok());
        for bad in [
            ok.replace("https:", "http:"),
            ok.replace("openai.com", "openai.com.invalid"),
            ok.replace("auth.openai.com", "test@auth.openai.com"),
            ok.replace("127.0.0.1", "malicious.example"),
            ok.replace("oauth/authorize", "phishing"),
            ok.replace("1455", "80"),
            format!("{ok}&redirect_uri=https://invalid.example"),
            format!("{ok}&access_token=SECRET"),
            "file:///tmp/oauth/authorize".into(),
            "https://chatgpt.com/oauth/authorize".into(),
        ] {
            assert!(openai_url(&bad).is_err());
        }
    }
}
