//! State, deduplication keys and activity are committed together. A crash after
//! reserving a delivery leaves an indeterminate record, never a second prompt.
use crate::private_run::{PrivateRun, CLEANUP_WARNING};
use crate::{
    detector::{Reset, Tracker},
    model::{now, Activity, Pair, Service, Settings},
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path, time::Duration};

pub const STORAGE_ERROR: &str =
    "로컬 기록을 저장할 수 없습니다. 남은 저장 공간과 폴더 권한을 확인하세요.";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Data {
    pub settings: Settings,
    pub trackers: Pair<Tracker>,
}
pub struct Entry {
    pub service: Option<Service>,
    pub kind: &'static str,
    pub detail: String,
}
impl Entry {
    pub fn new(
        service: impl Into<Option<Service>>,
        kind: &'static str,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            service: service.into(),
            kind,
            detail: detail.into(),
        }
    }
}

#[derive(Clone)]
pub struct Delivery {
    pub service: Service,
    pub account: String,
    pub resets: Vec<Reset>,
    pub expected_periods: Vec<crate::model::Period>,
}

pub struct Store {
    db: Connection,
}

fn storage<T>(r: rusqlite::Result<T>) -> Result<T, String> {
    r.map_err(|_| STORAGE_ERROR.to_owned())
}

// Refuse a name collision before SQLite is allowed to create journals or
// apply migrations. The application_id lives in the database header itself.
fn validate_file(path: &Path) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(STORAGE_ERROR.into()),
    };
    if !meta.is_file() || meta.is_symlink() {
        return Err(STORAGE_ERROR.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(STORAGE_ERROR.into());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(STORAGE_ERROR.into());
        }
    }
    Ok(true)
}

fn open_database(path: &Path) -> Result<Connection, String> {
    let existing = validate_file(path)?;
    for suffix in ["-shm", "-wal", "-journal"] {
        let mut aux = path.as_os_str().to_owned();
        aux.push(suffix);
        if validate_file(Path::new(&aux))? && !existing {
            return Err(STORAGE_ERROR.into());
        }
    }
    if existing {
        let mut header = [0u8; 72];
        fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|_| STORAGE_ERROR)?;
        if &header[..16] != b"SQLite format 3\0" || &header[68..72] != b"WTCH" {
            return Err("같은 이름의 다른 데이터베이스가 있어 열지 않았습니다.".into());
        }
    } else {
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| STORAGE_ERROR)?;
    }
    let db = storage(Connection::open(path))?;
    if !existing {
        storage(db.pragma_update(None, "application_id", i32::from_be_bytes(*b"WTCH")))?;
    }
    let version: i64 = storage(db.pragma_query_value(None, "user_version", |r| r.get(0)))?;
    if !(0..=1).contains(&version) {
        return Err("최신 버전의 Watcher에서 만든 데이터입니다. 앱을 업데이트하세요.".into());
    }
    Ok(db)
}

