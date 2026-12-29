//! The privileged session is started only by a native settings action. Its
//! source is embedded, not loaded from a user-writable file at runtime. The
//! app, subscription CLIs and all file operations stay under the user's UID.
use super::{PowerSource, Scheduler};
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::CFString,
    string::CFStringRef,
};
use std::{
    io::{self, Read, Write},
    os::fd::AsRawFd,
    os::unix::fs::PermissionsExt,
    os::unix::net::{UnixListener, UnixStream},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const HELPER: &str = include_str!("session.pl");
const PERMISSION: &str = r#"on run argv
    set fixedProgram to quoted form of (item 1 of argv)
    set sessionId to quoted form of (item 2 of argv)
    set notice to item 3 of argv
    do shell script ("/usr/bin/env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin /usr/bin/perl -T -f -e " & fixedProgram & " " & sessionId) with administrator privileges with prompt notice
end run"#;

pub struct Session(UnixStream);
impl Session {
    pub fn authorize(ko: bool) -> io::Result<Self> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = tempfile::Builder::new()
            .prefix(&format!("watcher-{id}"))
            .rand_bytes(0)
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/private/tmp")?;
        let listener = UnixListener::bind(dir.path().join("wake"))?;
        listener.set_nonblocking(true)?;
        let notice = if ko {
            "Watcher가 종료될 때까지 한도 초기화 시각에 Mac을 깨우도록 예약합니다."
        } else {
            "Allow Watcher to schedule Mac wake events for usage resets until Watcher quits."
        };
        let mut child = Command::new("/usr/bin/osascript")
            .current_dir("/")
            .args(["-e", PERMISSION, HELPER, &id, notice])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let end = Instant::now() + Duration::from_secs(100);
        let result = loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (mut uid, mut gid) = (0, 0);
                    // SAFETY: both pointers live through the call and the socket remains open.
                    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0
                        || uid != 0
                    {
                        continue;
                    }
                    break Ok(stream);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => break Err(e),
            }
            if child.try_wait()?.is_some() || Instant::now() >= end {
                break Err(io::Error::other("Wake permission unavailable"));
            }
            thread::sleep(Duration::from_millis(120))
        };
        // No listening port or reusable permissions remain after connection.
        drop(listener);
        drop(dir);
        if result.is_err() {
            let _ = child.kill();
        }
        thread::spawn(move || {
            let _ = child.wait();
        });
        let stream = result?;
        stream.set_nonblocking(false)?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut session = Self(stream);
        if !session.request(None)? {
            return Err(io::Error::other("Wake handshake failed"));
        }
        Ok(session)
    }

    fn request(&mut self, at: Option<i64>) -> io::Result<bool> {
        let time = at.unwrap_or_default();
        if !(0..=9_999_999_999).contains(&time) {
            return Ok(false);
        }
        writeln!(&mut self.0, "{time:010}")?;
        let mut ack = [0];
        self.0.read_exact(&mut ack)?;
        Ok(ack == [b'1'])
    }
    fn connected(&self) -> bool {
        // A normal disconnect closes the socket, including on logout.
        let mut event = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll borrows a single initialized descriptor for this call.
        unsafe { libc::poll(&mut event, 1, 0) == 0 }
    }
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFStringRef;
}

fn classify(source: &str) -> PowerSource {
    // Public IOPowerSources.h and IOPM.h keys. AC includes a desktop
    // with no battery and a plugged-in Mac whose battery is already full.
    match source {
        "AC Power" => PowerSource::External,
        "Battery Power" => PowerSource::Battery,
        "UPS Power" => PowerSource::Ups,
        _ => PowerSource::Unknown,
    }
}

