//! GUI-free, single-sender edition for a host that stays online.
//! It never communicates with the laptop and never imports its credentials.
use crate::{
    cli::Client,
    delivery::{private_dir, run_check},
    engine::Engine,
    model::{now, Pair, Rule, Service, Settings},
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

const HELP: &str = "Watcher runner
  watcher init DIR               Create an owner-only directory and disabled example
  watcher configure DIR          Import DIR/runner.json once while stopped
  watcher check DIR              Check CLI access without sending or changing baselines
  watcher connect-claude DIR     Trust only the runner's empty usage directory
  watcher history DIR            List recent activity while the runner is stopped
  watcher clear-history DIR      Clear activity only, keeping deduplication records
  watcher run DIR                Poll until stopped, using the last imported settings

Use a different private folder from Watcher desktop. Enable auto-send on ONE host per account.
A prompt and its reply count toward subscription usage.";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    interval: i64,
    claude: Rule,
    codex: Rule,
}
impl Config {
    fn import(self) -> Result<Settings, String> {
        let settings = Settings {
            interval: self.interval,
            services: Pair {
                claude: self.claude,
                codex: self.codex,
            },
            ..Default::default()
        };
        settings.validate()?;
        if Service::ALL
            .iter()
            .any(|s| settings.services.get(*s).forget_after_send)
        {
            return Err(
                "One-shot rules are desktop-only. The runner uses a reusable local template."
                    .into(),
            );
        }
        Ok(settings)
    }
}
fn owner_only(path: &Path, dir: bool) -> Result<(), String> {
    let meta =
        fs::symlink_metadata(path).map_err(|_| "Cannot read runner path. Run init first.")?;
    if meta.is_symlink() || (dir && !meta.is_dir()) || (!dir && !meta.is_file()) {
        return Err("Use a regular private file or directory.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o077 != 0
            || (!dir && meta.nlink() != 1)
        {
            return Err("Use an owner-only directory (700) and settings file (600).".into());
        }
    }
    Ok(())
}
fn init(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        return Err("Choose a new directory for the runner.".into());
    }
    private_dir(dir).map_err(|_| "Could not create directory.")?;
    owner_only(dir, true)?;
    let config = Config {
        interval: 300,
        claude: Rule {
            monitor: false,
            weekly: false,
            ..Default::default()
        },
        codex: Rule {
            monitor: false,
            ..Default::default()
        },
    };
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(dir.join("runner.json"))
        .map_err(|_| "Could not create runner.json.")?;
    writeln!(file, "{}", serde_json::to_string_pretty(&config).unwrap())
        .map_err(|_| "Could not write runner.json.")?;
    println!("Edit runner.json, then use configure. Auto-send is disabled.");
    Ok(())
}
struct RunnerLock(File);
impl Drop for RunnerLock {
    fn drop(&mut self) {
        // A concurrently spawned process may briefly inherit a duplicate before exec.
        let _ = self.0.unlock();
    }
}