fn restore_legacy_claude(db: &Connection, data: &mut Data) -> Result<(), String> {
    let rule = &data.settings.services.claude;
    let tracker = &mut data.trackers.claude;
    let Some(account) = &tracker.account else {
        return Ok(());
    };
    if data.settings.paused
        || !rule.monitor
        || !rule.auto_send
        || !rule.five_hour
        || rule.exhausted_only
        || rule.forget_after_send
        || tracker.status.pending
    {
        return Ok(());
    }
    // Never search past a later or ambiguous claim for a convenient success.
    let sent: Option<i64> = storage(
        db.query_row(
            "SELECT CASE WHEN state='sent' AND period=? THEN created END
           FROM deliveries WHERE service='claude' AND account=?
           ORDER BY created DESC, deadline DESC LIMIT 1",
            params![crate::model::Period::FiveHour.seconds(), account],
            |row| row.get(0),
        )
        .optional(),
    )?
    .flatten();
    if let Some(at) = sent {
        tracker.restore_claude_timer(at);
    }
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<(Self, Data), String> {
        let db = open_database(path)?;
        storage(db.busy_timeout(Duration::from_secs(3)))?;
        storage(db.execute_batch("
          PRAGMA journal_mode=WAL;
          PRAGMA synchronous=FULL;
          PRAGMA secure_delete=ON;
          CREATE TABLE IF NOT EXISTS app_state(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS activity(
            id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, service TEXT, kind TEXT NOT NULL, detail TEXT NOT NULL
          );
          CREATE TABLE IF NOT EXISTS cleanup(id TEXT PRIMARY KEY, proof TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS deliveries(
            service TEXT NOT NULL, account TEXT NOT NULL, period INTEGER NOT NULL, deadline INTEGER NOT NULL,
            state TEXT NOT NULL, created INTEGER NOT NULL, PRIMARY KEY(service,account,period,deadline)
          );
          PRAGMA user_version=1;
        "))?;
        let raw: Option<(String, bool)> = storage(
            db.query_row(
                "SELECT data, json_type(data,'$.trackers.claude.claude_use') IS NULL
                 FROM app_state WHERE id=1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional(),
        )?;
        let mut data: Data = if let Some((json, legacy)) = raw {
            let mut data: Data = serde_json::from_str(&json)
                .map_err(|_| "저장된 설정을 읽을 수 없어 안전하게 중단했습니다.")?;
            if legacy {
                restore_legacy_claude(&db, &mut data)?;
            }
            data
        } else {
            Data::default()
        };
        data.settings.validate()?;
        for service in Service::ALL {
            let t = data.trackers.get_mut(service);
            t.status.busy = false;
            t.status.next_check = None;
        }
        let mut store = Self { db };
        let tx = storage(store.db.transaction())?;
        let n = storage(tx.execute(
            "UPDATE deliveries SET state='unknown' WHERE state='started'",
            [],
        ))?;
        if n > 0 {
            storage(tx.execute("INSERT INTO activity(at,kind,detail) VALUES(?,'error',?)",
                params![now(),"지난 실행에서 전송 결과를 확인하지 못했습니다. 중복 방지를 위해 다시 보내지 않습니다."]))?;
        }
        storage(tx.commit())?;
        Ok((store, data))
    }

    pub fn commit(
        &mut self,
        data: &mut Data,
        entries: &[Entry],
        claim: Option<&Delivery>,
    ) -> Result<bool, String> {
        let tx = storage(
            self.db
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate),
        )?;
        let at = now();
        let mut reserved = false;
        if let Some(job) = claim {
            for reset in &job.resets {
                reserved |= storage(tx.execute(
                    "INSERT OR IGNORE INTO deliveries(service,account,period,deadline,state,created) VALUES(?,?,?,?,'started',?)",
                    params![job.service.id(),job.account,reset.period.seconds(),reset.at,at]))?==1;
            }
            // Consume one-shot permission atomically with the unique claim.
            // After a crash only an explicit re-enable may send the saved text.
            let rule = data.settings.services.get_mut(job.service);
            if reserved && rule.forget_after_send {
                rule.auto_send = false;
            }
        }
        let raw = serde_json::to_string(data).map_err(|_| STORAGE_ERROR)?;
        storage(tx.execute(
            "INSERT OR REPLACE INTO app_state(id,data) VALUES(1,?)",
            [raw],
        ))?;
        for entry in entries {
            storage(tx.execute(
                "INSERT INTO activity(at,service,kind,detail) VALUES(?,?,?,?)",
                params![at, entry.service.map(Service::id), entry.kind, entry.detail],
            ))?;
        }
        storage(tx.execute("DELETE FROM activity WHERE id <= (SELECT id FROM activity ORDER BY id DESC LIMIT 1 OFFSET 500)",[]))?;
        storage(tx.execute(
            "DELETE FROM deliveries WHERE created < ?",
            [at - 90 * 86400],
        ))?;
        storage(tx.commit())?;
        if entries.iter().any(|a| a.kind == "settings") {
            self.truncate_journal();
        }
        Ok(reserved)
    }

    pub fn prepare(&self, base: &Path) -> Result<PrivateRun, String> {
        let run = PrivateRun::create(base).map_err(|_| CLEANUP_WARNING)?;
        if let Err(e) = storage(
            self.db
                .execute("INSERT INTO cleanup(id,proof) VALUES(?,?)", run.receipt()),
        ) {
            let _ = run.cleanup();
            return Err(e);
        }
        Ok(run)
    }
    pub fn cleanup(&self, run: PrivateRun) -> Result<(), String> {
        let id = run.receipt().0.to_owned();
        run.cleanup().map_err(|_| CLEANUP_WARNING)?;
        storage(self.db.execute("DELETE FROM cleanup WHERE id=?", [id]))?;
        Ok(())
    }
    pub fn recover_runs(&self, base: &Path) -> Result<(), String> {
        let receipts: Vec<(String, String)> = {
            let mut stmt = storage(self.db.prepare("SELECT id,proof FROM cleanup"))?;
            let rows = storage(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))))?;
            storage(rows.collect())?
        };
        let mut skipped = false;
        for (id, proof) in receipts {
            match PrivateRun::recover(base, id.clone(), proof) {
                Ok(Some(area)) => {
                    if self.cleanup(area).is_err() {
                        skipped = true;
                    }
                }
                Ok(None) => {
                    storage(self.db.execute("DELETE FROM cleanup WHERE id=?", [id]))?;
                }
                Err(_) => skipped = true,
            }
        }
        if skipped {
            return Err(CLEANUP_WARNING.into());
        }
        Ok(())
    }

    /// macOS may suspend the CLI before Watcher receives its reply. Bound
    /// the next window by the actual claim, not by the time of that reply.
    pub fn claude_dispatch_time(&self, job: &Delivery) -> Result<Option<i64>, String> {
        let [reset] = job.resets.as_slice() else {
            return Ok(None);
        };
        if job.service != Service::Claude || reset.period != crate::model::Period::FiveHour {
            return Ok(None);
        }
        storage(
            self.db
                .query_row(
                    "SELECT created FROM deliveries
             WHERE service=? AND account=? AND period=? AND deadline=? AND state='started'",
                    params![
                        job.service.id(),
                        job.account,
                        reset.period.seconds(),
                        reset.at
                    ],
                    |row| row.get(0),
                )
                .optional(),
        )
    }

    pub fn finish(
        &mut self,
        delivery: &Delivery,
        err: Option<&str>,
        record: bool,
        updated: Option<&Data>,
    ) -> Result<(), String> {
        let tx = storage(self.db.transaction())?;
        for reset in &delivery.resets {
            storage(tx.execute("UPDATE deliveries SET state=? WHERE service=? AND account=? AND period=? AND deadline=? AND state='started'",
                params![if err.is_none(){"sent"}else{"unknown"},delivery.service.id(),delivery.account,reset.period.seconds(),reset.at]))?;
        }
        if record || err.is_some() {
            storage(tx.execute(
                "INSERT INTO activity(at,service,kind,detail) VALUES(?,?,?,?)",
                params![
                    now(),
                    delivery.service.id(),
                    if err.is_none() { "sent" } else { "error" },
                    err.unwrap_or("새 메시지 전송 완료 · 임시 파일 정리됨")
                ],
            ))?;
        }
        if let Some(data) = updated {
            let raw = serde_json::to_string(data).map_err(|_| STORAGE_ERROR)?;
            storage(tx.execute("UPDATE app_state SET data=? WHERE id=1", [raw]))?;
        }
        storage(tx.commit())?;
        if updated.is_some() {
            self.truncate_journal();
        }
        Ok(())
    }
    fn truncate_journal(&self) {
        // Drop superseded message text from the writer's WAL as well as SQLite pages.
        // An external reader can defer the checkpoint until the database closes.
        let _ = self.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
    pub fn history(&self) -> Result<Vec<Activity>, String> {
        let mut stmt =
            storage(self.db.prepare(
                "SELECT id,at,service,kind,detail FROM activity ORDER BY id DESC LIMIT 500",
            ))?;
        let results = storage(stmt.query_map([], |row| {
            let name: Option<String> = row.get(2)?;
            let service = Service::ALL
                .into_iter()
                .find(|s| Some(s.id()) == name.as_deref());
            Ok(Activity {
                id: row.get(0)?,
                at: row.get(1)?,
                service,
                kind: row.get(3)?,
                detail: row.get(4)?,
            })
        }))?;
        storage(results.collect())
    }
    pub fn clear(&self) -> Result<(), String> {
        storage(self.db.execute("DELETE FROM activity", []))?;
        self.truncate_journal();
        Ok(())
    }
}