#[derive(Default)]
pub struct Platform {
    session: Option<Session>,
}
impl Platform {
    pub fn attach(&mut self, session: Session) {
        self.session = Some(session)
    }
}
impl Scheduler for Platform {
    fn power_source(&self) -> PowerSource {
        // SAFETY: the Copy result is owned and checked before wrapping.
        // Keep it alive while using the borrowed power source string.
        unsafe {
            let snapshot = IOPSCopyPowerSourcesInfo();
            if snapshot.is_null() {
                return PowerSource::Unknown;
            }
            let snapshot = CFType::wrap_under_create_rule(snapshot);
            let source = IOPSGetProvidingPowerSourceType(snapshot.as_CFTypeRef());
            if source.is_null() {
                return PowerSource::Unknown;
            }
            classify(&CFString::wrap_under_get_rule(source).to_string())
        }
    }
    fn authorized(&mut self) -> bool {
        if self.session.as_ref().is_some_and(|s| !s.connected()) {
            self.session = None;
        }
        self.session.is_some()
    }
    fn set(&mut self, at: Option<i64>) -> bool {
        match self.session.as_mut().map(|s| s.request(at)) {
            Some(Ok(ok)) => ok,
            _ => {
                self.session = None;
                false
            }
        }
    }
    fn stop(&mut self) {
        // EOF cancels only this session's wake, including on abrupt exit.
        self.session = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn macos_sources_distinguish_mains_battery_and_ups() {
        assert_eq!(classify("AC Power"), PowerSource::External);
        assert_eq!(classify("Battery Power"), PowerSource::Battery);
        assert_eq!(classify("UPS Power"), PowerSource::Ups);
        for other in ["", "Off Line", "Unknown", "AC"] {
            assert_eq!(classify(other), PowerSource::Unknown);
        }
    }

    #[test]
    #[ignore = "read-only check against the current Mac's power source"]
    fn read_macos_power_source_without_authorizing_or_scheduling() {
        let platform = Platform::default();
        let source = platform.power_source();
        println!("IOKit power source: {source:?}");
        assert_ne!(source, PowerSource::Unknown);
        assert!(platform.session.is_none());
    }

    #[test]
    fn temporary_helper_only_operates_on_its_own_wake_and_exits_on_eof() {
        // Substitute a recorder before launching as the unprivileged test user.
        // Never call the authorization UI or the actual pmset in tests.
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = tempfile::Builder::new()
            .prefix(&format!("watcher-{id}"))
            .rand_bytes(0)
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/private/tmp")
            .unwrap();
        let listener = UnixListener::bind(dir.path().join("wake")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let code = HELPER.replace("'/usr/bin/pmset'", "'/bin/echo'");
        assert!(!code.contains("/usr/bin/pmset"));
        let mut child = Command::new("/usr/bin/perl")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .current_dir("/")
            .args(["-T", "-f", "-e", &code, &id])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let timeout = Instant::now() + Duration::from_secs(5);
        let mut session = loop {
            if let Ok((stream, _)) = listener.accept() {
                break Session(stream);
            }
            assert!(Instant::now() < timeout && child.try_wait().unwrap().is_none());
            thread::sleep(Duration::from_millis(10))
        };
        session.0.set_nonblocking(false).unwrap();
        session
            .0
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        assert!(session.request(None).unwrap() && session.connected());
        let target = crate::model::now() + 600;
        assert!(!session.request(Some(target + 604800)).unwrap());
        assert!(session.request(Some(target)).unwrap());
        assert!(session.request(Some(target)).unwrap());
        assert!(session.request(Some(target + 60)).unwrap());
        assert!(session.request(None).unwrap());
        assert!(session.request(Some(target + 90)).unwrap());
        drop(session);
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        let log = String::from_utf8(result.stdout).unwrap();
        let rows: Vec<_> = log.lines().collect();
        assert_eq!(rows.len(), 6, "{log}");
        for pair in rows.chunks_exact(2) {
            assert!(pair[0].starts_with("schedule wake "));
            assert!(pair[0].ends_with(&format!("app.hobbychive.watcher.{id}")));
            assert_eq!(
                pair[0].replace("schedule wake", "schedule cancel wake"),
                pair[1]
            );
        }
    }
}
