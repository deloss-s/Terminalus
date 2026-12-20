use super::*;
use crate::keys;
use crate::ssh::tests::{Sshd, sshd, stored};
use crate::ssh::{Out, Reply};
use crate::vault::Vault;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

fn host(id: &str, label: &str) -> Host {
    Host {
        id: id.into(),
        label: label.into(),
        address: format!("{label}.lan"),
        port: 22,
        username: "root".into(),
        group: String::new(),
        key_id: None,
        password: None,
    }
}

fn data(hosts: &[(Host, u64)]) -> Data {
    let stamps = hosts.iter().filter(|(_, t)| *t > 0).map(|(h, t)| (h.key(), *t)).collect();
    Data { hosts: hosts.iter().map(|(h, _)| h.clone()).collect(), stamps, ..Default::default() }
}

fn merged(local: &Data, remote: &Data) -> Data {
    let mut out = local.clone();
    merge(&mut out, &mut Layout::default(), &Shared::new(remote, &Layout::default()));
    out
}

fn labels(d: &Data) -> Vec<&str> {
    let mut labels: Vec<_> = d.hosts.iter().map(|h| h.label.as_str()).collect();
    labels.sort();
    labels
}

#[test]
fn later_change_wins_both_ways() {
    let a = data(&[(host("1", "old"), 10), (host("2", "only-a"), 0)]);
    let b = data(&[(host("1", "new"), 20), (host("3", "only-b"), 5)]);
    for (x, y) in [(&a, &b), (&b, &a)] {
        assert_eq!(labels(&merged(x, y)), ["new", "only-a", "only-b"]);
    }
}

#[test]
fn deletion_spreads_unless_the_record_was_changed_later() {
    let mut deleted = data(&[]);
    deleted.stamps.insert("host:1".into(), 20);
    for (time, left) in [(0, 0), (10, 0), (30, 1)] {
        let other = data(&[(host("1", "x"), time)]);
        assert_eq!(merged(&deleted, &other).hosts.len(), left, "{time}");
        assert_eq!(merged(&other, &deleted).hosts.len(), left, "{time}");
    }
}

#[test]
fn same_server_and_key_added_by_hand_become_one() {
    let key = keys::generate("ed25519", "one").unwrap();
    let mut local = data(&[(host("mine", "nas"), 50), (host("other", "pve"), 0)]);
    local.keys = vec![StoredKey { id: "my-key".into(), ..stored(&key) }];
    local.hosts[0].key_id = Some("my-key".into());
    local.hosts[0].label = "NAS".into();
    let mut remote = data(&[(host("theirs", "nas"), 70)]);
    remote.keys = vec![StoredKey { id: "their-key".into(), ..stored(&key) }];
    remote.hosts[0].password = Some("secret".into());

    let mut layout = Layout { groups: vec![], order: vec!["other".into(), "mine".into()] };
    let ids = merge(&mut local, &mut layout, &Shared::new(&remote, &Layout::default()));
    assert_eq!((ids["mine"].as_str(), ids["my-key"].as_str()), ("theirs", "their-key"));
    assert_eq!(layout.order, ["other", "theirs"]);
    assert_eq!((local.hosts.len(), local.keys.len()), (2, 1));
    let nas = local.hosts.iter().find(|h| h.id == "theirs").unwrap();
    assert_eq!((nas.label.as_str(), nas.password.as_deref(), nas.key_id.as_deref()), ("nas", Some("secret"), Some("their-key")));
    // The other device gets the key too.
    assert_eq!(merged(&remote, &local).hosts.iter().find(|h| h.id == "theirs"), Some(nas));
}

#[test]
fn two_entries_for_one_server_on_one_device_stay_two() {
    let mut a = data(&[(host("1", "nas"), 1), (host("2", "nas"), 1)]);
    a.hosts[1].label = "nas with another key".into();
    assert_eq!(merged(&data(&[]), &a).hosts.len(), 2);
    assert_eq!(merged(&a, &a).hosts.len(), 2);
    // One of them was there before: the second is not taken for it.
    assert_eq!(merged(&data(&[(host("1", "nas"), 1)]), &a).hosts.len(), 2);
}

#[tokio::test]
async fn file_opens_with_the_password_only() {
    let keys = Keys::derive("correct horse", random()).await.unwrap();
    let mut d = data(&[(host("1", "nas"), 1)]);
    d.hosts[0].password = Some("s3cret-password".into());
    let shared = Shared::new(&d, &Layout::default());
    let raw = seal(&keys, &shared).unwrap();
    assert!(!raw.windows(6).any(|w| w == b"s3cret" || w == b"nas.la"));
    let again = Keys::derive("correct horse", salt(&raw).unwrap()).await.unwrap();
    assert_eq!(unseal(&again, &raw).unwrap(), Some(shared.clone()));
    let wrong = Keys::derive("wrong horse", salt(&raw).unwrap()).await.unwrap();
    assert_eq!(unseal(&wrong, &raw).unwrap(), None);
    assert!(unseal(&keys, &raw[..20]).is_err());
    assert!(unseal(&keys, &seal(&keys, &Shared { version: 2, ..shared }).unwrap()).unwrap_err().contains("newer"));
}

