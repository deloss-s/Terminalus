use super::*;
use crate::keys;
use crate::vault::StoredKey;
use russh::server::{self, Auth, Msg, Server as _};
use russh::{Channel, ChannelId};
use std::process::{Child, Command, Stdio};

/// A UI that answers every question from a script and records what it saw.
struct Harness {
    out: mpsc::UnboundedReceiver<Out>,
    ui: Ui,
    input: mpsc::UnboundedSender<Input>,
    vault: SharedVault,
    task: tokio::task::JoinHandle<()>,
    data: Vec<u8>,
}

impl Harness {
    fn start(host: Host, vault: SharedVault) -> Self {
        let (tx, out) = mpsc::unbounded_channel();
        let (input, rx) = mpsc::unbounded_channel();
        let ui = Ui::new(tx);
        let task = tokio::spawn(shell(host, vault.clone(), ui.clone(), rx, (80, 24)));
        Self { out, ui, input, vault, task, data: vec![] }
    }

    async fn next(&mut self) -> Event {
        loop {
            let message = tokio::time::timeout(Duration::from_secs(20), self.out.recv()).await;
            match message.expect("timed out").expect("closed") {
                Out::Data(d) => {
                    let _ = self.input.send(Input::Ack(d.len()));
                    self.data.extend(d);
                }
                Out::Event(Event::Status { .. }) => {}
                Out::Event(event) => return event,
            }
        }
    }

    async fn wait_for(&mut self, text: &str) {
        while !String::from_utf8_lossy(&self.data).contains(text) {
            let message = tokio::time::timeout(Duration::from_secs(20), self.out.recv()).await;
            match message.unwrap_or_else(|_| panic!("no {text:?} in {:?}", String::from_utf8_lossy(&self.data))) {
                Some(Out::Data(d)) => {
                    let _ = self.input.send(Input::Ack(d.len()));
                    self.data.extend(d);
                }
                Some(Out::Event(e)) => panic!("unexpected {e:?}"),
                None => panic!("closed"),
            }
        }
    }

    fn answer(&self, accept: bool, values: &[&str], save: bool) {
        self.ui.reply(Reply { accept, values: values.iter().map(|v| v.to_string()).collect(), save });
    }
}

pub fn vault(dir: &std::path::Path, hosts: Vec<Host>, keys: Vec<StoredKey>) -> SharedVault {
    let mut v = Vault::open(dir).unwrap();
    v.update(|d| {
        d.hosts = hosts;
        d.keys = keys;
        Ok(())
    })
    .unwrap();
    Arc::new(Mutex::new(v))
}

pub fn host(port: u16, user: &str, password: Option<&str>, key: bool) -> Host {
    Host {
        id: "h".into(),
        label: "t".into(),
        address: "127.0.0.1".into(),
        port,
        username: user.into(),
        group: String::new(),
        key_id: key.then(|| "k".into()),
        password: password.map(Into::into),
    }
}

