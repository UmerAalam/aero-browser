use std::{
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

const KEYRING_SERVICE: &str = "com.aerobrowser.desktop";
const KEYRING_ACCOUNT: &str = "local-data-encryption-key";
const NONCE_SIZE: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub visited_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub created_at: i64,
}

#[derive(Serialize, Deserialize)]
enum StoredRecord {
    History {
        title: String,
        url: String,
        visited_at: i64,
    },
    Bookmark {
        title: String,
        url: String,
        created_at: i64,
    },
}

pub trait BrowserRepository: Send + Sync {
    fn record_visit(&self, title: &str, url: &str) -> Result<(), String>;
    fn history(&self) -> Result<Vec<HistoryEntry>, String>;
    fn bookmarks(&self) -> Result<Vec<Bookmark>, String>;
    fn add_bookmark(&self, title: &str, url: &str) -> Result<Bookmark, String>;
    fn remove_bookmark(&self, id: i64) -> Result<(), String>;
}

pub struct SqliteBrowserRepository {
    connection: Mutex<Connection>,
    cipher: Aes256Gcm,
}

impl SqliteBrowserRepository {
    pub fn open(path: &Path) -> Result<Self, String> {
        let key = load_or_create_key()?;
        let connection = Connection::open(path)
            .map_err(|error| format!("Could not open the local browser database: {error}"))?;
        Self::from_connection(connection, key)
    }

