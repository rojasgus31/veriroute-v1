//! Provider API keys that survive a gateway restart.
//!
//! Keys entered in the Studio are sealed with ChaCha20-Poly1305 and stored in the gateway
//! database. The sealing key is a random 32-byte file kept beside the database with owner-only
//! permissions, so a copied database file alone does not reveal any key.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use chacha20poly1305::{
    aead::{Aead, Generate, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce,
};
use rusqlite::{params, Connection};

const NONCE_LEN: usize = 12;

pub struct SecretVault {
    key: [u8; 32],
    key_path: std::path::PathBuf,
    store: Mutex<Connection>,
}

/// Reads the sealing key beside the database, or creates it readable by the owner only.
fn load_or_create_key(path: &Path) -> Result<[u8; 32], String> {
    match std::fs::read(path) {
        Ok(existing) => return read_existing_key(path, &existing),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    }
    let key: [u8; 32] = Key::generate()
        .as_slice()
        .try_into()
        .map_err(|_| "key size")?;
    // Write a temp file beside the key, flush it to disk, then link it into place. The key file
    // therefore either does not exist or holds all 32 bytes, even after a crash or a full disk.
    let mut temp_name = path.file_name().unwrap_or_default().to_owned();
    temp_name.push(".tmp");
    let temp = path.with_file_name(temp_name);
    let _ = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = (|| {
        let mut file = options.open(&temp)?;
        file.write_all(&key)?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot create {}: {e}", path.display()));
    }
    // `hard_link` refuses to replace an existing file, so a racing start never loses its key.
    let linked = std::fs::hard_link(&temp, path);
    let _ = std::fs::remove_file(&temp);
    match linked {
        Ok(()) => Ok(key),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing =
                std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            read_existing_key(path, &existing)
        }
        Err(e) => Err(format!("cannot create {}: {e}", path.display())),
    }
}

