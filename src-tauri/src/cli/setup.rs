//! User-initiated handoff to the real interactive Claude Code. Never proxy
//! keystrokes, accept onboarding, read terminal output or run a model turn.
use super::{claude, Client, Failure, Result};
use crate::model::Service;

impl Client {
    pub(crate) fn open_setup(&self) -> Result<()> {
        if self.service != Service::Claude {
            return Err(Failure::Start);
        }
        claude::empty_workspace(&self.cwd)?;
        launch(self).map_err(|_| Failure::Start)
    }
}

#[cfg(target_os = "macos")]
fn script(client: &Client) -> std::io::Result<tempfile::NamedTempFile> {
    use super::HIDDEN_ENV;
    use std::{
        ffi::OsStr,
        fs::Permissions,
        io::{Error, Write},
        os::unix::fs::PermissionsExt,
    };

    // Terminal opens a .command document and cannot take an argv array.
    // Treat every path as a single literal, including apostrophes and spaces.
    fn literal(s: &OsStr) -> std::io::Result<String> {
        let value = s
            .to_str()
            .filter(|v| !v.contains(['\0', '\r', '\n']))
            .ok_or_else(|| Error::other("invalid setup path"))?;
        Ok(format!("'{}'", value.replace('\'', "'\\''")))
    }
    let mut file = tempfile::Builder::new()
        .prefix("Watcher-Claude-")
        .suffix(".command")
        .tempfile()?;
    writeln!(file, "#!/bin/sh\nset -eu")?;
    writeln!(
        file,
        "unset {} BROWSER CLAUDE_CONFIG_DIR",
        HIDDEN_ENV.join(" ")
    )?;
    writeln!(file, "export PATH={}", literal(&client.path_env)?)?;
    if let Some(config) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        writeln!(file, "export CLAUDE_CONFIG_DIR={}", literal(&config)?)?;
    }
    writeln!(file, "export USER=\"$(/usr/bin/id -un)\"")?;
    writeln!(
        file,
        "export CLAUDE_CODE_SKIP_PROMPT_HISTORY=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1"
    )?;
    writeln!(file, "cd {}", literal(client.cwd.as_os_str())?)?;
    write!(file, "exec {}", literal(client.path.as_os_str())?)?;
    for arg in claude::SAFE_ARGS {
        write!(file, " {}", literal(OsStr::new(arg))?)?;
    }
    writeln!(file)?;
    file.flush()?;
    file.as_file()
        .set_permissions(Permissions::from_mode(0o700))?;
    Ok(file)
}

#[cfg(target_os = "macos")]
fn launch(client: &Client) -> std::io::Result<()> {
    let file = script(client)?;
    let status = std::process::Command::new("/usr/bin/open")
        .args(["-b", "com.apple.Terminal"])
        .arg(file.path())
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("Terminal did not open"));
    }
    // Launch Services returns before Terminal has read the document.
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(90)).await;
        drop(file);
    });
    Ok(())
}

#[cfg(windows)]
fn launch(client: &Client) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
    // Use the actual native executable, never cmd.exe or a command string.
    let mut cmd = std::process::Command::new(&client.path);
    for key in super::HIDDEN_ENV {
        cmd.env_remove(key);
    }
    cmd.args(claude::SAFE_ARGS)
        .current_dir(&client.cwd)
        .env("PATH", &client.path_env)
        .env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("DISABLE_TELEMETRY", "1")
        .env_remove("BROWSER")
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn launch(_: &Client) -> std::io::Result<()> {
    Err(std::io::Error::other("unsupported desktop"))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    #[test]
    fn terminal_setup_uses_only_the_reviewed_tool_and_empty_folder() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("시험 O'Brien $(touch injected) $HOME");
        let dir = base.join("usage-workspace");
        fs::create_dir_all(&dir).unwrap();
        let exe = base.join("claude");
        fs::write(
            &exe,
            r#"#!/bin/sh
set -eu
test "$1" = --safe-mode
test "$2" = --no-chrome
test "$3" = --tools
test -z "$4"
test "$5" = --permission-mode
test "$6" = dontAsk
test "$#" = 6
test -z "${ANTHROPIC_API_KEY-}${CLAUDE_CODE_OAUTH_TOKEN-}${BROWSER-}"
test -n "$USER"
test "$PWD" = "$EXPECTED"
echo ok
"#,
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        let client = Client::resolve(Service::Claude, exe.to_str().unwrap(), &dir).unwrap();
        let script = script(&client).unwrap();
        let path = script.path().to_owned();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let result = Command::new("/bin/sh")
            .arg(&path)
            .current_dir(root.path())
            .env("EXPECTED", &dir)
            .env("BROWSER", "test")
            .env("ANTHROPIC_API_KEY", "dummy")
            .env("CLAUDE_CODE_OAUTH_TOKEN", "dummy")
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"ok\n");
        drop(script);
        assert!(!path.exists());
        assert!(!root.path().join("injected").exists() && !dir.join("injected").exists());
        fs::write(dir.join("keep"), "existing").unwrap();
        assert!(matches!(client.open_setup(), Err(Failure::ClaudeWorkspace)));
        assert_eq!(fs::read(dir.join("keep")).unwrap(), b"existing");
    }
}
