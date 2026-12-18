//! The message-list snapshot noirMail paints before the server answers.
//!
//! Each (account, mailbox) list `mail.list` returned is kept as JSON under
//! noirMail's own cache directory (`$XDG_CACHE_HOME/noirmail/lists`), owner-only.
//! It holds the same summaries the backend already caches; it is untrusted
//! input on the way back and is parsed like a server answer.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde_json::Value;
use sha2_lite::digest;

fn root() -> Option<PathBuf> {
    let dirs = noirmail_core::platform::dirs::AppDirs::discover().ok()?;
    Some(
        dirs.cache
            .join(noirmail_core::platform::dirs::app_directory())
            .join("lists"),
    )
}

fn path_in(root: &Path, account: &str, mailbox: &str) -> PathBuf {
    // The name is a digest: account ids carry '@' and ':' and are never paths.
    root.join(format!("{}.json", digest(&format!("{account}\n{mailbox}"))))
}

const MAX_BYTES: u64 = 16 * 1024 * 1024;

pub fn read(account: &str, mailbox: &str) -> Option<Value> {
    read_in(&root()?, account, mailbox)
}

fn read_in(root: &Path, account: &str, mailbox: &str) -> Option<Value> {
    let path = path_in(root, account, mailbox);
    if fs::metadata(&path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value["messages"].is_array().then_some(value)
}

pub fn write(account: &str, mailbox: &str, value: &Value) {
    if let Some(root) = root() {
        write_in(&root, account, mailbox, value);
    }
}

/// Deletes an account's snapshots (it was removed).
pub fn forget(account: &str) {
    if let Some(root) = root() {
        forget_in(&root, account);
    }
}

fn forget_in(root: &Path, account: &str) {
    for mailbox in crate::model::Mailbox::EVERY {
        let _ = fs::remove_file(path_in(root, account, mailbox.wire()));
    }
}

fn write_in(root: &Path, account: &str, mailbox: &str, value: &Value) {
    let path = path_in(root, account, mailbox);
    let Some(dir) = path.parent() else { return };
    if create_private_dir(dir).is_err() {
        return;
    }
    let snapshot = serde_json::json!({
        "messages": value["messages"],
        "estimate": value["estimate"],
    });
    let Ok(bytes) = serde_json::to_vec(&snapshot) else { return };
    let tmp = path.with_extension("tmp");
    let written = (|| -> std::io::Result<()> {
        // A stale temporary from an interrupted write may be wider; start over.
        let _ = fs::remove_file(&tmp);
        let mut file = open_private(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, &path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)
}

#[cfg(unix)]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn open_private(path: &Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new().write(true).create(true).truncate(true).open(path)
}

/// A tiny FNV-1a name digest; collision resistance is not needed here, only a
/// stable, path-safe file name.
mod sha2_lite {
    pub fn digest(text: &str) -> String {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in text.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{hash:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noirmail-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_snapshot_round_trips_privately_and_keeps_only_the_list() {
        let root = scratch("round").join("lists");
        let answer = json!({"messages": [{"id": "1"}], "estimate": 7, "nextPageToken": "secret-ish"});
        write_in(&root, "imap:a@example.org", "inbox", &answer);
        let back = read_in(&root, "imap:a@example.org", "inbox").unwrap();
        assert_eq!(back, json!({"messages": [{"id": "1"}], "estimate": 7}));
        assert!(read_in(&root, "imap:a@example.org", "sent").is_none(), "per mailbox");
        assert!(read_in(&root, "imap:b@example.org", "inbox").is_none(), "per account");
        write_in(&root, "imap:b@example.org", "inbox", &answer);
        forget_in(&root, "imap:a@example.org");
        assert!(read_in(&root, "imap:a@example.org", "inbox").is_none(), "a removed account leaves nothing");
        assert!(read_in(&root, "imap:b@example.org", "inbox").is_some(), "only its own");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&root), 0o700);
            assert_eq!(mode(&path_in(&root, "imap:b@example.org", "inbox")), 0o600);
        }
        let names: Vec<String> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert!(names.iter().all(|n| !n.contains('@') && !n.contains(':')), "ids never become paths: {names:?}");
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_damaged_or_oversized_snapshot_is_ignored() {
        let root = scratch("bad");
        fs::create_dir_all(&root).unwrap();
        let path = path_in(&root, "acc", "inbox");
        fs::write(&path, b"{not json").unwrap();
        assert!(read_in(&root, "acc", "inbox").is_none());
        fs::write(&path, br#"{"messages": "not a list"}"#).unwrap();
        assert!(read_in(&root, "acc", "inbox").is_none());
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert!(read_in(&root, "acc", "inbox").is_none(), "never read past the cap");
        let _ = fs::remove_dir_all(&root);
    }
}
