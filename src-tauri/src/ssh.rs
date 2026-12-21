//! SSH connections: host key check, authentication, interactive shell.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle, KeyboardInteractiveAuthResponse as Kbd};
use russh::keys::{Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, MethodKind, MethodSet};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use crate::vault::{Host, KnownHost, Vault};

/// The SFTP session of a connected files tab.
pub type SftpSlot = Arc<Mutex<Option<Arc<russh_sftp::client::SftpSession>>>>;
pub type SharedVault = Arc<Mutex<Vault>>;

/// Stop reading from the server while the terminal is this far behind.
const MAX_UNACKED: usize = 1 << 20;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PROMPTS: usize = 3;

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    Status { text: String },
    HostKey { address: String, port: u16, algorithm: String, fingerprint: String, previous: Option<String> },
    Ask { title: String, note: String, fields: Vec<Field>, can_save: bool },
    Ready,
    /// How a sync ended; `changed`: something here came from other devices.
    Synced { outcome: crate::sync::Outcome, changed: bool },
    Closed { error: Option<String>, exit_code: Option<u32> },
}

#[derive(Serialize, Clone, Debug)]
pub struct Field {
    pub label: String,
    pub secret: bool,
}

pub enum Out {
    Event(Event),
    Data(Vec<u8>),
}

#[derive(Deserialize, Default)]
pub struct Reply {
    pub accept: bool,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub save: bool,
}

pub enum Input {
    Data(Vec<u8>),
    Resize(u32, u32),
    Ack(usize),
}

/// Talks to the UI: emits events and waits for answers to questions.
#[derive(Clone)]
pub struct Ui {
    out: mpsc::UnboundedSender<Out>,
    pending: Arc<Mutex<Option<oneshot::Sender<Reply>>>>,
    /// Nobody is there to answer: questions fail with an explanation.
    quiet: bool,
}

impl Ui {
    pub fn new(out: mpsc::UnboundedSender<Out>) -> Self {
        Self { out, pending: Default::default(), quiet: false }
    }

    pub fn quiet(out: mpsc::UnboundedSender<Out>) -> Self {
        Self { quiet: true, ..Self::new(out) }
    }

    pub fn emit(&self, event: Event) {
        let _ = self.out.send(Out::Event(event));
    }

    pub fn send(&self, data: Vec<u8>) {
        let _ = self.out.send(Out::Data(data));
    }

    pub fn status(&self, text: impl Into<String>) {
        self.emit(Event::Status { text: text.into() });
    }

    async fn ask(&self, event: Event) -> Result<Reply, String> {
        if self.quiet {
            return Err(match event {
                Event::HostKey { .. } => "The server's key is new or has changed. Press Sync now to check it.",
                _ => "The server asks for a password. Save it in the host's settings to sync automatically.",
            }
            .into());
        }
        let (tx, rx) = oneshot::channel();
        *self.pending.lock().unwrap() = Some(tx);
        self.emit(event);
        match rx.await {
            Ok(reply) if reply.accept => Ok(reply),
            _ => Err("Connection cancelled".into()),
        }
    }

    pub fn reply(&self, reply: Reply) {
        if let Some(tx) = self.pending.lock().unwrap().take() {
            let _ = tx.send(reply);
        }
    }
}

pub struct Client {
    ui: Ui,
    vault: SharedVault,
    address: String,
    port: u16,
    /// Why the host key was turned down, to show instead of russh's error.
    refusal: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, server: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let key = match server {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            // Certificates are never offered: see `host_key_certificates`.
            _ => return Ok(false),
        };
        let line = key.to_openssh().map_err(russh::keys::Error::from)?;
        let line = line.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        let found = KnownHost {
            address: self.address.clone(),
            port: self.port,
            algorithm: key.algorithm().to_string(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            key: line,
        };
        let known = known_for(&self.vault, &self.address, self.port);
        if known.iter().any(|k| k.key == found.key) {
            return Ok(true);
        }
        let answer = self
            .ui
            .ask(Event::HostKey {
                address: self.address.clone(),
                port: self.port,
                algorithm: found.algorithm.clone(),
                fingerprint: found.fingerprint.clone(),
                previous: known.first().map(|k| k.fingerprint.clone()),
            })
            .await;
        let saved = answer.and_then(|_| {
            self.vault.lock().unwrap().update(|d| {
                d.known.retain(|k| !(k.address == found.address && k.port == found.port));
                d.known.push(found);
                Ok(())
            })
        });
        if let Err(e) = saved {
            *self.refusal.lock().unwrap() = Some(e);
            return Ok(false);
        }
        Ok(true)
    }
}