pub fn stored(key: &PrivateKey) -> StoredKey {
    StoredKey { id: "k".into(), name: "k".into(), private: keys::export(key, "").unwrap(), created: 0 }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

pub struct Sshd(Child, pub u16);

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The system's OpenSSH server, run unprivileged: keys only, plain sh.
pub fn sshd(dir: &std::path::Path, host_kinds: &[&str], client: &PrivateKey) -> Sshd {
    let port = free_port();
    let path = |name: &str| dir.join(name).display().to_string();
    let mut conf = format!(
        "ListenAddress 127.0.0.1:{port}\nAuthorizedKeysFile \"{}\"\nStrictModes no\nUsePAM no\nPidFile none\n\
         PasswordAuthentication no\nKbdInteractiveAuthentication no\nSubsystem sftp internal-sftp\n\
         ForceCommand [ \"$SSH_ORIGINAL_COMMAND\" = internal-sftp ] && cd \"{}\" && exec /usr/libexec/sftp-server; exec /bin/sh\n",
        path("authorized"),
        dir.display()
    );
    for kind in host_kinds {
        let file = format!("host_{kind}");
        let pem = keys::export(&keys::generate(kind, "").unwrap(), "").unwrap();
        crate::vault::write_private(&dir.join(&file), pem.as_bytes()).unwrap();
        conf += &format!("HostKey \"{}\"\n", path(&file));
    }
    std::fs::write(dir.join("authorized"), keys::public_line(client).unwrap()).unwrap();
    std::fs::write(dir.join("conf"), conf).unwrap();
    let child = Command::new("/usr/sbin/sshd")
        .args(["-D", "-e", "-f", &path("conf")])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Sshd(child, port)
}

#[tokio::test(flavor = "multi_thread")]
async fn shell_on_openssh_with_every_key_type() {
    let user = std::env::var("USER").unwrap();
    for kind in ["ed25519", "ecdsa-256", "ecdsa-521", "rsa-3072"] {
        let dir = tempfile::tempdir().unwrap();
        let key = keys::generate(kind, "test").unwrap();
        let server = sshd(dir.path(), &["ed25519", "rsa-2048"], &key);
        let v = vault(dir.path(), vec![], vec![stored(&key)]);
        let mut h = Harness::start(host(server.1, &user, None, true), v);
        assert!(matches!(h.next().await, Event::HostKey { previous: None, .. }), "{kind}");
        h.answer(true, &[], false);
        assert!(matches!(h.next().await, Event::Ready), "{kind}");

        h.input.send(Input::Resize(101, 37)).unwrap();
        h.input.send(Input::Data(b"stty size; echo $TERM; printf '\\320\\277%d\\n' 42\n".to_vec())).unwrap();
        h.wait_for("37 101").await;
        h.wait_for("xterm-256color").await;
        h.wait_for("п42").await;
        // Well past the flow-control limit.
        h.input.send(Input::Data(b"head -c 5000000 /dev/zero | tr '\\0' x; echo; echo do''ne\n".to_vec())).unwrap();
        h.wait_for("done").await;
        assert!(h.data.len() > 5_000_000);
        h.input.send(Input::Data(b"exit 3\n".to_vec())).unwrap();
        assert!(matches!(h.next().await, Event::Closed { error: None, exit_code: Some(3) }), "{kind}");
        assert_eq!(h.vault.lock().unwrap().data.known.len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn host_key_is_remembered_and_changes_are_caught() {
    let user = std::env::var("USER").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let key = keys::generate("ed25519", "test").unwrap();
    let server = sshd(dir.path(), &["ed25519", "rsa-2048"], &key);
    let v = vault(dir.path(), vec![], vec![stored(&key)]);
    let target = host(server.1, &user, None, true);

    // Declined: nothing is saved.
    let mut h = Harness::start(target.clone(), v.clone());
    assert!(matches!(h.next().await, Event::HostKey { .. }));
    h.answer(false, &[], false);
    let Event::Closed { error: Some(e), .. } = h.next().await else { panic!() };
    assert_eq!(e, "Connection cancelled");
    assert!(v.lock().unwrap().data.known.is_empty());

    // Trusting only the RSA key must not raise an alarm about Ed25519.
    let rsa = std::fs::read_to_string(dir.path().join("host_rsa-2048")).unwrap();
    let rsa = keys::parse(&rsa, None).unwrap();
    let known = |key: &PrivateKey| KnownHost {
        address: "127.0.0.1".into(),
        port: server.1,
        algorithm: key.algorithm().to_string(),
        key: keys::public_line(key).unwrap().split_whitespace().take(2).collect::<Vec<_>>().join(" "),
        fingerprint: "old".into(),
    };
    v.lock().unwrap().update(|d| Ok(d.known = vec![known(&rsa)])).unwrap();
    let mut h = Harness::start(target.clone(), v.clone());
    assert!(matches!(h.next().await, Event::Ready));
    h.task.abort();

    // A different key for the same address is reported as a change.
    let other = keys::generate("ed25519", "").unwrap();
    v.lock().unwrap().update(|d| Ok(d.known = vec![known(&other)])).unwrap();
    let mut h = Harness::start(target, v);
    assert!(matches!(h.next().await, Event::HostKey { previous: Some(p), .. } if p == "old"));
}

/// user "pw": password. "kbd": keyboard-interactive. "2fa": password, then a code.
#[derive(Clone)]
struct TestServer;

impl server::Server for TestServer {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

fn reject(methods: &[MethodKind], partial: bool) -> Auth {
    Auth::Reject { proceed_with_methods: Some(methods.into()), partial_success: partial }
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_none(&mut self, user: &str) -> Result<Auth, Self::Error> {
        Ok(match user {
            "kbd" => reject(&[MethodKind::KeyboardInteractive], false),
            "keyonly" => reject(&[MethodKind::PublicKey], false),
            _ => reject(&[MethodKind::PublicKey, MethodKind::Password], false),
        })
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(match (user, password) {
            ("2fa", "good") => reject(&[MethodKind::KeyboardInteractive], true),
            (_, "good") => Auth::Accept,
            _ => reject(&[MethodKind::Password], false),
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let (prompt, expected) = if user == "2fa" { ("Code: ", "123456") } else { ("Password: ", "good") };
        Ok(match response.and_then(|mut r| r.next()) {
            None => Auth::Partial { name: "".into(), instructions: "".into(), prompts: vec![(prompt.into(), false)].into() },
            Some(r) if &r[..] == expected.as_bytes() => Auth::Accept,
            Some(_) => reject(&[MethodKind::KeyboardInteractive], false),
        })
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn shell_request(&mut self, id: ChannelId, session: &mut server::Session) -> Result<(), Self::Error> {
        session.data(id, "welcome")?;
        Ok(())
    }
}

async fn test_server() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = server::Config {
        keys: vec![keys::generate("ed25519", "").unwrap()],
        auth_rejection_time: Duration::ZERO,
        ..Default::default()
    };
    tokio::spawn(async move { TestServer.run_on_socket(Arc::new(config), &listener).await });
    port
}

async fn login(user: &str, password: Option<&str>) -> Harness {
    let port = test_server().await;
    let dir = tempfile::tempdir().unwrap();
    let target = host(port, user, password, false);
    let v = vault(dir.path(), vec![target.clone()], vec![]);
    std::mem::forget(dir);
    let mut h = Harness::start(target, v);
    assert!(matches!(h.next().await, Event::HostKey { .. }));
    h.answer(true, &[], false);
    h
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_password() {
    for user in ["pw", "kbd"] {
        let mut h = login(user, Some("good")).await;
        assert!(matches!(h.next().await, Event::Ready), "{user}");
        h.wait_for("welcome").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_saved_password_asks_then_saves_the_right_one() {
    let mut h = login("pw", Some("old")).await;
    let Event::Ask { note, .. } = h.next().await else { panic!() };
    assert!(note.contains("saved password"));
    h.answer(true, &["bad"], true);
    assert!(matches!(h.next().await, Event::Ask { .. }));
    assert_eq!(h.vault.lock().unwrap().data.hosts[0].password.as_deref(), Some("old"));
    h.answer(true, &["good"], true);
    assert!(matches!(h.next().await, Event::Ready));
    assert_eq!(h.vault.lock().unwrap().data.hosts[0].password.as_deref(), Some("good"));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_factor() {
    let mut h = login("2fa", Some("good")).await;
    let Event::Ask { fields, can_save, .. } = h.next().await else { panic!() };
    assert_eq!((fields[0].label.as_str(), can_save), ("Code", false));
    h.answer(true, &["123456"], false);
    assert!(matches!(h.next().await, Event::Ready));
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_up_with_a_reason() {
    let mut h = login("pw", None).await;
    for _ in 0..MAX_PROMPTS {
        assert!(matches!(h.next().await, Event::Ask { .. }));
        h.answer(true, &["bad"], false);
    }
    assert!(matches!(h.next().await, Event::Closed { error: Some(e), .. } if e.contains("refused the sign-in")));

    let mut h = login("keyonly", Some("good")).await;
    assert!(matches!(h.next().await, Event::Closed { error: Some(e), .. } if e.contains("only accepts keys")));

    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path(), vec![], vec![]);
    let mut h = Harness::start(host(free_port(), "pw", None, false), v);
    assert!(matches!(h.next().await, Event::Closed { error: Some(e), .. } if e.contains("refused the connection")));
}

#[test]
fn install_script_appends_once() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".ssh")).unwrap();
    let file = home.path().join(".ssh/authorized_keys");
    std::fs::write(&file, "ssh-ed25519 OLD no-newline").unwrap();
    let line = "ssh-ed25519 NEW it's me $(touch pwned)";
    for _ in 0..2 {
        let mut sh = Command::new("sh").env("HOME", home.path()).current_dir(&home).stdin(Stdio::piped()).spawn().unwrap();
        std::io::Write::write_all(&mut sh.stdin.take().unwrap(), install_script(line).as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success());
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("ssh-ed25519 OLD no-newline\n{line}\n"));
    assert!(!home.path().join("pwned").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_over_sftp() {
    use crate::sftp;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::atomic::{AtomicBool, Ordering};

    let user = std::env::var("USER").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let key = keys::generate("ed25519", "test").unwrap();
    let server = sshd(dir.path(), &["ed25519"], &key);
    let v = vault(dir.path(), vec![], vec![stored(&key)]);
    let (tx, mut out) = mpsc::unbounded_channel();
    let ui = Ui::new(tx);
    let slot = SftpSlot::default();
    tokio::spawn(files(host(server.1, &user, None, true), v, ui.clone(), slot.clone()));
    loop {
        match tokio::time::timeout(Duration::from_secs(20), out.recv()).await.unwrap().unwrap() {
            Out::Event(Event::HostKey { .. }) => ui.reply(Reply { accept: true, ..Default::default() }),
            Out::Event(Event::Ready) => break,
            Out::Event(Event::Closed { error, .. }) => panic!("{error:?}"),
            _ => {}
        }
    }
    let sftp = slot.lock().unwrap().clone().unwrap();
    let root = dir.path().join("files");
    std::fs::create_dir(&root).unwrap();
    let at = |name: &str| root.join(name).display().to_string();
    let go = AtomicBool::new(false);

    // Both ways, with a name that needs UTF-8, checking every byte.
    let data: Vec<u8> = (0..5_000_003u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let last = Mutex::new(0);
    let total = Some(data.len() as u64);
    sftp::upload(&sftp, &at("файл 1.bin"), &data[..], total, false, &go, |p| *last.lock().unwrap() = p.done).await.unwrap();
    assert_eq!(*last.lock().unwrap(), data.len() as u64);
    assert!(std::fs::read(at("файл 1.bin")).unwrap() == data);
    let mut back = std::io::Cursor::new(vec![]);
    sftp::download(&sftp, &at("файл 1.bin"), &mut back, &go, |_| {}).await.unwrap();
    assert!(back.into_inner() == data);
    sftp::upload(&sftp, &at("empty"), &b""[..], Some(0), false, &go, |_| {}).await.unwrap();

    // Replacing needs consent, shortens the file and keeps its mode.
    assert!(sftp::upload(&sftp, &at("файл 1.bin"), &b"x"[..], None, false, &go, |_| {}).await.is_err());
    std::fs::set_permissions(at("файл 1.bin"), PermissionsExt::from_mode(0o640)).unwrap();
    sftp::upload(&sftp, &at("файл 1.bin"), &b"short"[..], None, true, &go, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(at("файл 1.bin")).unwrap(), b"short");
    assert_eq!(std::fs::metadata(at("файл 1.bin")).unwrap().permissions().mode() & 0o777, 0o640);

    // A cancelled upload leaves nothing behind.
    let stop = AtomicBool::new(false);
    let cancelled = sftp::upload(&sftp, &at("half"), &data[..], None, false, &stop, |_| stop.store(true, Ordering::Relaxed)).await;
    assert_eq!(cancelled.unwrap_err(), sftp::CANCELLED);
    assert!(!root.join("half").exists());

    // Listing tells folders, files and links apart.
    std::fs::create_dir_all(root.join("tree/a/b")).unwrap();
    std::fs::write(root.join("tree/a/b/f"), "1").unwrap();
    std::fs::create_dir(root.join("precious")).unwrap();
    std::fs::write(root.join("precious/keep"), "1").unwrap();
    symlink(root.join("precious"), root.join("tree/a/link")).unwrap();
    symlink(root.join("precious"), root.join("dirlink")).unwrap();
    symlink("nowhere", root.join("broken")).unwrap();
    let listing = sftp::list(&sftp, &format!("{}/tree/..", at(""))).await.unwrap();
    assert_eq!(listing.path, root.canonicalize().unwrap().display().to_string());
    let get = |name: &str| listing.entries.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name}"));
    assert_eq!((get("tree").dir, get("tree").link), (true, false));
    assert_eq!((get("dirlink").dir, get("dirlink").link), (true, true));
    assert_eq!((get("broken").dir, get("broken").link), (false, true));
    assert_eq!((get("файл 1.bin").size, get("файл 1.bin").permissions.as_str()), (5, "rw-r-----"));
    assert!(get("empty").modified.is_some());

    // Renaming never replaces; deleting never follows links.
    assert!(sftp::rename(&sftp, &at("empty"), &at("файл 1.bin")).await.is_err());
    sftp::rename(&sftp, &at("empty"), &at("renamed")).await.unwrap();
    for name in ["tree", "dirlink", "broken", "renamed"] {
        sftp::remove(&sftp, &at(name)).await.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(root.join(name).symlink_metadata().is_err(), "{name}");
    }
    assert!(root.join("precious/keep").exists());
    assert!(sftp::list(&sftp, "/no/such").await.unwrap_err().contains("not found"));
    assert!(sftp::check_name("../x").is_err() && sftp::check_name("..").is_err());
}
