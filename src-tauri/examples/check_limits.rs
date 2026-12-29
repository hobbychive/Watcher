//! Read-only adapter check. Reports schema shape only. Never sends a model prompt.
use watcher::{cli::Client, model::Service};
#[tokio::main]
async fn main() {
    let arg = std::env::args().nth(1);
    let dir = tempfile::tempdir().expect("temporary CLI directory");
    let cwd = std::env::args_os()
        .nth(2)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.path().to_owned());
    let mut failed = false;
    for service in Service::ALL {
        if arg.as_deref().is_some_and(|s| s != service.id()) {
            continue;
        }
        let read = async { Client::resolve(service, "", &cwd)?.read().await }.await;
        match read {
            Ok(read) => {
                let sample = read.sample;
                let shape: Vec<_> = sample
                    .windows
                    .iter()
                    .map(|w| (w.period, w.resets_at.is_some()))
                    .collect();
                println!(
                    "{} {} windows/has_deadline={:?} availability_known={}",
                    service.id(),
                    sample.version,
                    shape,
                    sample.available.is_some()
                );
            }
            Err(err) => {
                eprintln!("{}: {err}", service.id());
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
