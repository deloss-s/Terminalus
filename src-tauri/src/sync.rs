//! Sync between devices through one encrypted file on the user's own server.
//!
//! Each sync downloads the file, merges it with the vault record by record
//! (the later change wins, deletions included) and uploads the result if it
//! differs. The server only ever sees ciphertext.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload as Sealed};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::Rng;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error;
use russh_sftp::protocol::{FileAttributes, OpenFlags, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::settings::{self, Settings};
use crate::sftp::explain;
use crate::ssh::{Event, SharedVault, Ui};
use crate::vault::{Data, Host, KnownHost, Record, Stamps, StoredKey, Sync, now};

/// Relative to the folder SFTP starts in: the user's home.
const DIR: &str = ".terminalus";
const FILE: &str = ".terminalus/sync.bin";
pub const MAX_SIZE: u64 = 32 << 20;
const QUIET_TIMEOUT: Duration = Duration::from_secs(60);
/// Other devices may replace the file while this one works on it.
const ATTEMPTS: usize = 5;

const MAGIC: &[u8; 5] = b"TLSY1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const VERSION: u32 = 1;

/// The stamp of the order of groups and hosts, kept in settings.json.
pub const LAYOUT: &str = "layout";

#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
pub struct Layout {
    groups: Vec<String>,
    order: Vec<String>,
}

impl Layout {
    pub fn of(settings: &Settings) -> Self {
        Self { groups: settings.groups.clone(), order: settings.order.clone() }
    }

    /// None if nothing was ever arranged.
    fn time(&self, stamps: &Stamps) -> Option<u64> {
        stamps.get(LAYOUT).copied().or((*self != Self::default()).then_some(0))
    }
}

/// What the file holds.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct Shared {
    version: u32,
    hosts: Vec<Host>,
    keys: Vec<StoredKey>,
    known: Vec<KnownHost>,
    layout: Layout,
    stamps: Stamps,
}

impl Shared {
    fn new(data: &Data, layout: &Layout) -> Self {
        // In one order on every device, so that equal contents compare equal.
        fn sorted<T: Record>(records: &[T]) -> Vec<T> {
            let mut records = records.to_vec();
            records.sort_by_key(T::key);
            records
        }
        Self {
            version: VERSION,
            hosts: sorted(&data.hosts),
            keys: sorted(&data.keys),
            known: sorted(&data.known),
            layout: layout.clone(),
            stamps: data.stamps.clone(),
        }
    }
}

// --- Merging ---

/// When a record was changed or deleted; None if it was never there.
fn time<T: Record>(records: &[T], stamps: &Stamps, key: &str) -> Option<u64> {
    stamps.get(key).copied().or_else(|| records.iter().any(|r| r.key() == key).then_some(0))
}

/// The later version of every record. A tie goes to the server's.
fn latest<T: Record>(local: &[T], ours: &Stamps, remote: &[T], theirs: &Stamps) -> Vec<T> {
    let takes_remote = |key: &str| time(remote, theirs, key) >= time(local, ours, key);
    let mut out = vec![];
    for record in local {
        let key = record.key();
        if takes_remote(&key) {
            out.extend(remote.iter().find(|r| r.key() == key).cloned());
        } else {
            out.push(record.clone());
        }
    }
    let is_new = |r: &&T| !local.iter().any(|l| l.key() == r.key()) && takes_remote(&r.key());
    out.extend(remote.iter().filter(is_new).cloned());
    out
}