#[tokio::test]
async fn export_moves_everything_and_import_deletes_nothing() {
    let key = keys::generate("ed25519", "one").unwrap();
    let open = |dir: &tempfile::TempDir| Arc::new(Mutex::new(Vault::open(dir.path()).unwrap()));
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (open(&from), open(&to));
    let edit = |v: &SharedVault, change: &dyn Fn(&mut Data)| v.lock().unwrap().update(|d| { change(d); Ok(()) }).unwrap();
    edit(&a, &|d| {
        d.hosts = vec![host("1", "nas"), host("2", "pve")];
        d.hosts[0].password = Some("secret".into());
        d.hosts[0].group = "Home".into();
        d.keys = vec![stored(&key)];
    });
    let arranged = Settings { groups: vec!["Home".into()], order: vec!["2".into(), "1".into()], ..Default::default() };
    settings::save(from.path(), &arranged).unwrap();
    let file = export(from.path(), &a, "password").await.unwrap();

    edit(&b, &|d| d.hosts = vec![host("3", "own")]);
    assert_eq!(import(to.path(), &b, &file, "passwort").await, Err("Wrong password".into()));
    assert!(import(to.path(), &b, b"something else", "password").await.unwrap_err().contains("not a Terminalus"));
    assert_eq!(import(to.path(), &b, &file, "password").await, Ok(Imported { hosts: 2, keys: 1 }));
    assert_eq!(labels(&b.lock().unwrap().data), ["nas", "own", "pve"]);
    assert_eq!(b.lock().unwrap().data.hosts.iter().find(|h| h.id == "1"), a.lock().unwrap().data.hosts.first());
    assert_eq!(settings::load(to.path()), arranged);
    assert_eq!(import(to.path(), &b, &file, "password").await, Ok(Imported { hosts: 0, keys: 0 }));

    // An old file on the device it came from: returns what was deleted since,
    // keeps what was changed, and does not repeat old deletions.
    let synced = a.lock().unwrap().data.clone();
    std::thread::sleep(Duration::from_millis(5));
    edit(&a, &|d| {
        d.hosts.remove(1);
        d.hosts[0].label = "renamed".into();
    });
    let without_pve = export(from.path(), &a, "password").await.unwrap();
    assert_eq!(import(from.path(), &a, &file, "password").await, Ok(Imported { hosts: 1, keys: 0 }));
    assert_eq!(labels(&a.lock().unwrap().data), ["pve", "renamed"]);
    assert_eq!(labels(&merged(&synced, &a.lock().unwrap().data)), ["pve", "renamed"]);
    import(to.path(), &b, &without_pve, "password").await.unwrap();
    assert_eq!(labels(&b.lock().unwrap().data), ["own", "pve", "renamed"]);
}

/// A device with its own folder, all of them using one server.
struct Device {
    dir: tempfile::TempDir,
    vault: SharedVault,
    server: Host,
}

impl Device {
    fn new(server: &Sshd, key: &russh::keys::PrivateKey, n: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let server = Host {
            address: "127.0.0.1".into(),
            port: server.1,
            username: std::env::var("USER").unwrap(),
            key_id: Some(format!("key{n}")),
            ..host(&format!("server{n}"), "server")
        };
        let mut v = Vault::open(dir.path()).unwrap();
        v.update(|d| {
            d.hosts.push(server.clone());
            d.keys.push(StoredKey { id: format!("key{n}"), ..stored(key) });
            Ok(())
        })
        .unwrap();
        Self { dir, vault: Arc::new(Mutex::new(v)), server }
    }

    async fn run(&self, setup: Option<(&str, Mode)>, quiet: bool) -> Result<(Outcome, bool), String> {
        let (tx, mut out) = mpsc::unbounded_channel();
        let ui = if quiet { Ui::quiet(tx) } else { Ui::new(tx) };
        let setup = setup.map(|(password, mode)| Setup { host_id: self.server.id.clone(), password: password.into(), mode });
        let saved = self.vault.lock().unwrap().data.sync.clone();
        let host = match saved {
            Some(sync) if setup.is_none() => self.hosts().into_iter().find(|h| h.id == sync.host_id).unwrap(),
            _ => self.server.clone(),
        };
        tokio::spawn(run(host, self.dir.path().into(), self.vault.clone(), ui.clone(), setup, quiet));
        let mut result = None;
        loop {
            match tokio::time::timeout(Duration::from_secs(30), out.recv()).await.unwrap().unwrap() {
                Out::Event(Event::HostKey { .. }) => ui.reply(Reply { accept: true, ..Default::default() }),
                Out::Event(Event::Synced { outcome, changed }) => result = Some((outcome, changed)),
                Out::Event(Event::Closed { error, .. }) => return error.map_or_else(|| Ok(result.unwrap()), Err),
                _ => {}
            }
        }
    }

