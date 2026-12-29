//! The privileged session is started only by a native settings action. Its
//! source is embedded, not loaded from a user-writable file at runtime. The
//! app, subscription CLIs and all file operations stay under the user's UID.
use std::{
    io::{self, Read, Write},
    os::fd::AsRawFd,
    os::unix::fs::PermissionsExt,
    os::unix::net::{UnixListener, UnixStream},
    process::{Child, Command, Stdio},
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

#[derive(Default)]
pub struct Platform {
    session: Option<Session>,
    active: Option<Hold>,
    lid: Option<Hold>,
}
impl Platform {
    pub fn attach(&mut self, session: Session) {
        self.session = Some(session)
    }
    pub fn authorized(&mut self) -> bool {
        if self.session.as_ref().is_some_and(|s| !s.connected()) {
            self.session = None;
        }
        self.session.is_some()
    }
    pub fn set(&mut self, at: Option<i64>) -> bool {
        match self.session.as_mut().map(|s| s.request(at)) {
            Some(Ok(ok)) => ok,
            _ => {
                self.session = None;
                false
            }
        }
    }
    pub fn hold(&mut self, brief: bool, lid: bool) -> bool {
        Hold::reconcile(&mut self.active, brief, true);
        Hold::reconcile(&mut self.lid, lid, false);
        self.active.is_some() || self.lid.is_some()
    }
    pub fn stop(&mut self) {
        // EOF also cancels the session's sole wake on an abrupt app exit.
        self.session = None;
        self.active = None;
        self.lid = None;
    }
}

// No display assertion, simulated input, permanent pmset setting or forced sleep.
// -s is honored only on AC. -w and -t also bound orphaned assertions.
pub struct Hold(Child);
impl Hold {
    fn start(brief: bool) -> Option<Self> {
        let (flags, seconds) = if brief {
            ("-is", "240")
        } else {
            ("-s", "18000")
        };
        Command::new("/usr/bin/caffeinate")
            .args([flags, "-t", seconds, "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(Self)
    }
    pub fn acquire() -> Option<Self> {
        Self::start(true)
    }
    fn reconcile(current: &mut Option<Self>, want: bool, brief: bool) {
        if !want {
            *current = None
        } else if current
            .as_mut()
            .is_none_or(|h| !matches!(h.0.try_wait(), Ok(None)))
        {
            *current = Self::start(brief)
        }
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