/// The same server or key added on two devices by hand has two ids. Gives the
/// local one the id from the file. Returns the replaced ids.
fn adopt_ids(data: &mut Data, remote: &Shared) -> HashMap<String, String> {
    let mut ids = HashMap::new();

    let body = |k: &StoredKey| {
        let public = crate::keys::view(k).ok()?.public;
        public.split_whitespace().nth(1).map(str::to_string)
    };
    for theirs in &remote.keys {
        if time(&data.keys, &data.stamps, &theirs.key()).is_some() {
            continue;
        }
        let same = |k: &&mut StoredKey| time(&remote.keys, &remote.stamps, &k.key()).is_none() && body(k).is_some_and(|b| Some(b) == body(theirs));
        if let Some(ours) = data.keys.iter_mut().find(same) {
            let stamp = data.stamps.remove(&ours.key());
            let old = std::mem::replace(&mut ours.id, theirs.id.clone());
            data.stamps.extend(stamp.map(|s| (ours.key(), s)));
            for host in data.hosts.iter_mut().filter(|h| h.key_id.as_ref() == Some(&old)) {
                host.key_id = Some(theirs.id.clone());
            }
            ids.insert(old, theirs.id.clone());
        }
    }

    for theirs in &remote.hosts {
        if time(&data.hosts, &data.stamps, &theirs.key()).is_some() {
            continue;
        }
        let same = |h: &&Host| {
            h.address.eq_ignore_ascii_case(&theirs.address)
                && (h.port, &h.username) == (theirs.port, &theirs.username)
                && time(&remote.hosts, &remote.stamps, &h.key()).is_none()
        };
        let found = data.hosts.iter().filter(same).max_by_key(|h| h.label == theirs.label).map(|h| h.id.clone());
        let Some(ours) = found.and_then(|id| data.hosts.iter_mut().find(|h| h.id == id)) else { continue };
        let mine = data.stamps.remove(&ours.key()).unwrap_or(0);
        let other = remote.stamps.get(&theirs.key()).copied().unwrap_or(0);
        ids.insert(ours.id.clone(), theirs.id.clone());
        ours.id = theirs.id.clone();
        // The later one, plus the password or key that only the other one has.
        let (mut best, rest) = if other >= mine { (theirs.clone(), &*ours) } else { (ours.clone(), theirs) };
        best.password = best.password.or_else(|| rest.password.clone());
        best.key_id = best.key_id.or_else(|| rest.key_id.clone());
        let stamp = if best == *theirs { other } else { mine.max(other) + 1 };
        *ours = best;
        data.stamps.insert(theirs.key(), stamp);
    }
    ids
}

fn merge(data: &mut Data, layout: &mut Layout, remote: &Shared) -> HashMap<String, String> {
    let ids = adopt_ids(data, remote);
    for id in &mut layout.order {
        if let Some(new) = ids.get(id) {
            id.clone_from(new);
        }
    }
    data.hosts = latest(&data.hosts, &data.stamps, &remote.hosts, &remote.stamps);
    data.keys = latest(&data.keys, &data.stamps, &remote.keys, &remote.stamps);
    data.known = latest(&data.known, &data.stamps, &remote.known, &remote.stamps);
    if remote.layout.time(&remote.stamps) >= layout.time(&data.stamps) {
        layout.clone_from(&remote.layout);
    }
    for (key, &theirs) in &remote.stamps {
        let ours = data.stamps.entry(key.clone()).or_default();
        *ours = theirs.max(*ours);
    }
    ids
}

// --- Encryption ---

/// The key made from the password and this salt.
#[derive(Clone)]
struct Keys {
    salt: [u8; SALT_LEN],
    key: [u8; 32],
}

impl Keys {
    /// Slow on purpose: the file may be in a stranger's hands.
    async fn derive(password: &str, salt: [u8; SALT_LEN]) -> Result<Self, String> {
        let password = password.to_string();
        let work = move || {
            let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| e.to_string())?;
            let mut key = [0; 32];
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
                .hash_password_into(password.as_bytes(), &salt, &mut key)
                .map_err(|e| e.to_string())?;
            Ok(Self { salt, key })
        };
        tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string())?
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    rand::rng().fill_bytes(&mut bytes);
    bytes
}

