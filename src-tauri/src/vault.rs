//! Encrypted storage for hosts, keys and known host keys.
//!
//! One file, XChaCha20-Poly1305. Its key is the file `vault.key` next to it, so
//! the folder can be moved as a whole: whoever has the folder has the secrets.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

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

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Data {
    #[serde(default)]
    pub hosts: Vec<Host>,
    #[serde(default)]
    pub keys: Vec<StoredKey>,
    #[serde(default)]
    pub known: Vec<KnownHost>,
    /// When each record was last changed or deleted, for sync. None: before
    /// these were kept.
    #[serde(default)]
    pub stamps: Stamps,
    #[serde(default)]
    pub sync: Option<Sync>,
}

/// Milliseconds since 1970 by `Record::key`. A stamp without a record means
/// the record was deleted.
pub type Stamps = BTreeMap<String, u64>;

/// Where this device syncs to. Never leaves the device.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sync {
    pub host_id: String,
    pub salt: [u8; 16],
    /// Made from the sync password, which is not kept.
    pub key: [u8; 32],
    /// Names this device's temporary file on the server.
    pub device: String,
    pub last: u64,
}

pub trait Record: Clone + PartialEq {
    fn key(&self) -> String;
}

impl Record for Host {
    fn key(&self) -> String {
        format!("host:{}", self.id)
    }
}

impl Record for StoredKey {
    fn key(&self) -> String {
        format!("key:{}", self.id)
    }
}

impl Record for KnownHost {
    fn key(&self) -> String {
        format!("known:{}:{}", self.port, self.address)
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Later than the previous change even if this device's clock is behind.
fn touch(stamps: &mut Stamps, key: String) {
    let stamp = stamps.entry(key).or_default();
    *stamp = now().max(*stamp + 1);
}

/// Stamps what differs between the two lists; says whether anything does.
fn stamp<T: Record>(before: &[T], after: &[T], stamps: &mut Stamps) -> bool {
    let changed = after.iter().filter(|a| !before.contains(a)).map(T::key);
    let deleted = before.iter().map(T::key).filter(|k| !after.iter().any(|a| &a.key() == k));
    let keys: Vec<_> = changed.chain(deleted).collect();
    let any = !keys.is_empty();
    keys.into_iter().for_each(|key| touch(stamps, key));
    any
}

pub struct Vault {
    path: PathBuf,
    key: [u8; 32],
    pub data: Data,
    /// Called after a change made on this device.
    pub on_change: Option<Box<dyn Fn() + Send>>,
}

impl Vault {
    /// Opens the vault in `dir`, creating it on first start. If the file is
    /// there but cannot be read, this fails and leaves the file alone.
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let path = dir.join("vault.bin");
        let exists = path.exists();
        let key = match load_key(dir)? {
            Some(key) => key,
            None if exists => {
                // Up to 0.3.0 desktop builds kept the key in the system keychain.
                if let Some(key) = legacy_key()? {
                    let vault = Self::open_with_key(path, key)?;
                    store_key(dir, &key)?;
                    return Ok(vault);
                }
                return Err("The encryption key is missing, so the vault cannot be opened. vault.bin was not changed.".into());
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
            Err(e) => return Err(format!("Could not read the vault: {e}")),
        };
        Ok(Self { path, key, data, on_change: None })
    }

    /// Applies a change made on this device and writes the result. If that
    /// fails, memory goes back to what is on disk.
    pub fn update<T>(&mut self, change: impl FnOnce(&mut Data) -> Result<T, String>) -> Result<T, String> {
        let mut changed = false;
        let value = self.write(|data| {
            let before = data.clone();
            let value = change(data)?;
            let stamps = &mut data.stamps;
            changed = stamp(&before.hosts, &data.hosts, stamps)
                | stamp(&before.keys, &data.keys, stamps)
                | stamp(&before.known, &data.known, stamps);
            Ok(value)
        })?;
        if changed {
            self.notify();
        }
        Ok(value)
    }

    /// Stamps something that is synced but stored elsewhere.
    pub fn touch(&mut self, key: &str) -> Result<(), String> {
        self.write(|data| Ok(touch(&mut data.stamps, key.into())))?;
        self.notify();
        Ok(())
    }

    /// Like `update`, for what is not a change to sync.
    pub fn write<T>(&mut self, change: impl FnOnce(&mut Data) -> Result<T, String>) -> Result<T, String> {
        let before = self.data.clone();
        let result = change(&mut self.data).and_then(|value| self.save().map(|_| value));
        if result.is_err() {
            self.data = before;
        }
        result
    }

    pub fn notify(&self) {
        if let Some(on_change) = &self.on_change {
            on_change();
        }
    }

    fn save(&self) -> Result<(), String> {
        let plain = serde_json::to_vec(&self.data).map_err(|e| e.to_string())?;
        let mut nonce = [0u8; NONCE_LEN];
        rand::rng().fill_bytes(&mut nonce);
        let sealed = XChaCha20Poly1305::new((&self.key).into())
            .encrypt(XNonce::from_slice(&nonce), plain.as_slice())
            .map_err(|_| "Could not encrypt the vault".to_string())?;
        let mut out = Vec::with_capacity(MAGIC.len() + NONCE_LEN + sealed.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);

        let tmp = self.path.with_extension("tmp");
        let _ = fs::remove_file(&tmp);
        write_private(&tmp, &out)
            .and_then(|_| fs::rename(&tmp, &self.path))
            .map_err(|e| format!("Could not save the vault: {e}"))
    }
}

fn decrypt(key: &[u8; 32], raw: &[u8]) -> Result<Data, String> {
    let body = raw
        .strip_prefix(MAGIC.as_slice())
        .filter(|b| b.len() > NONCE_LEN)
        .ok_or("The vault file is damaged")?;
    let (nonce, sealed) = body.split_at(NONCE_LEN);
    let plain = XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), sealed)
        .map_err(|_| "The vault is damaged or encrypted with another key")?;
    serde_json::from_slice(&plain).map_err(|e| format!("The vault file is damaged: {e}"))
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

fn to_key(raw: Vec<u8>) -> Result<[u8; 32], String> {
    raw.try_into().map_err(|_| "The vault key is damaged".to_string())
}

fn load_key(dir: &Path) -> Result<Option<[u8; 32]>, String> {
    match fs::read(dir.join("vault.key")) {
        Ok(raw) => to_key(raw).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read the vault key: {e}")),
    }
}

fn store_key(dir: &Path, key: &[u8; 32]) -> Result<(), String> {
    let tmp = dir.join("vault.key.tmp");
    let _ = fs::remove_file(&tmp);
    write_private(&tmp, key)
        .and_then(|_| fs::rename(&tmp, dir.join("vault.key")))
        .map_err(|e| format!("Could not save the vault key: {e}"))
}

#[cfg(all(any(target_os = "macos", windows), not(test)))]
fn legacy_key() -> Result<Option<[u8; 32]>, String> {
    let entry = keyring::Entry::new("net.delosss.terminalus", "vault-key").map_err(|e| e.to_string())?;
    match entry.get_secret() {
        Ok(raw) => to_key(raw).map(Some),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("No access to the system keychain: {e}")),
    }
}

