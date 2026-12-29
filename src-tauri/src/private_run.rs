//! A run never owns the user's CLI home or any previous directory. Only an
//! exclusive random directory, its live handle and an independent receipt
//! written into SQLite authorize cleanup. A receipt never contains a path.
use same_file::Handle;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const CLEANUP_WARNING: &str =
    "전송 임시 폴더의 소유권 또는 잠금 상태를 확인하지 못해 정리를 보류했습니다.";
const MARKER: &str = ".watcher-owner";
const CHILDREN: [&str; 4] = ["work", "tmp", "logs", "db"];

#[derive(Serialize, Deserialize)]
struct Receipt {
    nonce: String,
    root: String,
    children: [String; 4],
}

pub struct PrivateRun {
    id: String,
    proof: String,
    parent: PathBuf,
    handle: Handle,
}

fn reject() -> io::Error {
    io::Error::other("Unverified Watcher run directory")
}

fn plain(path: &Path, dir: bool) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if (dir && !meta.is_dir()) || (!dir && !meta.is_file()) || meta.is_symlink() {
        return Err(reject());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(reject());
        } // Junction/reparse point
    }
    Ok(meta)
}
fn fingerprint(meta: &fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", meta.dev(), meta.ino())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.creation_time().to_string()
    }
}
fn verified_parent(base: &Path) -> io::Result<PathBuf> {
    plain(base, true)?;
    let parent = base.join("deliveries");
    plain(&parent, true)?;
    Ok(parent)
}

impl PrivateRun {
    pub fn create(base: &Path) -> io::Result<Self> {
        let parent = verified_parent(base)?;
        let id = Uuid::new_v4().simple().to_string();
        let dir = parent.join(&id);
        // create_dir_all would allow reusing someone else's folder.
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
        }
        #[cfg(windows)]
        fs::create_dir(&dir)?;
        let handle = Handle::from_path(&dir)?;
        let nonce = Uuid::new_v4().simple().to_string();
        let mut marker = fs::File::create_new(dir.join(MARKER))?;
        marker.write_all(nonce.as_bytes())?;
        marker.sync_all()?;
        let mut receipt = Receipt {
            nonce,
            root: fingerprint(&plain(&dir, true)?),
            children: Default::default(),
        };
        for (i, sub) in CHILDREN.iter().enumerate() {
            fs::create_dir(dir.join(sub))?;
            receipt.children[i] = fingerprint(&plain(&dir.join(sub), true)?);
        }
        let proof = serde_json::to_string(&receipt).map_err(|_| reject())?;
        Ok(Self {
            id,
            proof,
            parent,
            handle,
        })
    }
    pub fn receipt(&self) -> (&str, &str) {
        (&self.id, &self.proof)
    }
    pub fn root(&self) -> PathBuf {
        self.parent.join(&self.id)
    }
    pub fn recover(base: &Path, id: String, proof: String) -> io::Result<Option<Self>> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(reject());
        }
        let parent = verified_parent(base)?;
        let dir = parent.join(&id);
        match plain(&dir, true) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
            _ => {}
        }
        let handle = Handle::from_path(&dir)?;
        let run = Self {
            id,
            proof,
            parent,
            handle,
        };
        run.verify(true)?;
        Ok(Some(run))
    }
    fn verify(&self, allow_missing: bool) -> io::Result<()> {
        let dir = self.root();
        plain(&self.parent, true)?;
        let meta = plain(&dir, true)?;
        if Handle::from_path(&dir)? != self.handle || self.proof.len() > 1024 {
            return Err(reject());
        }
        let receipt: Receipt = serde_json::from_str(&self.proof).map_err(|_| reject())?;
        let marker = dir.join(MARKER);
        let mark = plain(&marker, false)?;
        if receipt.root != fingerprint(&meta)
            || receipt.nonce.len() != 32
            || !receipt.nonce.bytes().all(|b| b.is_ascii_hexdigit())
            || mark.len() != 32
            || fs::read_to_string(marker)? != receipt.nonce
        {
            return Err(reject());
        }
        // Only these four newly-created subtrees can be owned. Unknown files, a
        // replaced subfolder, symlink or a junction at this level stop cleanup.
        for entry in fs::read_dir(&dir)? {
            let name = entry?.file_name();
            if name != MARKER && !CHILDREN.iter().any(|n| name == *n) {
                return Err(reject());
            }
        }
        for (i, sub) in CHILDREN.iter().enumerate() {
            match plain(&dir.join(sub), true) {
                Ok(child) if fingerprint(&child) == receipt.children[i] => {}
                Err(e) if allow_missing && e.kind() == io::ErrorKind::NotFound => {}
                _ => return Err(reject()),
            }
        }
        Ok(())
    }

    pub fn ready(&self) -> io::Result<()> {
        self.verify(false)
    }

    pub fn cleanup(self) -> io::Result<()> {
        let root = self.root();
        self.verify(true)?;
        let meta = plain(&root, true)?;
        for sub in CHILDREN {
            let path = root.join(sub);
            if path.try_exists()? {
                check_tree(&path, &meta)?;
            }
        }
        // std::fs removes nested symlinks themselves, never their targets.
        // Keep the marker until the contents are gone so a locked file is retryable.
        for sub in CHILDREN {
            self.verify(true)?;
            let path = root.join(sub);
            if path.try_exists()? {
                fs::remove_dir_all(path)?;
            }
        }
        self.verify(true)?;
        fs::remove_file(root.join(MARKER))?;
        drop(self.handle);
        fs::remove_dir(root)
    }
}

// Refuse nested mount points, junctions and unexpected special files.
// Walk iteratively, always using symlink_metadata. No link targets are traversed.
fn check_tree(path: &Path, root: &fs::Metadata) -> io::Result<()> {
    let mut dirs = vec![path.to_owned()];
    while let Some(dir) = dirs.pop() {
        let meta = plain(&dir, true)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.dev() != root.dev() {
                return Err(reject());
            }
        }
        #[cfg(windows)]
        {
            let _ = (root, meta);
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let sub = entry.path();
            let m = fs::symlink_metadata(&sub)?;
            // Moving an older file into a run must not make it ours. A hard link
            // is safe to unlink on Unix if the original still exists elsewhere.
            if let (Ok(created), Ok(started)) = (m.created(), root.created()) {
                if created < started {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        if m.is_file() && m.nlink() > 1 {
                            continue;
                        }
                    }
                    return Err(reject());
                }
            }
            if m.is_symlink() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(reject());
                }
            }
            if m.is_dir() {
                dirs.push(sub);
            } else if !m.is_file() {
                // A CLI may leave an IPC socket in its private temp area.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::FileTypeExt;
                    if m.file_type().is_socket() || m.file_type().is_fifo() {
                        continue;
                    }
                }
                return Err(reject());
            }
        }
    }
    Ok(())
}
