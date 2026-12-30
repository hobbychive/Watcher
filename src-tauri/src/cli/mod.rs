//! The renderer never gets shell access. Resolve only supported CLIs, run them
//! in an isolated directory and deliver user text via stdin, never in shell syntax.
mod claude;
mod codex;
#[cfg(feature = "desktop")]
pub(crate) mod login;
#[cfg(feature = "desktop")]
mod setup;

use crate::model::{Reading, Service};
use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

const HIDDEN_ENV: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "OPENAI_API_BASE",
    "CODEX_ACCESS_TOKEN",
    "CODEX_AUTH_TOKEN",
    "CODEX_API_KEY",
    "CODEX_THREAD_ID",
    "DEBUG",
    "CLAUDE_CODE_DEBUG_LOGS_DIR",
    "CLAUDE_CODE_DISABLE_NESTED_SESSION_ID",
    "CLAUDE_CODE_REMOTE_SESSION_ID",
    "CLAUDE_CODE_RESUME_INTERRUPTED_TURN",
    "CLAUDE_CODE_PROJECT_DIR_NAME",
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_SQLITE_HOME",
    "TAURI_SIGNING_PRIVATE_KEY",
    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD",
    "CLAUDE_CODE_FORCE_SESSION_PERSISTENCE",
    "CLAUDE_CODE_SESSION_NAME",
    "CLAUDE_CODE_REMOTE",
    "CLAUDE_CODE_REMOTE_ENVIRONMENT_TYPE",
    "CODEX_SESSION_ID",
    "CODEX_LOG_DIR",
    "CODEX_REMOTE",
    "CODEX_REMOTE_ADDR",
];

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("{0} CLI를 찾지 못했습니다. 설치하거나 환경설정에서 경로를 지정하세요.")]
    Missing(&'static str),
    #[error("CLI를 실행하지 못했습니다. 실행 권한과 경로를 확인하세요.")]
    Start,
    #[error("CLI 응답이 늦어 확인을 멈췄습니다. 다음 조회 때 다시 시도합니다.")]
    Timeout,
    #[error("조회 도중 시간이 크게 바뀌어 최신 사용량을 다시 확인합니다.")]
    Interrupted,
    #[error("구독 로그인 상태를 확인하세요. API 키는 사용하지 않습니다.")]
    Login,
    #[error(
        "Claude Code의 로그인 상태를 읽지 못했습니다. Mac은 잠금을 해제한 뒤 다시 확인하세요."
    )]
    ClaudeAuth,
    #[cfg(feature = "desktop")]
    #[error("승인 후에도 Claude Code에서 구독 로그인이 확인되지 않습니다. 같은 기기와 사용자 계정에서 로그인했는지 확인하세요.")]
    ClaudeNotSaved,
    #[error("Claude Code 로그인은 확인했지만 계정을 구분할 정보가 없습니다. 계정 정보를 확인한 뒤 다시 시도하세요.")]
    ClaudeProfile,
    #[error("Claude Code에서 로그인을 다시 요청했습니다. 기존 세션을 확인하세요.")]
    ClaudeExpired,
    #[error("한도 조회에 실패했습니다. 네트워크와 CLI 로그인을 확인하세요.")]
    Unavailable,
    #[error("이 계정에 표시할 수 있는 사용량 한도가 없습니다.")]
    NoLimits,
    #[error("한도 응답 형식을 확인할 수 없습니다. CLI 버전과 사용량 화면을 확인하세요.")]
    Format,
    #[error("Claude Code의 /usage 화면이 최신 상태가 아닙니다. 다음 조회를 기다립니다.")]
    Cached,
    #[error("Claude Code에서 초기 설정을 완료한 뒤 다시 확인하세요.")]
    Interactive,
    #[error("Claude Code 로그인은 확인했지만 시작 화면을 읽지 못했습니다. 초기 설정과 CLI 버전을 확인하세요.")]
    ClaudeScreen,
    #[error("Claude Code의 내장 /usage 명령을 확인하지 못해 입력을 중단했습니다. CLI 버전을 확인하세요.")]
    ClaudeMenu,
    #[error("Watcher 전용 폴더의 경로나 내용을 확인할 수 없어 신뢰 승인을 중단했습니다.")]
    ClaudeWorkspace,
    #[error("사용량을 읽으려면 Claude Code에 Watcher 전용 폴더를 연결하세요.")]
    TrustRequired,
    #[error("전송 직전 계정이나 한도 상태가 바뀌어 전송을 취소했습니다.")]
    Changed,
    #[error("전송 직전 계정이 바뀌어 자동 전송을 껐습니다.")]
    AccountChanged,
    #[error("CLI 전송 결과를 확인하지 못했습니다. 중복을 막기 위해 재전송하지 않습니다.")]
    Unconfirmed,
    #[error("안전한 임시 폴더를 준비하지 못해 메시지를 전송하지 않았습니다.")]
    Isolation,
    #[error("기존 도구가 다른 인증 방식을 사용합니다. 기존 로그인을 유지했습니다. 구독 계정으로 연결한 도구를 선택하세요.")]
    OtherLogin,
    #[cfg(feature = "desktop")]
    #[error("공식 로그인 페이지를 열지 못했습니다. 기본 브라우저와 도구 버전을 확인하세요.")]
    Browser,
    #[cfg(feature = "desktop")]
    #[error("연결을 취소했습니다.")]
    Cancelled,
    #[cfg(feature = "desktop")]
    #[error("승인이 완료되지 않았습니다. 연결을 다시 시작하세요.")]
    Approval,
}
pub type Result<T> = std::result::Result<T, Failure>;