fn known_for(vault: &SharedVault, address: &str, port: u16) -> Vec<KnownHost> {
    let vault = vault.lock().unwrap();
    vault.data.known.iter().filter(|k| k.address == address && k.port == port).cloned().collect()
}

fn config(known: &[KnownHost]) -> client::Config {
    let mut config = client::Config {
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 3,
        nodelay: true,
        ..Default::default()
    };
    // Ask for the algorithm we already trust first, or a server with several
    // host keys would look like it had changed its key.
    let mut order: Vec<Algorithm> = config.preferred.key.to_vec();
    order.sort_by_key(|a| !known.iter().any(|k| same_family(&k.algorithm, a)));
    config.preferred.key = order.into();
    config
}

fn same_family(known: &str, algorithm: &Algorithm) -> bool {
    match algorithm {
        Algorithm::Rsa { .. } => known.contains("rsa"),
        other => known == other.to_string(),
    }
}

pub async fn open(host: &Host, vault: &SharedVault, ui: &Ui) -> Result<Handle<Client>, String> {
    let key = match &host.key_id {
        Some(id) => {
            let vault = vault.lock().unwrap();
            let stored = vault.data.keys.iter().find(|k| &k.id == id);
            Some(crate::keys::load(stored.ok_or("This host's key was deleted. Choose another one in the host's settings.")?)?)
        }
        None => None,
    };
    ui.status(format!("Connecting to {}:{}", host.address, host.port));
    let tcp = tokio::net::TcpStream::connect((host.address.as_str(), host.port));
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, tcp)
        .await
        .map_err(|_| format!("{}:{} is not responding", host.address, host.port))?
        .map_err(|e| connect_error(host, e))?;
    let _ = tcp.set_nodelay(true);

    ui.status("Verifying the server");
    let refusal = Arc::new(Mutex::new(None));
    let client = Client {
        ui: ui.clone(),
        vault: vault.clone(),
        address: host.address.clone(),
        port: host.port,
        refusal: refusal.clone(),
    };
    let config = config(&known_for(vault, &host.address, host.port));
    let mut handle = match client::connect_stream(Arc::new(config), tcp, client).await {
        Ok(handle) => handle,
        Err(e) => {
            let reason = refusal.lock().unwrap().take();
            return Err(reason.unwrap_or_else(|| format!("SSH error: {e}")));
        }
    };
    ui.status(format!("Signing in as {}", host.username));
    authenticate(&mut handle, host, key, vault, ui).await?;
    Ok(handle)
}

fn connect_error(host: &Host, e: std::io::Error) -> String {
    use std::io::ErrorKind::*;
    let at = format!("{}:{}", host.address, host.port);
    match e.kind() {
        ConnectionRefused => format!("{at} refused the connection. Check the port and that the SSH server is running."),
        HostUnreachable | NetworkUnreachable => format!("{at} is unreachable from this network"),
        _ if e.to_string().contains("lookup") => format!("Address {} not found", host.address),
        _ => format!("Could not connect to {at}: {e}"),
    }
}

enum Step {
    Done,
    Next(MethodSet, bool),
}