    async fn sync(&self) -> bool {
        let (outcome, changed) = self.run(None, true).await.unwrap();
        assert_eq!(outcome, Outcome::Done);
        changed
    }

    fn hosts(&self) -> Vec<Host> {
        self.vault.lock().unwrap().data.hosts.clone()
    }

    fn labels(&self) -> Vec<String> {
        let mut labels: Vec<_> = self.hosts().into_iter().map(|h| h.label).collect();
        labels.sort();
        labels
    }

    fn edit<T>(&self, change: impl FnOnce(&mut Data) -> T) -> T {
        self.vault.lock().unwrap().update(|d| Ok(change(d))).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_sync_over_openssh() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let key = keys::generate("ed25519", "test").unwrap();
    let server = sshd(home.path(), &["ed25519"], &key);
    let file = home.path().join(FILE);
    let (a, b) = (Device::new(&server, &key, 1), Device::new(&server, &key, 2));

    // Nobody to ask about the server's key.
    let quiet = a.run(Some(("password", Mode::Join)), true).await;
    assert!(quiet.unwrap_err().contains("Sync now"));
    assert_eq!(a.run(Some(("password", Mode::Join)), false).await, Ok((Outcome::Missing, false)));
    assert!(!file.exists() && a.vault.lock().unwrap().data.sync.is_none());
    assert_eq!(a.run(Some(("password", Mode::Create)), false).await, Ok((Outcome::Done, false)));
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));

    b.edit(|d| d.hosts.push(host("b1", "from-b")));
    assert_eq!(b.run(Some(("passwort", Mode::Join)), false).await, Ok((Outcome::WrongPassword, false)));
    assert_eq!(b.labels(), ["from-b", "server"]);
    assert_eq!(b.run(Some(("password", Mode::Join)), false).await, Ok((Outcome::Done, true)));
    // The server both had is one host now, and sync still finds it.
    assert_eq!(b.vault.lock().unwrap().data.sync.as_ref().unwrap().host_id, "server1");
    assert_eq!(b.vault.lock().unwrap().data.keys.len(), 1);
    assert!(a.sync().await);
    assert_eq!((a.labels(), b.labels()), (vec!["from-b".to_string(), "server".into()], vec!["from-b".into(), "server".into()]));

    // Nothing new: the file is left alone.
    let before = std::fs::read(&file).unwrap();
    assert!(!a.sync().await && !b.sync().await);
    assert_eq!(std::fs::read(&file).unwrap(), before);

    // Both change something, one deletes, one arranges.
    a.edit(|d| d.hosts.push(host("a1", "from-a")));
    b.edit(|d| d.hosts.retain(|h| h.id != "b1"));
    let arranged = Settings { order: vec!["a1".into(), "server1".into()], font: "kept".into(), ..Default::default() };
    settings::save(a.dir.path(), &arranged).unwrap();
    a.vault.lock().unwrap().touch(LAYOUT).unwrap();
    settings::save(b.dir.path(), &Settings { font: "mine".into(), ..Default::default() }).unwrap();
    a.sync().await;
    assert!(b.sync().await && a.sync().await);
    assert_eq!((a.labels(), b.labels()), (vec!["from-a".to_string(), "server".into()], vec!["from-a".into(), "server".into()]));
    let settings = settings::load(b.dir.path());
    assert_eq!((settings.order, settings.font.as_str()), (arranged.order, "mine"));

    // At the same moment: neither change is lost.
    a.edit(|d| d.hosts.push(host("a2", "a2")));
    b.edit(|d| d.hosts.push(host("b2", "b2")));
    tokio::join!(a.sync(), b.sync());
    a.sync().await;
    b.sync().await;
    a.sync().await;
    assert_eq!(a.labels(), ["a2", "b2", "from-a", "server"]);
    assert_eq!(a.labels(), b.labels());

    // A new password locks out the other device until it is told.
    assert_eq!(a.run(Some(("new password", Mode::Replace)), false).await, Ok((Outcome::Done, false)));
    assert!(b.run(None, true).await.unwrap_err().contains("password was changed"));
    a.sync().await;
    // The file is gone: it is made again.
    std::fs::remove_file(&file).unwrap();
    a.sync().await;
    assert!(file.exists());
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["sync.bin"]);
}