    fn from_connection(connection: Connection, key: [u8; 32]) -> Result<Self, String> {
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| "Could not initialize local data encryption.".to_owned())?;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|error| format!("Could not read the local database version: {error}"))?;
        if version > 2 {
            return Err(format!(
                "The local browser database version {version} is newer than this app supports."
            ));
        }
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS history_records (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    payload BLOB NOT NULL
                );
                CREATE TABLE IF NOT EXISTS bookmark_records (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    payload BLOB NOT NULL
                );",
            )
            .map_err(|error| format!("Could not initialize the local browser database: {error}"))?;
        if version == 1 {
            migrate_legacy_records(&connection, &cipher)?;
        }
        connection
            .pragma_update(None, "user_version", 2)
            .map_err(|error| format!("Could not update the local database version: {error}"))?;

        Ok(Self {
            connection: Mutex::new(connection),
            cipher,
        })
    }

    fn lock_connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.connection
            .lock()
            .map_err(|_| "The local browser database lock is unavailable.".to_owned())
    }

    fn history_records(&self, connection: &Connection) -> Result<Vec<HistoryEntry>, String> {
        let mut statement = connection
            .prepare("SELECT id, payload FROM history_records ORDER BY id DESC LIMIT 500")
            .map_err(|error| format!("Could not read local browser history: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .map_err(|error| format!("Could not read local browser history: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Could not read a history record: {error}"))?;
        rows.into_iter()
            .map(|(id, payload)| {
                let plaintext = decrypt(&self.cipher, &payload)?;
                match serde_json::from_slice(&plaintext)
                    .map_err(|error| format!("A local history record is invalid: {error}"))?
                {
                    StoredRecord::History {
                        title,
                        url,
                        visited_at,
                    } => Ok(HistoryEntry {
                        id,
                        title,
                        url,
                        visited_at,
                    }),
                    StoredRecord::Bookmark { .. } => {
                        Err("A bookmark was found in the history table.".to_owned())
                    }
                }
            })
            .collect()
    }

    fn bookmark_records(&self, connection: &Connection) -> Result<Vec<Bookmark>, String> {
        let mut statement = connection
            .prepare("SELECT id, payload FROM bookmark_records ORDER BY id DESC")
            .map_err(|error| format!("Could not read local bookmarks: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .map_err(|error| format!("Could not read local bookmarks: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Could not read a bookmark: {error}"))?;
        rows.into_iter()
            .map(|(id, payload)| {
                let plaintext = decrypt(&self.cipher, &payload)?;
                match serde_json::from_slice(&plaintext)
                    .map_err(|error| format!("A local bookmark is invalid: {error}"))?
                {
                    StoredRecord::Bookmark {
                        title,
                        url,
                        created_at,
                    } => Ok(Bookmark {
                        id,
                        title,
                        url,
                        created_at,
                    }),
                    StoredRecord::History { .. } => {
                        Err("A history record was found in the bookmark table.".to_owned())
                    }
                }
            })
            .collect()
    }

    fn insert_record(
        &self,
        connection: &Connection,
        table: &str,
        record: &StoredRecord,
    ) -> Result<i64, String> {
        let plaintext = serde_json::to_vec(record)
            .map_err(|error| format!("Could not encode a local browser record: {error}"))?;
        let payload = encrypt(&self.cipher, &plaintext)?;
        connection
            .execute(
                &format!("INSERT INTO {table} (payload) VALUES (?1)"),
                params![payload],
            )
            .map_err(|error| format!("Could not save a local browser record: {error}"))?;
        Ok(connection.last_insert_rowid())
    }
}

impl BrowserRepository for SqliteBrowserRepository {
    fn record_visit(&self, title: &str, url: &str) -> Result<(), String> {
        let connection = self.lock_connection()?;
        self.insert_record(
            &connection,
            "history_records",
            &StoredRecord::History {
                title: title.to_owned(),
                url: url.to_owned(),
                visited_at: unix_time()?,
            },
        )?;
        connection
            .execute(
                "DELETE FROM history_records
                 WHERE id NOT IN (
                    SELECT id FROM history_records ORDER BY id DESC LIMIT 5000
                 )",
                [],
            )
            .map_err(|error| format!("Could not limit local browser history: {error}"))?;
        Ok(())
    }

    fn history(&self) -> Result<Vec<HistoryEntry>, String> {
        let connection = self.lock_connection()?;
        self.history_records(&connection)
    }

    fn bookmarks(&self) -> Result<Vec<Bookmark>, String> {
        let connection = self.lock_connection()?;
        self.bookmark_records(&connection)
    }

    fn add_bookmark(&self, title: &str, url: &str) -> Result<Bookmark, String> {
        let connection = self.lock_connection()?;
        if let Some(existing) = self
            .bookmark_records(&connection)?
            .into_iter()
            .find(|bookmark| bookmark.url == url)
        {
            return Ok(existing);
        }

        let created_at = unix_time()?;
        let record = StoredRecord::Bookmark {
            title: title.to_owned(),
            url: url.to_owned(),
            created_at,
        };
        let id = self.insert_record(&connection, "bookmark_records", &record)?;
        Ok(Bookmark {
            id,
            title: title.to_owned(),
            url: url.to_owned(),
            created_at,
        })
    }

    fn remove_bookmark(&self, id: i64) -> Result<(), String> {
        let connection = self.lock_connection()?;
        let exists = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bookmark_records WHERE id = ?1)",
                params![id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| format!("Could not find the bookmark: {error}"))?;
        if !exists {
            return Err("That bookmark no longer exists.".to_owned());
        }
        connection
            .execute("DELETE FROM bookmark_records WHERE id = ?1", params![id])
            .map_err(|error| format!("Could not remove the bookmark: {error}"))?;
        Ok(())
    }
}

fn migrate_legacy_records(connection: &Connection, cipher: &Aes256Gcm) -> Result<(), String> {
    let has_legacy_table = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'encrypted_records')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| format!("Could not inspect the previous local database: {error}"))?;
    if !has_legacy_table {
        return Ok(());
    }

    let mut statement = connection
        .prepare("SELECT id, payload FROM encrypted_records ORDER BY id")
        .map_err(|error| format!("Could not migrate local browser records: {error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|error| format!("Could not migrate local browser records: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Could not read a previous browser record: {error}"))?;
    drop(statement);

    for (id, payload) in rows {
        let plaintext = decrypt(cipher, &payload)?;
        let record: StoredRecord = serde_json::from_slice(&plaintext)
            .map_err(|error| format!("A previous browser record is invalid: {error}"))?;
        let table = match record {
            StoredRecord::History { .. } => "history_records",
            StoredRecord::Bookmark { .. } => "bookmark_records",
        };
        connection
            .execute(
                &format!("INSERT OR IGNORE INTO {table} (id, payload) VALUES (?1, ?2)"),
                params![id, payload],
            )
            .map_err(|error| format!("Could not migrate a browser record: {error}"))?;
    }

    connection
        .execute("DROP TABLE encrypted_records", [])
        .map_err(|error| format!("Could not finish the local database migration: {error}"))?;
    Ok(())
}

fn encrypt(cipher: &Aes256Gcm, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce = [0_u8; NONCE_SIZE];
    getrandom::fill(&mut nonce)
        .map_err(|error| format!("Could not create a secure storage nonce: {error}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .map_err(|_| "Could not encrypt a local browser record.".to_owned())?;
    let mut payload = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
    payload.extend_from_slice(&nonce);
    payload.extend_from_slice(&ciphertext);
    Ok(payload)
}

fn decrypt(cipher: &Aes256Gcm, payload: &[u8]) -> Result<Vec<u8>, String> {
    if payload.len() <= NONCE_SIZE {
        return Err("A local browser record is incomplete.".to_owned());
    }
    cipher
        .decrypt(
            Nonce::from_slice(&payload[..NONCE_SIZE]),
            &payload[NONCE_SIZE..],
        )
        .map_err(|_| "A local browser record failed its integrity check.".to_owned())
}

fn unix_time() -> Result<i64, String> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("The system clock is before the Unix epoch: {error}"))?
        .as_secs();
    i64::try_from(seconds).map_err(|error| format!("The system time is out of range: {error}"))
}

#[cfg(target_os = "windows")]
fn load_or_create_key() -> Result<[u8; 32], String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|error| format!("Could not access the Windows credential store: {error}"))?;
    match entry.get_password() {
        Ok(encoded_key) => {
            let bytes = STANDARD
                .decode(encoded_key)
                .map_err(|error| format!("The stored encryption key is invalid: {error}"))?;
            bytes
                .try_into()
                .map_err(|_| "The stored encryption key has an invalid length.".to_owned())
        }
        Err(keyring::Error::NoEntry) => {
            let mut key = [0_u8; 32];
            getrandom::fill(&mut key)
                .map_err(|error| format!("Could not create a secure storage key: {error}"))?;
            entry.set_password(&STANDARD.encode(key)).map_err(|error| {
                format!("Could not protect the storage key in Windows: {error}")
            })?;
            Ok(key)
        }
        Err(error) => Err(format!(
            "Could not read the encryption key from the Windows credential store: {error}"
        )),
    }
}