fn acquire(dir: &Path) -> Result<RunnerLock, String> {
    owner_only(dir, true)?;
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts
        .open(dir.join("runner.lock"))
        .map_err(|_| "Could not open the lock.")?;
    file.try_lock()
        .map_err(|_| "Another runner is using this directory.")?;
    Ok(RunnerLock(file))
}
async fn tick(engine: &Mutex<Engine>, dir: &Path, svc: Service) -> Result<(), String> {
    let Some(check) = engine.lock().unwrap().begin(svc, false, false, now()) else {
        return Ok(());
    };
    let result = run_check(engine, dir, &dir.join("usage-workspace"), check).await;
    let mut e = engine.lock().unwrap();
    e.release(svc, result.as_ref().err().cloned());
    result?;
    let s = e.status(svc);
    if let Some(reason) = s.error {
        eprintln!("{}: {}", svc.name(), crate::i18n::Language::En.tr(&reason));
    } else {
        println!(
            "{} checked. Auto-send enabled = {}",
            svc.name(),
            e.data.settings.services.get(svc).auto_send
        );
    }
    if let Some(warning) = &e.cleanup_warning {
        return Err(warning.clone());
    }
    Ok(())
}
async fn command(op: &str, dir: PathBuf) -> Result<(), String> {
    if op == "init" {
        return init(&dir);
    }
    if !matches!(
        op,
        "run" | "configure" | "check" | "connect-claude" | "history" | "clear-history"
    ) {
        return Err(HELP.into());
    }
    let _lock = acquire(&dir)?;
    let dir = dir.canonicalize().map_err(|_| "Cannot locate directory.")?;
    let workspace = dir.join("usage-workspace");
    for p in [&workspace, &dir.join("deliveries")] {
        private_dir(p).map_err(|_| "Cannot create workspace.")?;
        owner_only(p, true)?;
    }
    let mut engine = Engine::open(&dir.join("runner.sqlite3"))?;
    engine.recover_runs(&dir);
    if op == "clear-history" {
        return engine.clear_history();
    }
    if op == "history" {
        for event in engine.history()? {
            println!(
                "{} {} {}",
                event.at,
                event.service.map_or("Watcher", Service::name),
                crate::i18n::Language::En.tr(&event.detail)
            )
        }
        return Ok(());
    }
    if op == "configure" {
        let path = dir.join("runner.json");
        owner_only(&path, false)?;
        let config: Config =
            serde_json::from_slice(&fs::read(path).map_err(|_| "Cannot read runner.json.")?)
                .map_err(|_| "Invalid runner.json.")?;
        let requested = config.import()?;
        engine.save(requested.clone(), engine.revision)?;
        if engine.data.settings != requested {
            return Err(
                "CLI path changed. Check the new login before configuring auto-send again.".into(),
            );
        }
        println!("Configuration saved. Check your logins before starting the runner.");
        return Ok(());
    }
    if let Some(w) = &engine.cleanup_warning {
        return Err(w.clone());
    }
    if !Service::ALL
        .iter()
        .any(|s| engine.data.settings.services.get(*s).monitor)
    {
        return Err("No enabled service. Edit runner.json and use configure first.".into());
    }
    if op != "run" {
        if op == "connect-claude" && !engine.data.settings.services.claude.monitor {
            return Err("Claude monitoring is disabled.".into());
        }
        for svc in Service::ALL {
            let rule = engine.data.settings.services.get(svc);
            if !rule.monitor || (op == "connect-claude" && svc != Service::Claude) {
                continue;
            }
            let cli =
                Client::resolve(svc, &rule.executable, &workspace).map_err(|e| e.to_string())?;
            let r = if op == "connect-claude" {
                cli.connect_claude().await
            } else {
                cli.read().await
            }
            .map_err(|e| e.to_string())?;
            println!(
                "{} accessible. Reported windows = {}. Auto-send enabled = {}",
                svc.name(),
                r.sample.windows.len(),
                rule.auto_send
            );
        }
        return Ok(());
    }
    let engine = Mutex::new(engine);
    loop {
        let (claude, codex) = tokio::join!(
            tick(&engine, &dir, Service::Claude),
            tick(&engine, &dir, Service::Codex)
        );
        claude?;
        codex?;
        tokio::time::sleep(Duration::from_secs(4)).await
    }
}

#[tokio::main]
pub async fn run() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--help" {
        println!("{HELP}");
        return;
    }
    let result = match &args[..] {
        [op, dir] => command(op.to_str().unwrap_or(""), PathBuf::from(dir)).await,
        _ => Err(HELP.into()),
    };
    if let Err(reason) = result {
        eprintln!("{}", crate::i18n::Language::En.tr(&reason));
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn dedicated_runner_requires_import_and_excludes_a_second_writer() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("host");
        init(&dir).unwrap();
        assert!(init(&dir).is_err());
        command("configure", dir.clone()).await.unwrap();
        assert!(command("run", dir.clone()).await.is_err());
        let guard = acquire(&dir).unwrap();
        assert!(acquire(&dir).is_err());
        drop(guard);
        assert!(acquire(&dir).is_ok());
    }
}
