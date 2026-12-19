//! Encrypted storage for hosts, keys and known host keys.
//!
//! One file, XChaCha20-Poly1305. The file key lives in the system keychain on
//! macOS and Windows, and in the app's private directory on Android.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::Rng;
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 5] = b"TLUS1";
const NONCE_LEN: usize = 24;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub label: String,
    pub address: String,
    pub port: u16,
    pub username: String,
    #[serde(default)]
    pub group: String,
    pub key_id: Option<String>,
    pub password: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoredKey {
    pub id: String,
    pub name: String,
    /// Unencrypted OpenSSH PEM: the vault itself is what protects it.
    pub private: String,
    pub created: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    pub address: String,
    pub port: u16,
    pub algorithm: String,
    pub key: String,
    pub fingerprint: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Data {
    #[serde(default)]
    pub hosts: Vec<Host>,
    #[serde(default)]
    pub keys: Vec<StoredKey>,
    #[serde(default)]
    pub known: Vec<KnownHost>,
}

pub struct Vault {
    path: PathBuf,
    key: [u8; 32],
    pub data: Data,
}

impl Vault {
    /// Opens the vault in `dir`, creating it on first start. If the file is
    /// there but cannot be read, this fails and leaves the file alone.
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("Не удалось создать {}: {e}", dir.display()))?;
        let path = dir.join("vault.bin");
        let exists = path.exists();
        let key = match load_key(dir)? {
            Some(key) => key,
            None if exists => {
                return Err("Ключ шифрования не найден, хранилище открыть нельзя. Файл vault.bin не изменён.".into());
            }
            None => {
                let mut key = [0u8; 32];
                rand::rng().fill_bytes(&mut key);
                store_key(dir, &key)?;
                key
            }
        };
        Self::open_with_key(path, key)
    }

    pub fn open_with_key(path: PathBuf, key: [u8; 32]) -> Result<Self, String> {
        let data = match fs::read(&path) {
            Ok(raw) => decrypt(&key, &raw)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(e) => return Err(format!("Не удалось прочитать хранилище: {e}")),
        };
        Ok(Self { path, key, data })
    }

    /// Applies `change` and writes the result. If writing fails, memory goes
    /// back to what is on disk.
    pub fn update<T>(&mut self, change: impl FnOnce(&mut Data) -> Result<T, String>) -> Result<T, String> {
        let before = serde_json::to_vec(&self.data).map_err(|e| e.to_string())?;
        let result = change(&mut self.data).and_then(|value| self.save().map(|_| value));
        if result.is_err() {
            self.data = serde_json::from_slice(&before).map_err(|e| e.to_string())?;
        }
        result
    }

    fn save(&self) -> Result<(), String> {
        let plain = serde_json::to_vec(&self.data).map_err(|e| e.to_string())?;
        let mut nonce = [0u8; NONCE_LEN];
        rand::rng().fill_bytes(&mut nonce);
        let sealed = XChaCha20Poly1305::new((&self.key).into())
            .encrypt(XNonce::from_slice(&nonce), plain.as_slice())
            .map_err(|_| "Не удалось зашифровать хранилище".to_string())?;
        let mut out = Vec::with_capacity(MAGIC.len() + NONCE_LEN + sealed.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);

        let tmp = self.path.with_extension("tmp");
        let _ = fs::remove_file(&tmp);
        write_private(&tmp, &out)
            .and_then(|_| fs::rename(&tmp, &self.path))
            .map_err(|e| format!("Не удалось сохранить хранилище: {e}"))
    }
}

fn decrypt(key: &[u8; 32], raw: &[u8]) -> Result<Data, String> {
    let body = raw
        .strip_prefix(MAGIC.as_slice())
        .filter(|b| b.len() > NONCE_LEN)
        .ok_or("Файл хранилища повреждён")?;
    let (nonce, sealed) = body.split_at(NONCE_LEN);
    let plain = XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), sealed)
        .map_err(|_| "Хранилище повреждено или зашифровано другим ключом")?;
    serde_json::from_slice(&plain).map_err(|e| format!("Файл хранилища повреждён: {e}"))
}

/// Creates a new file readable by the owner only. Fails if it exists.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Release desktop builds use the system keychain. Debug builds and Android
/// use a file next to the vault (on Android that directory is sandboxed).
#[cfg(all(any(target_os = "macos", windows), not(debug_assertions)))]
mod key_store {
    use std::path::Path;

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new("net.delosss.terminalus", "vault-key").map_err(|e| e.to_string())
    }

    pub fn load(_: &Path) -> Result<Option<Vec<u8>>, String> {
        match entry()?.get_secret() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("Нет доступа к системному хранилищу ключей: {e}")),
        }
    }

    pub fn store(_: &Path, key: &[u8]) -> Result<(), String> {
        entry()?
            .set_secret(key)
            .map_err(|e| format!("Нет доступа к системному хранилищу ключей: {e}"))
    }
}

#[cfg(not(all(any(target_os = "macos", windows), not(debug_assertions))))]
mod key_store {
    use std::path::Path;

    pub fn load(dir: &Path) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(dir.join("vault.key")) {
            Ok(key) => Ok(Some(key)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Не удалось прочитать ключ хранилища: {e}")),
        }
    }

    pub fn store(dir: &Path, key: &[u8]) -> Result<(), String> {
        super::write_private(&dir.join("vault.key"), key)
            .map_err(|e| format!("Не удалось сохранить ключ хранилища: {e}"))
    }
}

fn load_key(dir: &Path) -> Result<Option<[u8; 32]>, String> {
    key_store::load(dir)?
        .map(|k| k.try_into().map_err(|_| "Ключ хранилища повреждён".to_string()))
        .transpose()
}

fn store_key(dir: &Path, key: &[u8; 32]) -> Result<(), String> {
    key_store::store(dir, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Host {
        Host {
            id: "1".into(),
            label: "nas".into(),
            address: "10.0.0.1".into(),
            port: 22,
            username: "root".into(),
            group: String::new(),
            key_id: None,
            password: Some("s3cret-password".into()),
        }
    }

    #[test]
    fn roundtrip_is_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open(dir.path()).unwrap();
        v.update(|d| Ok(d.hosts.push(host()))).unwrap();
        let raw = fs::read(dir.path().join("vault.bin")).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"s3cret"));
        assert_eq!(Vault::open(dir.path()).unwrap().data.hosts, vec![host()]);
    }

    #[test]
    fn wrong_or_missing_key_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open(dir.path()).unwrap();
        v.update(|d| Ok(d.hosts.push(host()))).unwrap();
        let path = dir.path().join("vault.bin");
        let raw = fs::read(&path).unwrap();
        assert!(Vault::open_with_key(path.clone(), [7; 32]).is_err());
        fs::remove_file(dir.path().join("vault.key")).unwrap();
        assert!(Vault::open(dir.path()).is_err());
        assert_eq!(fs::read(&path).unwrap(), raw);
    }

    #[test]
    fn failed_change_is_rolled_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open(dir.path()).unwrap();
        let r: Result<(), _> = v.update(|d| {
            d.hosts.push(host());
            Err("no".into())
        });
        assert!(r.is_err() && v.data.hosts.is_empty());
    }
}
