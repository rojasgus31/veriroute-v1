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
    store: Mutex<Connection>,
}

/// Reads the sealing key beside the database, or creates it readable by the owner only.
fn load_or_create_key(path: &Path) -> Result<[u8; 32], String> {
    if let Ok(existing) = std::fs::read(path) {
        return <[u8; 32]>::try_from(existing.as_slice())
            .map_err(|_| format!("{} is not a 32-byte key file", path.display()));
    }
    let key: [u8; 32] = Key::generate()
        .as_slice()
        .try_into()
        .map_err(|_| "key size")?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    file.write_all(&key).map_err(|e| e.to_string())?;
    Ok(key)
}

impl SecretVault {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let mut key_path = db_path.as_os_str().to_owned();
        key_path.push(".key");
        let key = load_or_create_key(Path::new(&key_path))?;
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

    /// Every secret that still opens with this key. Anything else is skipped, never an error.
    pub(crate) fn load_all(&self) -> Vec<(String, String)> {
        let Ok(conn) = self.store.lock() else {
            return Vec::new();
        };
        let Ok(mut statement) = conn.prepare("SELECT name, sealed FROM operator_secrets") else {
            return Vec::new();
        };
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        });
        let Ok(rows) = rows else { return Vec::new() };
        rows.flatten()
            .filter_map(|(name, blob)| self.open_sealed(&name, &blob).map(|value| (name, value)))
            .collect()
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