async fn authenticate(
    ssh: &mut Handle<Client>,
    host: &Host,
    mut key: Option<PrivateKey>,
    vault: &SharedVault,
    ui: &Ui,
) -> Result<(), String> {
    let user = host.username.as_str();
    let fail = |e: russh::Error| format!("Sign-in error: {e}");
    let step = |r: client::AuthResult| match r {
        client::AuthResult::Success => Step::Done,
        client::AuthResult::Failure { remaining_methods, partial_success } => {
            Step::Next(remaining_methods, partial_success)
        }
    };
    let mut saved = host.password.clone();
    let mut key_refused = false;
    let mut prompts = 0;
    let mut state = step(ssh.authenticate_none(user).await.map_err(fail)?);

    loop {
        let methods = match state {
            Step::Done => return Ok(()),
            Step::Next(methods, partial) => {
                if partial {
                    prompts = 0;
                }
                methods
            }
        };
        let has = |kind: MethodKind| methods.contains(&kind);

        if has(MethodKind::PublicKey) && key.is_some() {
            let key = Arc::new(key.take().unwrap());
            let hash = match ssh.best_supported_rsa_hash().await.map_err(fail)? {
                Some(hash) => hash,
                None => Some(HashAlg::Sha256),
            };
            let key = PrivateKeyWithHashAlg::new(key, hash);
            state = step(ssh.authenticate_publickey(user, key).await.map_err(fail)?);
            key_refused = matches!(state, Step::Next(_, false));
        } else if has(MethodKind::Password) && saved.is_some() {
            let password = saved.take().unwrap();
            state = step(ssh.authenticate_password(user, password).await.map_err(fail)?);
        } else if has(MethodKind::Password) && prompts < MAX_PROMPTS {
            let note = match (prompts, key_refused, host.password.is_some()) {
                (1.., _, _) => "Wrong password, try again",
                (_, true, _) => "The server did not accept the key",
                (_, _, true) => "The saved password did not work",
                _ => "",
            };
            prompts += 1;
            let reply = ui
                .ask(Event::Ask {
                    title: format!("Password for {user}@{}", host.address),
                    note: note.into(),
                    fields: vec![Field { label: "Password".into(), secret: true }],
                    can_save: true,
                })
                .await?;
            let password = reply.values.into_iter().next().unwrap_or_default();
            let result = ssh.authenticate_password(user, password.clone()).await.map_err(fail)?;
            state = step(result);
            let accepted = matches!(state, Step::Done | Step::Next(_, true));
            if accepted && reply.save {
                vault.lock().unwrap().update(|d| {
                    if let Some(h) = d.hosts.iter_mut().find(|h| h.id == host.id) {
                        h.password = Some(password);
                    }
                    Ok(())
                })?;
            }
        } else if has(MethodKind::KeyboardInteractive) && prompts < MAX_PROMPTS {
            prompts += 1;
            let mut answer = ssh.authenticate_keyboard_interactive_start(user, None).await.map_err(fail)?;
            state = loop {
                match answer {
                    Kbd::Success => break Step::Done,
                    Kbd::Failure { remaining_methods, partial_success } => {
                        break Step::Next(remaining_methods, partial_success);
                    }
                    Kbd::InfoRequest { name, instructions, prompts: asked } => {
                        let values = if asked.is_empty() {
                            vec![]
                        } else if asked.len() == 1 && !asked[0].echo && is_password(&asked[0].prompt) && saved.is_some() {
                            vec![saved.take().unwrap()]
                        } else {
                            let fields: Vec<_> = asked
                                .iter()
                                .map(|p| Field { label: p.prompt.trim().trim_end_matches(':').into(), secret: !p.echo })
                                .collect();
                            let title = if name.is_empty() { format!("Sign in to {}", host.address) } else { name };
                            let event = Event::Ask { title, note: instructions, fields, can_save: false };
                            let mut values = ui.ask(event).await?.values;
                            values.resize(asked.len(), String::new());
                            values
                        };
                        answer = ssh.authenticate_keyboard_interactive_respond(values).await.map_err(fail)?;
                    }
                }
            };
        } else {
            return Err(match (key_refused, prompts) {
                (true, 0) => "The server did not accept the key, and password sign-in is off. Install the public key on the server.",
                (_, 0) if has(MethodKind::PublicKey) => "The server only accepts keys. Choose a key in the host's settings.",
                _ => "The server refused the sign-in. Check the username, password and key.",
            }
            .into());
        }
    }
}

fn is_password(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    prompt.contains("password") || prompt.contains("пароль")
}