/// Non-sensitive evidence from the final read, when the provider supports a
/// second quota check. Never retain a prompt, reply, token or thread ID.
#[derive(Default, Debug)]
pub(crate) struct SendReceipt {
    pub five_hour_before_send: Option<crate::model::Window>,
}

#[derive(Clone)]
pub struct Client {
    path: PathBuf,
    path_env: OsString,
    cwd: PathBuf,
    service: Service,
    run_root: Option<PathBuf>,
}

fn names(service: Service) -> &'static [&'static str] {
    match service {
        #[cfg(unix)]
        Service::Claude => &["claude"],
        #[cfg(unix)]
        Service::Codex => &["codex"],
        #[cfg(windows)]
        Service::Claude => &["claude.exe"],
        #[cfg(windows)]
        Service::Codex => &["codex.exe", "codex.cmd"],
    }
}
pub fn validate_path(input: &str, service: Service) -> std::result::Result<(), String> {
    let path = Path::new(input);
    let name = path.file_name().and_then(|p| p.to_str()).unwrap_or("");
    if !path.is_absolute()
        || !names(service).iter().any(|n| n.eq_ignore_ascii_case(name))
        || input.contains(['\0', '\n', '\r'])
        || input.len() > 4096
    {
        return Err(format!(
            "{} 실행 파일의 절대 경로를 입력하세요. ({})",
            service.name(),
            names(service).join(", ")
        ));
    }
    #[cfg(windows)]
    if input.starts_with(r"\\") || input.contains(['&', '|', '^', '%', '!', '"', '<', '>']) {
        return Err("특수 문자가 없는 로컬 실행 파일을 선택하세요.".into());
    }
    Ok(())
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(value) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&value).filter(|d| d.is_absolute()));
    }
    #[cfg(unix)]
    {
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            for sub in [
                ".local/bin",
                ".asdf/shims",
                ".volta/bin",
                ".npm-global/bin",
                ".bun/bin",
                ".local/share/mise/shims",
            ] {
                dirs.push(home.join(sub));
            }
            if let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node")) {
                let mut bins: Vec<_> = entries.flatten().map(|e| e.path().join("bin")).collect();
                bins.sort();
                dirs.extend(bins.into_iter().rev());
            }
        }
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    }
    #[cfg(windows)]
    for (var, sub) in [
        ("USERPROFILE", r".local\bin"),
        ("USERPROFILE", r".cargo\bin"),
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
        ("LOCALAPPDATA", r"Volta\bin"),
        ("LOCALAPPDATA", r"Programs\Claude"),
        ("ProgramFiles", "nodejs"),
    ] {
        if let Some(root) = env::var_os(var) {
            dirs.push(PathBuf::from(root).join(sub));
        }
    }
    dirs.retain(|p| p.is_absolute());
    dirs
}