fn seal(keys: &Keys, shared: &Shared) -> Result<Vec<u8>, String> {
    let plain = serde_json::to_vec(shared).map_err(|e| e.to_string())?;
    let nonce: [u8; NONCE_LEN] = random();
    let mut out = [MAGIC.as_slice(), &keys.salt].concat();
    let sealed = XChaCha20Poly1305::new((&keys.key).into())
        .encrypt(XNonce::from_slice(&nonce), Sealed { msg: &plain, aad: &out })
        .map_err(|_| "Could not encrypt the sync file")?;
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

fn salt(raw: &[u8]) -> Result<[u8; SALT_LEN], String> {
    let body = raw.strip_prefix(MAGIC.as_slice()).filter(|b| b.len() > SALT_LEN + NONCE_LEN);
    body.map(|b| b[..SALT_LEN].try_into().unwrap()).ok_or("This is not a Terminalus data file, or it is damaged".into())
}

/// None if the key does not fit.
fn unseal(keys: &Keys, raw: &[u8]) -> Result<Option<Shared>, String> {
    salt(raw)?;
    let (head, rest) = raw.split_at(MAGIC.len() + SALT_LEN);
    let (nonce, sealed) = rest.split_at(NONCE_LEN);
    let cipher = XChaCha20Poly1305::new((&keys.key).into());
    let Ok(plain) = cipher.decrypt(XNonce::from_slice(nonce), Sealed { msg: sealed, aad: head }) else { return Ok(None) };
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let bad = |e| format!("The file is damaged: {e}");
    if serde_json::from_slice::<Header>(&plain).map_err(bad)?.version > VERSION {
        return Err("The file was written by a newer version of Terminalus. Update the app on this device.".into());
    }
    serde_json::from_slice(&plain).map(Some).map_err(bad)
}

// --- The file on the server ---

async fn download(sftp: &SftpSession) -> Result<Option<Vec<u8>>, String> {
    match sftp.metadata(FILE).await {
        Ok(meta) if meta.len() > MAX_SIZE => return Err(format!("{FILE} on the server is too large")),
        Ok(_) => {}
        Err(Error::Status(s)) if s.status_code == StatusCode::NoSuchFile => return Ok(None),
        Err(e) => return Err(explain(e)),
    }
    sftp.read(FILE).await.map(Some).map_err(explain)
}

/// Replaces the file, unless it is no longer what `seen` says.
async fn upload(sftp: &SftpSession, bytes: &[u8], seen: &Option<Vec<u8>>, device: &str) -> Result<bool, String> {
    let fail = |e: Error| format!("Could not write to {DIR} on the server: {}", explain(e));
    let private = |mode| FileAttributes { permissions: Some(mode), ..FileAttributes::empty() };
    if sftp.create_dir(DIR).await.is_ok() {
        let _ = sftp.set_metadata(DIR, private(0o700)).await;
    }
    let tmp = format!("{DIR}/{device}.tmp");
    let result = async {
        let flags = OpenFlags::CREATE | OpenFlags::WRITE | OpenFlags::TRUNCATE;
        let mut file = sftp.open_with_flags_and_attributes(tmp.as_str(), flags, private(0o600)).await.map_err(fail)?;
        let write = async {
            file.write_all(bytes).await?;
            file.shutdown().await
        };
        write.await.map_err(|e| format!("Could not write to {DIR} on the server: {e}"))?;
        if &download(sftp).await? != seen {
            return Ok(false);
        }
        // Without the extension a rename does not replace.
        if !sftp.posix_rename(tmp.as_str(), FILE).await.map_err(fail)? {
            if seen.is_some() {
                sftp.remove_file(FILE).await.map_err(fail)?;
            }
            sftp.rename(tmp.as_str(), FILE).await.map_err(fail)?;
        }
        Ok(true)
    }
    .await;
    if !matches!(result, Ok(true)) {
        let _ = sftp.remove_file(tmp.as_str()).await;
    }
    result
}

// --- A sync ---

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Only if the file exists.
    Join,
    Create,
    /// Start over with this device's data and a new password.
    Replace,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub host_id: String,
    pub password: String,
    pub mode: Mode,
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Done,
    /// There is no file to join.
    Missing,
    WrongPassword,
}

pub async fn run(host: Host, dir: PathBuf, vault: SharedVault, ui: Ui, setup: Option<Setup>, quiet: bool) {
    let work = async {
        let ssh = crate::ssh::open(&host, &vault, &ui).await?;
        ui.status("Syncing");
        let sftp = crate::ssh::sftp(&ssh).await?;
        let result = exchange(&sftp, &dir, &vault, setup).await;
        let _ = ssh.disconnect(russh::Disconnect::ByApplication, "", "").await;
        result
    };
    let result = if quiet {
        tokio::time::timeout(QUIET_TIMEOUT, work).await.unwrap_or(Err("The server is not responding".into()))
    } else {
        work.await
    };
    let error = match result {
        Ok((outcome, changed)) => {
            ui.emit(Event::Synced { outcome, changed });
            None
        }
        Err(e) => Some(e),
    };
    ui.emit(Event::Closed { error, exit_code: None });
}