/// Runs an interactive shell until either side closes it.
pub async fn shell(
    host: Host,
    vault: SharedVault,
    ui: Ui,
    mut input: mpsc::UnboundedReceiver<Input>,
    (mut cols, mut rows): (u32, u32),
) {
    let result = async {
        let ssh = open(&host, &vault, &ui).await?;
        let fail = |e: russh::Error| format!("Could not open the terminal: {e}");
        // The window may have been resized while we were connecting.
        let mut early = vec![];
        while let Ok(message) = input.try_recv() {
            match message {
                Input::Resize(c, r) => (cols, rows) = (c, r),
                Input::Data(data) => early.push(data),
                Input::Ack(_) => {}
            }
        }
        let channel = ssh.channel_open_session().await.map_err(fail)?;
        channel.request_pty(false, "xterm-256color", cols, rows, 0, 0, &[]).await.map_err(fail)?;
        channel.request_shell(false).await.map_err(fail)?;
        let (mut reader, writer) = channel.split();
        for data in early {
            writer.data_bytes(data).await.map_err(fail)?;
        }
        ui.emit(Event::Ready);

        let mut unacked = 0usize;
        let mut exit_code = None;
        let mut clean = false;
        loop {
            tokio::select! {
                message = reader.wait(), if unacked < MAX_UNACKED => match message {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        unacked += data.len();
                        let _ = ui.out.send(Out::Data(data.to_vec()));
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => {
                        exit_code = Some(exit_status);
                        clean = true;
                    }
                    Some(ChannelMsg::ExitSignal { .. }) | Some(ChannelMsg::Close) => clean = true,
                    Some(_) => {}
                    None => break,
                },
                message = input.recv() => match message {
                    Some(Input::Data(data)) => {
                        if writer.data_bytes(data).await.is_err() { break }
                    }
                    Some(Input::Resize(c, r)) => { let _ = writer.window_change(c, r, 0, 0).await; }
                    Some(Input::Ack(n)) => unacked = unacked.saturating_sub(n),
                    None => { clean = true; break }
                },
            }
        }
        let _ = ssh.disconnect(russh::Disconnect::ByApplication, "", "").await;
        if clean { Ok(exit_code) } else { Err("Connection lost".to_string()) }
    }
    .await;
    ui.emit(match result {
        Ok(exit_code) => Event::Closed { error: None, exit_code },
        Err(error) => Event::Closed { error: Some(error), exit_code: None },
    });
}

pub async fn sftp(ssh: &Handle<Client>) -> Result<russh_sftp::client::SftpSession, String> {
    let fail = |e: russh::Error| format!("Could not open SFTP: {e}");
    let channel = ssh.channel_open_session().await.map_err(fail)?;
    channel.request_subsystem(true, "sftp").await.map_err(fail)?;
    let config = russh_sftp::client::Config { request_timeout_secs: 30, ..Default::default() };
    russh_sftp::client::SftpSession::new_with_config(channel.into_stream(), config)
        .await
        .map_err(|_| "The server does not support SFTP".into())
}

/// Opens SFTP, puts it in `slot` and keeps the connection until it drops.
pub async fn files(host: Host, vault: SharedVault, ui: Ui, slot: SftpSlot) {
    let result: Result<(), String> = async {
        let ssh = open(&host, &vault, &ui).await?;
        ui.status("Opening files");
        let sftp = sftp(&ssh).await?;
        *slot.lock().unwrap() = Some(Arc::new(sftp));
        ui.emit(Event::Ready);
        while !ssh.is_closed() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Err("Connection lost".into())
    }
    .await;
    slot.lock().unwrap().take();
    ui.emit(Event::Closed { error: result.err(), exit_code: None });
}

/// Adds a public key to ~/.ssh/authorized_keys, like ssh-copy-id.
pub async fn install_key(host: Host, public: String, vault: SharedVault, ui: Ui) {
    let result = async {
        let ssh = open(&host, &vault, &ui).await?;
        ui.status("Installing the key");
        let fail = |e: russh::Error| format!("Could not install the key: {e}");
        let mut channel = ssh.channel_open_session().await.map_err(fail)?;
        // The script goes to stdin, so the user's login shell never parses it.
        channel.exec(true, "sh").await.map_err(fail)?;
        channel.data_bytes(install_script(&public)).await.map_err(fail)?;
        channel.eof().await.map_err(fail)?;
        let (mut code, mut stderr) = (None, vec![]);
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
                _ => {}
            }
        }
        let _ = ssh.disconnect(russh::Disconnect::ByApplication, "", "").await;
        match code {
            Some(0) => Ok(()),
            _ => Err(format!("The server did not accept the key: {}", String::from_utf8_lossy(&stderr).trim())),
        }
    }
    .await;
    ui.emit(Event::Closed { exit_code: result.is_ok().then_some(0), error: result.err() });
}

fn install_script(public: &str) -> String {
    let line = public.replace('\'', r"'\''");
    format!(
        "set -e\numask 077\nkey='{line}'\nf=\"$HOME/.ssh/authorized_keys\"\nmkdir -p \"$HOME/.ssh\"\ntouch \"$f\"\n\
         grep -qxF \"$key\" \"$f\" && exit 0\n\
         [ -z \"$(tail -c1 \"$f\")\" ] || echo >> \"$f\"\n\
         printf '%s\\n' \"$key\" >> \"$f\"\n"
    )
}

#[cfg(test)]
#[path = "ssh_tests.rs"]
pub mod tests;