#[cfg(all(not(any(target_os = "macos", windows)), not(test)))]
fn legacy_key() -> Result<Option<[u8; 32]>, String> {
    Ok(None)
}

#[cfg(test)]
thread_local!(static LEGACY: std::cell::Cell<Option<[u8; 32]>> = const { std::cell::Cell::new(None) });
#[cfg(test)]
fn legacy_key() -> Result<Option<[u8; 32]>, String> {
    Ok(LEGACY.get())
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
    fn key_moves_from_the_keychain_into_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open_with_key(dir.path().join("vault.bin"), [9; 32]).unwrap();
        v.update(|d| Ok(d.hosts.push(host()))).unwrap();

        // A key that does not fit is not kept.
        LEGACY.set(Some([7; 32]));
        assert!(Vault::open(dir.path()).is_err());
        assert!(!dir.path().join("vault.key").exists());

        LEGACY.set(Some([9; 32]));
        assert_eq!(Vault::open(dir.path()).unwrap().data.hosts, vec![host()]);
        LEGACY.set(None);
        assert_eq!(Vault::open(dir.path()).unwrap().data.hosts, vec![host()]);
    }

    #[test]
    fn folder_can_be_moved() {
        let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        Vault::open(old.path()).unwrap().update(|d| Ok(d.hosts.push(host()))).unwrap();
        for file in ["vault.bin", "vault.key"] {
            fs::copy(old.path().join(file), new.path().join(file)).unwrap();
        }
        assert_eq!(Vault::open(new.path()).unwrap().data.hosts, vec![host()]);
    }

    #[test]
    fn changes_are_stamped() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::open(dir.path()).unwrap();
        v.update(|d| Ok(d.hosts.push(host()))).unwrap();
        let first = v.data.stamps["host:1"];
        v.update(|_| Ok(())).unwrap();
        assert_eq!(v.data.stamps["host:1"], first);
        // The clock went back, but this is still the later change.
        v.data.stamps.insert("host:1".into(), u64::MAX - 5);
        v.update(|d| Ok(d.hosts[0].label = "x".into())).unwrap();
        assert_eq!(v.data.stamps["host:1"], u64::MAX - 4);
        v.update(|d| Ok(d.hosts.clear())).unwrap();
        assert_eq!(Vault::open(dir.path()).unwrap().data.stamps["host:1"], u64::MAX - 3);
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