/// An existing key file must be exactly 32 bytes (never overwritten if not) and owner-only.
fn read_existing_key(path: &Path, bytes: &[u8]) -> Result<[u8; 32], String> {
    let key = <[u8; 32]>::try_from(bytes).map_err(|_| {
        format!(
            "{} is {} bytes, not a 32-byte key file; fix or remove it (saved keys cannot be read without it)",
            path.display(),
            bytes.len()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map_err(|e| format!("cannot inspect {}: {e}", path.display()))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(
                |e| {
                    format!(
                        "{} is readable by other users and cannot be restricted: {e}",
                        path.display()
                    )
                },
            )?;
        }
    }
    Ok(key)
}

impl SecretVault {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let mut key_path = db_path.as_os_str().to_owned();
        key_path.push(".key");
        let key_path = std::path::PathBuf::from(key_path);
        let key = load_or_create_key(&key_path)?;
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS operator_secrets (
                 name TEXT PRIMARY KEY,
                 sealed BLOB NOT NULL
             )",
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            key,
            key_path,
            store: Mutex::new(conn),
        })
    }

    fn cipher(&self) -> ChaCha20Poly1305 {
        ChaCha20Poly1305::new(&Key::from(self.key))
    }

    /// The name is bound in as associated data, so a sealed value can't be moved to another name.
    fn seal(&self, name: &str, value: &str) -> Result<Vec<u8>, String> {
        let nonce = Nonce::generate();
        let sealed = self
            .cipher()
            .encrypt(
                &nonce,
                Payload {
                    msg: value.as_bytes(),
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| "could not seal secret")?;
        let mut out = nonce.as_slice().to_vec();
        out.extend(sealed);
        Ok(out)
    }

    fn open_sealed(&self, name: &str, blob: &[u8]) -> Option<String> {
        if blob.len() <= NONCE_LEN {
            return None;
        }
        let (nonce, sealed) = blob.split_at(NONCE_LEN);
        let nonce = Nonce::try_from(nonce).ok()?;
        let plain = self
            .cipher()
            .decrypt(
                &nonce,
                Payload {
                    msg: sealed,
                    aad: name.as_bytes(),
                },
            )
            .ok()?;
        String::from_utf8(plain).ok()
    }

    /// Stores a secret, or forgets it when the value is empty.
    pub(crate) fn save(&self, name: &str, value: &str) -> Result<(), String> {
        let conn = self.store.lock().map_err(|_| "secret store poisoned")?;
        if value.trim().is_empty() {
            conn.execute(
                "DELETE FROM operator_secrets WHERE name = ?1",
                params![name],
            )
            .map_err(|e| e.to_string())?;
            return Ok(());
        }
        let sealed = self.seal(name, value.trim())?;
        conn.execute(
            "INSERT INTO operator_secrets (name, sealed) VALUES (?1, ?2)
             ON CONFLICT(name) DO UPDATE SET sealed = excluded.sealed",
            params![name, sealed],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Where the sealing key lives, for log messages.
    pub(crate) fn key_path(&self) -> &Path {
        &self.key_path
    }

    /// Every secret that still opens with this key. Anything else is skipped, never an error.
    #[cfg(test)]
    pub(crate) fn load_all(&self) -> Vec<(String, String)> {
        self.load_report().0
    }

    /// The secrets that open, and how many stored rows could not be opened with this key.
    pub(crate) fn load_report(&self) -> (Vec<(String, String)>, usize) {
        let Ok(conn) = self.store.lock() else {
            return (Vec::new(), 0);
        };
        let Ok(mut statement) = conn.prepare("SELECT name, sealed FROM operator_secrets") else {
            return (Vec::new(), 0);
        };
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        });
        let Ok(rows) = rows else {
            return (Vec::new(), 0);
        };
        let mut opened = Vec::new();
        let mut failed = 0;
        for (name, blob) in rows.flatten() {
            match self.open_sealed(&name, &blob) {
                Some(value) => opened.push((name, value)),
                None => failed += 1,
            }
        }
        (opened, failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn vault_in(dir: &tempfile::TempDir) -> (SecretVault, std::path::PathBuf) {
        let db = dir.path().join("gateway.db");
        (SecretVault::open(&db).unwrap(), db)
    }

    #[test]
    fn saved_secrets_come_back_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault
            .save("provider:seed_openrouter_free", "sk-or-secret")
            .unwrap();
        vault.save("OPENROUTER_API_KEY", "other").unwrap();
        drop(vault);
        let reopened = SecretVault::open(&db).unwrap();
        let mut all = reopened.load_all();
        all.sort();
        assert_eq!(
            all,
            vec![
                ("OPENROUTER_API_KEY".to_string(), "other".to_string()),
                (
                    "provider:seed_openrouter_free".to_string(),
                    "sk-or-secret".to_string()
                ),
            ]
        );
    }

    #[test]
    fn an_empty_value_forgets_the_secret() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:p", "secret").unwrap();
        vault.save("provider:p", "").unwrap();
        drop(vault);
        assert!(SecretVault::open(&db).unwrap().load_all().is_empty());
    }

    #[test]
    fn the_database_file_never_contains_the_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault
            .save("provider:p", "sk-or-very-recognisable-secret")
            .unwrap();
        drop(vault);
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "key") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            assert!(
                !bytes.windows(10).any(|w| w == b"recognisab"),
                "plaintext found in {path:?}"
            );
        }
        assert!(db.exists());
    }

    #[test]
    fn the_key_file_is_private_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:p", "secret").unwrap();
        drop(vault);
        let key_path = dir.path().join("gateway.db.key");
        assert_eq!(
            std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let before = std::fs::read(&key_path).unwrap();
        assert_eq!(SecretVault::open(&db).unwrap().load_all().len(), 1);
        assert_eq!(std::fs::read(&key_path).unwrap(), before);
    }

    #[test]
    fn a_different_key_file_cannot_read_the_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:p", "secret").unwrap();
        drop(vault);
        std::fs::write(dir.path().join("gateway.db.key"), [7u8; 32]).unwrap();
        assert!(SecretVault::open(&db).unwrap().load_all().is_empty());
    }

    #[test]
    fn a_key_file_that_is_not_32_bytes_is_an_error_and_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("gateway.db");
        let key_path = dir.path().join("gateway.db.key");
        for bad in [Vec::new(), vec![1u8; 31], vec![1u8; 33]] {
            std::fs::write(&key_path, &bad).unwrap();
            let error = SecretVault::open(&db).err().expect("bad key file rejected");
            assert!(error.contains("32-byte"), "{error}");
            assert_eq!(std::fs::read(&key_path).unwrap(), bad, "never overwritten");
        }
    }

    #[test]
    fn creating_the_key_leaves_no_temp_file_and_a_full_key() {
        let dir = tempfile::tempdir().unwrap();
        let (_vault, _db) = vault_in(&dir);
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.contains(".tmp")), "{names:?}");
        assert_eq!(
            std::fs::read(dir.path().join("gateway.db.key"))
                .unwrap()
                .len(),
            32
        );
    }

    #[test]
    fn undecryptable_rows_are_counted_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:a", "one").unwrap();
        vault.save("provider:b", "two").unwrap();
        drop(vault);
        std::fs::write(dir.path().join("gateway.db.key"), [9u8; 32]).unwrap();
        let reopened = SecretVault::open(&db).unwrap();
        let (opened, failed) = reopened.load_report();
        assert!(opened.is_empty());
        assert_eq!(failed, 2);
    }

    #[test]
    fn a_group_readable_key_file_is_tightened_to_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:p", "secret").unwrap();
        drop(vault);
        let key_path = dir.path().join("gateway.db.key");
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(SecretVault::open(&db).unwrap().load_all().len(), 1);
        assert_eq!(
            std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn a_secret_moved_under_another_name_does_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, db) = vault_in(&dir);
        vault.save("provider:a", "secret").unwrap();
        drop(vault);
        let conn = Connection::open(&db).unwrap();
        conn.execute("UPDATE operator_secrets SET name = 'provider:b'", [])
            .unwrap();
        drop(conn);
        assert!(SecretVault::open(&db).unwrap().load_all().is_empty());
    }
}