// Prefer the native program behind an npm .cmd shim on Windows. This keeps
// JSON/TOML path arguments out of cmd.exe and lets us manage the actual child.
#[cfg(windows)]
fn native_binary(path: PathBuf) -> PathBuf {
    if !path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("codex.cmd"))
    {
        return path;
    }
    let Some(base) = path.parent() else {
        return path;
    };
    let package = base.join("node_modules").join("@openai");
    for (arch, platform) in [("x64", "x86_64"), ("arm64", "aarch64")] {
        let name = format!("codex-win32-{arch}");
        for root in [
            package.join("codex/node_modules/@openai").join(&name),
            package.join(&name),
            package.join("codex"),
        ] {
            let vendor = root
                .join("vendor")
                .join(format!("{platform}-pc-windows-msvc"));
            for rel in ["bin/codex.exe", "codex/codex.exe"] {
                let exe = vendor.join(rel);
                if executable(&exe) {
                    return exe;
                }
            }
        }
    }
    path
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

impl Client {
    #[cfg(feature = "desktop")]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub fn resolve(service: Service, custom: &str, cwd: &Path) -> Result<Self> {
        let mut dirs = search_dirs();
        let path = if !custom.is_empty() {
            validate_path(custom, service).map_err(|_| Failure::Start)?;
            PathBuf::from(custom)
        } else {
            dirs.iter()
                .flat_map(|dir| names(service).iter().map(move |n| dir.join(n)))
                .find(|p| executable(p))
                .ok_or(Failure::Missing(service.name()))?
        };
        #[cfg(windows)]
        let path = native_binary(path);
        if !executable(&path) {
            return Err(Failure::Missing(service.name()));
        }
        validate_path(&path.to_string_lossy(), service).map_err(|_| Failure::Start)?;
        if let Some(parent) = path.parent() {
            dirs.insert(0, parent.into());
        }
        let path_env = env::join_paths(dirs).map_err(|_| Failure::Start)?;
        Ok(Self {
            path,
            path_env,
            cwd: cwd.to_owned(),
            service,
            run_root: None,
        })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.path);
        cmd.current_dir(&self.cwd)
            .env("PATH", &self.path_env)
            .env("DISABLE_AUTOUPDATER", "1")
            .env("DISABLE_TELEMETRY", "1")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for key in HIDDEN_ENV {
            cmd.env_remove(key);
        }
        #[cfg(target_os = "macos")]
        if self.service == Service::Claude {
            if let Some(name) = claude::missing_user() {
                cmd.env("USER", name);
            }
        }
        cmd.env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1");
        if let Some(dir) = &self.run_root {
            for key in ["TMPDIR", "TMP", "TEMP", "CLAUDE_CODE_TMPDIR"] {
                cmd.env(key, dir.join("tmp"));
            }
            cmd.env("CLAUDE_CODE_DEBUG_LOGS_DIR", dir.join("logs"))
                .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
                .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
                .env("CODEX_SQLITE_HOME", dir.join("db"));
        }
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        #[cfg(unix)]
        cmd.process_group(0);
        cmd
    }

    async fn output(&self, args: &[&str], text: Option<&str>, seconds: u64) -> Result<Vec<u8>> {
        let mut command = self.command(args);
        if text.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command.spawn().map_err(|_| Failure::Start)?;
        let mut out = Vec::new();
        let task = async {
            if let Some(text) = text {
                let mut input = child.stdin.take().ok_or(Failure::Unconfirmed)?;
                input
                    .write_all(text.as_bytes())
                    .await
                    .map_err(|_| Failure::Unconfirmed)?;
                input.shutdown().await.map_err(|_| Failure::Unconfirmed)?;
            }
            let mut stream = child.stdout.take().ok_or(Failure::Start)?.take(2_097_153);
            stream
                .read_to_end(&mut out)
                .await
                .map_err(|_| Failure::Unavailable)?;
            if out.len() > 2_097_152 {
                return Err(Failure::Format);
            }
            let ok = child.wait().await.is_ok_and(|s| s.success());
            if !ok {
                // Claude Code returns a nonzero status and valid JSON when
                // signed out. A failed executable, locked store or malformed
                // response must not be treated as permission to replace auth.
                if args == ["auth", "status", "--json"]
                    && serde_json::from_slice::<serde_json::Value>(&out)
                        .is_ok_and(|state| state["loggedIn"] == false)
                {
                    return Ok(());
                }
                return Err(if text.is_some() {
                    Failure::Unconfirmed
                } else {
                    Failure::Unavailable
                });
            }
            Ok(())
        };
        match timeout(Duration::from_secs(seconds), task).await {
            Ok(Ok(())) => Ok(out),
            result => {
                terminate(&mut child).await;
                result.unwrap_or(Err(Failure::Timeout))?;
                Err(Failure::Unavailable)
            }
        }
    }
    async fn version(&self) -> Result<String> {
        let out = self.output(&["--version"], None, 8).await?;
        let line = String::from_utf8_lossy(&out);
        line.split_whitespace()
            .find(|field| {
                field.len() < 48
                    && field.starts_with(|c: char| c.is_ascii_digit())
                    && field.contains('.')
                    && field
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
            })
            .map(str::to_owned)
            .ok_or(Failure::Format)
    }
    pub async fn read(&self) -> Result<Reading> {
        let version = self.version().await?;
        match self.service {
            Service::Claude => claude::read(self, version, false).await,
            Service::Codex => codex::read(self, version).await,
        }
    }
    pub(crate) async fn connect_claude(&self) -> Result<Reading> {
        if self.service != Service::Claude {
            return Err(Failure::Start);
        }
        let version = self.version().await?;
        claude::read(self, version, true).await
    }
    pub(crate) async fn send(
        &self,
        account: &str,
        expected_periods: &[crate::model::Period],
        message: &str,
        area: &crate::private_run::PrivateRun,
        permitted: impl FnOnce(Option<&crate::model::Sample>) -> bool,
    ) -> Result<SendReceipt> {
        if message.trim().is_empty()
            || message.trim_start().starts_with('/')
            || message.chars().count() > 2000
            || message.contains('\0')
        {
            return Err(Failure::Changed);
        }
        area.ready().map_err(|_| Failure::Isolation)?;
        let permitted =
            |sample: Option<&crate::model::Sample>| area.ready().is_ok() && permitted(sample);
        let mut isolated = self.clone();
        isolated.run_root = Some(area.root());
        isolated.cwd = area.root().join("work");
        match self.service {
            Service::Claude => claude::send(&isolated, account, message, || permitted(None))
                .await
                .map(|()| SendReceipt::default()),
            Service::Codex => {
                codex::send(&isolated, account, expected_periods, message, |sample| {
                    permitted(Some(sample))
                })
                .await
            }
        }
    }
}

async fn terminate(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(id) = child.id() {
        // Only our own dedicated process group. Also stops a CLI launched through a Node shim.
        unsafe {
            libc::kill(-(id as i32), libc::SIGKILL);
        }
    }
    let _ = child.start_kill();
    let _ = timeout(Duration::from_secs(2), child.wait()).await;
}

#[cfg(all(unix, test))]
mod integration;