async fn exchange(sftp: &SftpSession, dir: &Path, vault: &SharedVault, setup: Option<Setup>) -> Result<(Outcome, bool), String> {
    let saved = vault.lock().unwrap().data.sync.clone();
    if setup.is_none() && saved.is_none() {
        return Err("Sync is off".into());
    }
    let device = uuid::Uuid::new_v4().simple().to_string();
    let device = saved.as_ref().map_or(device, |s| s.device.clone());
    let mut host_id = setup.as_ref().map(|s| s.host_id.clone()).unwrap_or_default();
    let mut keys = saved.filter(|_| setup.is_none()).map(|s| Keys { salt: s.salt, key: s.key });
    let mut changed = false;

    for _ in 0..ATTEMPTS {
        let raw = download(sftp).await?;
        let replace = setup.as_ref().is_some_and(|s| s.mode == Mode::Replace);
        let salt = |raw: &[u8]| salt(raw).map_err(|_| format!("{FILE} on the server is damaged"));
        let mut remote = None;
        match (&raw, &setup) {
            (None, Some(Setup { mode: Mode::Join, .. })) => return Ok((Outcome::Missing, changed)),
            (Some(raw), None) => {
                let keys = keys.as_ref().unwrap();
                let shared = if salt(raw)? == keys.salt { unseal(keys, raw)? } else { None };
                remote = Some(shared.ok_or("The sync password was changed on another device. Turn sync off here, then on with the new password.")?);
            }
            (Some(raw), Some(setup)) if !replace => {
                let salt = salt(raw)?;
                if keys.as_ref().is_none_or(|k| k.salt != salt) {
                    keys = Some(Keys::derive(&setup.password, salt).await?);
                }
                remote = unseal(keys.as_ref().unwrap(), raw)?;
                if remote.is_none() {
                    return Ok((Outcome::WrongPassword, changed));
                }
            }
            (_, Some(setup)) if keys.is_none() => keys = Some(Keys::derive(&setup.password, random()).await?),
            _ => {}
        }
        let keys = keys.as_ref().unwrap();

        let shared = {
            let mut vault = vault.lock().unwrap();
            let mut settings = settings::load(dir);
            let before = Layout::of(&settings);
            let mut layout = before.clone();
            if let Some(remote) = &remote {
                let mut data = vault.data.clone();
                let ids = merge(&mut data, &mut layout, remote);
                if let Some(id) = ids.get(&host_id) {
                    host_id.clone_from(id);
                }
                let old = &vault.data;
                changed |= layout != before || data.hosts != old.hosts || data.keys != old.keys || data.known != old.known;
                if layout != before {
                    (settings.groups, settings.order) = (layout.groups.clone(), layout.order.clone());
                    settings::save(dir, &settings)?;
                }
                vault.write(|d| Ok(*d = data))?;
            }
            Shared::new(&vault.data, &layout)
        };

        if remote.as_ref() != Some(&shared) && !upload(sftp, &seal(keys, &shared)?, &raw, &device).await? {
            continue;
        }
        vault.lock().unwrap().write(|d| {
            match (&mut d.sync, &setup) {
                (sync, Some(_)) => *sync = Some(Sync { host_id, salt: keys.salt, key: keys.key, device, last: now() }),
                (Some(sync), None) => sync.last = now(),
                // Turned off in the meantime.
                (None, None) => {}
            }
            Ok(())
        })?;
        return Ok((Outcome::Done, changed));
    }
    Err("Other devices are syncing right now. Try again in a minute.".into())
}

// --- The same data as a file the user keeps ---

pub async fn export(dir: &Path, vault: &SharedVault, password: &str) -> Result<Vec<u8>, String> {
    let keys = Keys::derive(password, random()).await?;
    let vault = vault.lock().unwrap();
    seal(&keys, &Shared::new(&vault.data, &Layout::of(&settings::load(dir))))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Imported {
    /// How many there are more than before.
    hosts: usize,
    keys: usize,
}

/// Adds what is in an exported file. Nothing here is deleted; of two versions
/// of one record the later stays.
pub async fn import(dir: &Path, vault: &SharedVault, raw: &[u8], password: &str) -> Result<Imported, String> {
    let keys = Keys::derive(password, salt(raw)?).await?;
    let mut shared = unseal(&keys, raw)?.ok_or("Wrong password")?;
    let mut vault = vault.lock().unwrap();
    let mut settings = settings::load(dir);
    let mut layout = Layout::of(&settings);
    let mut data = vault.data.clone();

    let present = |d: &[Host], k: &[StoredKey], n: &[KnownHost]| -> std::collections::HashSet<String> {
        d.iter().map(Record::key).chain(k.iter().map(Record::key)).chain(n.iter().map(Record::key)).collect()
    };
    let offered = present(&shared.hosts, &shared.keys, &shared.known);
    let here = present(&data.hosts, &data.keys, &data.known);
    shared.stamps.retain(|key, _| key == LAYOUT || offered.contains(key));
    // Deleted here since: importing brings it back, on synced devices too.
    for key in offered.difference(&here) {
        if let Some(deleted) = data.stamps.remove(key) {
            shared.stamps.insert(key.clone(), now().max(deleted + 1));
        }
    }

    let ids = merge(&mut data, &mut layout, &shared);
    if let Some(sync) = &mut data.sync
        && let Some(id) = ids.get(&sync.host_id)
    {
        sync.host_id.clone_from(id);
    }
    let more = |new: usize, old: usize| new.saturating_sub(old);
    let result = Imported { hosts: more(data.hosts.len(), vault.data.hosts.len()), keys: more(data.keys.len(), vault.data.keys.len()) };
    (settings.groups, settings.order) = (layout.groups, layout.order);
    settings::save(dir, &settings)?;
    vault.write(|d| Ok(*d = data))?;
    vault.notify();
    Ok(result)
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