#[cfg(not(target_os = "windows"))]
fn load_or_create_key() -> Result<[u8; 32], String> {
    Err("Encrypted local storage is currently implemented for Windows only.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_records_round_trip_and_reject_tampering() {
        let cipher = Aes256Gcm::new_from_slice(&[42_u8; 32]).unwrap();
        let original = b"private browser data";
        let mut payload = encrypt(&cipher, original).unwrap();

        assert_eq!(decrypt(&cipher, &payload).unwrap(), original);

        let last_byte = payload.len() - 1;
        payload[last_byte] ^= 0x01;
        assert!(decrypt(&cipher, &payload).is_err());
    }

    #[test]
    fn sqlite_repository_stores_and_removes_bookmarks() {
        let repository = SqliteBrowserRepository::from_connection(
            Connection::open_in_memory().unwrap(),
            [7_u8; 32],
        )
        .unwrap();

        repository
            .record_visit("Example", "https://example.com")
            .unwrap();
        let bookmark = repository
            .add_bookmark("Example", "https://example.com")
            .unwrap();
        assert_eq!(repository.history().unwrap().len(), 1);
        assert_eq!(repository.bookmarks().unwrap(), vec![bookmark.clone()]);

        repository.remove_bookmark(bookmark.id).unwrap();
        assert!(repository.bookmarks().unwrap().is_empty());
    }

    #[test]
    fn history_retention_does_not_remove_bookmarks() {
        let repository = SqliteBrowserRepository::from_connection(
            Connection::open_in_memory().unwrap(),
            [9_u8; 32],
        )
        .unwrap();
        let bookmark = repository
            .add_bookmark("Saved", "https://saved.example")
            .unwrap();

        for index in 0..5001 {
            repository
                .record_visit("Visited", &format!("https://visited.example/{index}"))
                .unwrap();
        }

        let history = repository.history().unwrap();
        assert_eq!(history.len(), 500);
        assert_eq!(history[0].url, "https://visited.example/5000");
        assert_eq!(repository.bookmarks().unwrap(), vec![bookmark]);
    }

    #[test]
    fn legacy_encrypted_records_migrate_to_typed_tables() {
        let key = [11_u8; 32];
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE encrypted_records (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    payload BLOB NOT NULL
                );
                PRAGMA user_version = 1;",
            )
            .unwrap();
        let history = serde_json::to_vec(&StoredRecord::History {
            title: "Old page".to_owned(),
            url: "https://old.example".to_owned(),
            visited_at: 1,
        })
        .unwrap();
        let bookmark = serde_json::to_vec(&StoredRecord::Bookmark {
            title: "Saved".to_owned(),
            url: "https://saved.example".to_owned(),
            created_at: 2,
        })
        .unwrap();
        connection
            .execute(
                "INSERT INTO encrypted_records (payload) VALUES (?1), (?2)",
                params![
                    encrypt(&cipher, &history).unwrap(),
                    encrypt(&cipher, &bookmark).unwrap()
                ],
            )
            .unwrap();

        let repository = SqliteBrowserRepository::from_connection(connection, key).unwrap();

        assert_eq!(repository.history().unwrap()[0].url, "https://old.example");
        assert_eq!(
            repository.bookmarks().unwrap()[0].url,
            "https://saved.example"
        );
    }
}
