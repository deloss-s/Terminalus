mod keys;
mod sftp;
mod ssh;
mod vault;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};
use tokio::sync::mpsc;

use keys::KeyView;
use ssh::{Event, Input, Out, Reply, SftpSlot, SharedVault, Ui};
use vault::{Data, Host, KnownHost, StoredKey, Vault};

struct Session {
    ui: Ui,
    input: mpsc::UnboundedSender<Input>,
    sftp: SftpSlot,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct App {
    vault: Result<SharedVault, String>,
    sessions: Mutex<HashMap<String, Session>>,
    /// Running transfers: setting the flag stops one.
    transfers: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl App {
    fn vault(&self) -> Result<&SharedVault, String> {
        self.vault.as_ref().map_err(Clone::clone)
    }

    fn update<T>(&self, change: impl FnOnce(&mut Data) -> Result<T, String>) -> Result<T, String> {
        self.vault()?.lock().unwrap().update(change)
    }

    fn host(&self, id: &str) -> Result<Host, String> {
        let vault = self.vault()?.lock().unwrap();
        vault.data.hosts.iter().find(|h| h.id == id).cloned().ok_or("Хост не найден".into())
    }

    fn key(&self, id: &str) -> Result<StoredKey, String> {
        let vault = self.vault()?.lock().unwrap();
        vault.data.keys.iter().find(|k| k.id == id).cloned().ok_or("Ключ не найден".into())
    }

    fn sftp(&self, id: &str) -> Result<Arc<russh_sftp::client::SftpSession>, String> {
        let sessions = self.sessions.lock().unwrap();
        let sftp = sessions.get(id).and_then(|s| s.sftp.lock().unwrap().clone());
        sftp.ok_or("Нет соединения с сервером".into())
    }

    fn send(&self, id: &str, input: Input) {
        if let Some(session) = self.sessions.lock().unwrap().get(id) {
            let _ = session.input.send(input);
        }
    }
}

/// What the interface sees: secrets stay on this side.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostView {
    id: String,
    label: String,
    address: String,
    port: u16,
    username: String,
    group: String,
    key_id: Option<String>,
    has_password: bool,
}

#[derive(Serialize)]
struct Snapshot {
    hosts: Vec<HostView>,
    keys: Vec<KeyView>,
    known: Vec<KnownHost>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostInput {
    id: Option<String>,
    label: String,
    address: String,
    port: u16,
    username: String,
    group: String,
    key_id: Option<String>,
    /// None keeps the saved password, an empty string removes it.
    password: Option<String>,
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[tauri::command(async)]
fn snapshot(app: State<App>) -> Result<Snapshot, String> {
    let vault = app.vault()?.lock().unwrap();
    let hosts = vault
        .data
        .hosts
        .iter()
        .map(|h| HostView {
            id: h.id.clone(),
            label: h.label.clone(),
            address: h.address.clone(),
            port: h.port,
            username: h.username.clone(),
            group: h.group.clone(),
            key_id: h.key_id.clone(),
            has_password: h.password.is_some(),
        })
        .collect();
    let keys = vault.data.keys.iter().map(keys::view).collect::<Result<_, _>>()?;
    Ok(Snapshot { hosts, keys, known: vault.data.known.clone() })
}

#[tauri::command(async)]
fn save_host(app: State<App>, host: HostInput) -> Result<String, String> {
    let address = host.address.trim().to_string();
    let username = host.username.trim().to_string();
    if address.is_empty() || address.contains(char::is_whitespace) {
        return Err("Укажите адрес сервера".into());
    }
    if username.is_empty() {
        return Err("Укажите имя пользователя".into());
    }
    if host.port == 0 {
        return Err("Порт должен быть от 1 до 65535".into());
    }
    let label = match host.label.trim() {
        "" => address.clone(),
        label => label.to_string(),
    };
    app.update(|d| {
        let old = host.id.as_ref().and_then(|id| d.hosts.iter().position(|h| &h.id == id));
        let password = match host.password {
            Some(p) if p.is_empty() => None,
            Some(p) => Some(p),
            None => old.and_then(|i| d.hosts[i].password.clone()),
        };
        let saved = Host {
            id: old.map_or_else(new_id, |i| d.hosts[i].id.clone()),
            label,
            address,
            port: host.port,
            username,
            group: host.group.trim().to_string(),
            key_id: host.key_id,
            password,
        };
        let id = saved.id.clone();
        match old {
            Some(i) => d.hosts[i] = saved,
            None => d.hosts.push(saved),
        }
        Ok(id)
    })
}

#[tauri::command(async)]
fn delete_host(app: State<App>, id: String) -> Result<(), String> {
    app.update(|d| {
        d.hosts.retain(|h| h.id != id);
        Ok(())
    })
}

#[tauri::command(async)]
fn forget_known(app: State<App>, address: String, port: u16) -> Result<(), String> {
    app.update(|d| {
        d.known.retain(|k| !(k.address == address && k.port == port));
        Ok(())
    })
}

fn add_key(app: &App, name: &str, key: &russh::keys::PrivateKey) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Укажите название ключа".into());
    }
    let stored = StoredKey {
        id: new_id(),
        name: name.into(),
        private: keys::export(key, "")?,
        created: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    };
    let public = keys::public_line(key)?;
    let body = |line: &str| line.split_whitespace().nth(1).map(str::to_string);
    app.update(|d| {
        for other in &d.keys {
            if body(&keys::view(other)?.public) == body(&public) {
                return Err(format!("Этот ключ уже сохранён как «{}»", other.name));
            }
        }
        let id = stored.id.clone();
        d.keys.push(stored);
        Ok(id)
    })
}

#[tauri::command(async)]
fn generate_key(app: State<App>, name: String, kind: String, comment: String) -> Result<String, String> {
    let comment = if comment.trim().is_empty() { &name } else { &comment };
    add_key(&app, &name, &keys::generate(&kind, comment)?)
}

#[tauri::command(async)]
fn import_key(app: State<App>, name: String, text: String, passphrase: String) -> Result<String, String> {
    add_key(&app, &name, &keys::parse(&text, Some(&passphrase))?)
}

/// Renames a key and sets the comment shown in its public line.
#[tauri::command(async)]
fn update_key(app: State<App>, id: String, name: String, comment: String) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Укажите название ключа".into());
    }
    app.update(|d| {
        let stored = d.keys.iter_mut().find(|k| k.id == id).ok_or("Ключ не найден")?;
        let mut key = keys::load(stored)?;
        key.set_comment(keys::clean(&comment));
        stored.private = keys::export(&key, "")?;
        stored.name = name.trim().into();
        Ok(())
    })
}

#[tauri::command(async)]
fn delete_key(app: State<App>, id: String) -> Result<(), String> {
    app.update(|d| {
        d.keys.retain(|k| k.id != id);
        for host in d.hosts.iter_mut().filter(|h| h.key_id.as_ref() == Some(&id)) {
            host.key_id = None;
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn export_key(app: State<App>, id: String, passphrase: String) -> Result<String, String> {
    keys::export(&keys::load(&app.key(&id)?)?, &passphrase)
}

/// Writes the key to Downloads without replacing anything there.
#[tauri::command(async)]
fn export_key_file(handle: tauri::AppHandle, app: State<App>, id: String, passphrase: String) -> Result<String, String> {
    let stored = app.key(&id)?;
    let pem = keys::export(&keys::load(&stored)?, &passphrase)?;
    let dir = handle.path().download_dir().map_err(|e| e.to_string())?;
    let safe = |c: char| if c.is_alphanumeric() || "-_".contains(c) { c } else { '_' };
    let name: String = stored.name.chars().map(safe).collect();
    for n in 1..1000 {
        let suffix = if n == 1 { String::new() } else { format!("-{n}") };
        let path = dir.join(format!("{name}{suffix}.key"));
        match vault::write_private(&path, pem.as_bytes()) {
            Ok(()) => return Ok(path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Не удалось сохранить файл: {e}")),
        }
    }
    Err("Не удалось подобрать имя файла".into())
}

enum Job {
    Shell(u32, u32),
    InstallKey(String),
    Files,
}

fn start(app: &App, host: Host, job: Job, events: Channel<Event>, data: Option<Channel<InvokeResponseBody>>) -> Result<String, String> {
    let vault = app.vault()?.clone();
    let (out, mut outgoing) = mpsc::unbounded_channel();
    let (input, incoming) = mpsc::unbounded_channel();
    let ui = Ui::new(out);
    tauri::async_runtime::spawn(async move {
        while let Some(message) = outgoing.recv().await {
            let _ = match (message, &data) {
                (Out::Event(event), _) => events.send(event),
                (Out::Data(bytes), Some(data)) => data.send(InvokeResponseBody::Raw(bytes)),
                _ => Ok(()),
            };
        }
    });
    let job_ui = ui.clone();
    let sftp = SftpSlot::default();
    let slot = sftp.clone();
    let task = tauri::async_runtime::spawn(async move {
        match job {
            Job::Shell(cols, rows) => ssh::shell(host, vault, job_ui, incoming, (cols, rows)).await,
            Job::InstallKey(public) => ssh::install_key(host, public, vault, job_ui).await,
            Job::Files => ssh::files(host, vault, job_ui, slot).await,
        }
    });
    let id = new_id();
    app.sessions.lock().unwrap().insert(id.clone(), Session { ui, input, sftp, task });
    Ok(id)
}

#[tauri::command(async)]
fn connect(
    app: State<App>,
    host_id: String,
    cols: u32,
    rows: u32,
    events: Channel<Event>,
    data: Channel<InvokeResponseBody>,
) -> Result<String, String> {
    start(&app, app.host(&host_id)?, Job::Shell(cols, rows), events, Some(data))
}

#[tauri::command(async)]
fn install_key(app: State<App>, host_id: String, key_id: String, events: Channel<Event>) -> Result<String, String> {
    let public = keys::view(&app.key(&key_id)?)?.public;
    start(&app, app.host(&host_id)?, Job::InstallKey(public), events, None)
}

#[tauri::command(async)]
fn open_files(app: State<App>, host_id: String, events: Channel<Event>) -> Result<String, String> {
    start(&app, app.host(&host_id)?, Job::Files, events, None)
}

#[tauri::command]
async fn sftp_list(app: State<'_, App>, id: String, path: String) -> Result<sftp::Listing, String> {
    sftp::list(&*app.sftp(&id)?, &path).await
}

#[tauri::command]
async fn sftp_mkdir(app: State<'_, App>, id: String, dir: String, name: String) -> Result<(), String> {
    let path = sftp::join(&dir, sftp::check_name(&name)?);
    app.sftp(&id)?.create_dir(path).await.map_err(sftp::explain)
}

#[tauri::command]
async fn sftp_rename(app: State<'_, App>, id: String, dir: String, from: String, to: String) -> Result<(), String> {
    let to = sftp::join(&dir, sftp::check_name(&to)?);
    sftp::rename(&*app.sftp(&id)?, &sftp::join(&dir, &from), &to).await
}

#[tauri::command]
async fn sftp_remove(app: State<'_, App>, id: String, dir: String, name: String) -> Result<(), String> {
    sftp::remove(&*app.sftp(&id)?, &sftp::join(&dir, sftp::check_name(&name)?)).await
}

#[derive(Serialize)]
struct LocalFile {
    source: String,
    name: String,
}

/// Names files the user picked or dropped. On Android a source is a content
/// URI, and only the system knows the file's name.
#[tauri::command(async)]
fn describe_files(handle: AppHandle, sources: Vec<String>) -> Vec<LocalFile> {
    let name = |source: &str| handle.path().file_name(source).unwrap_or_else(|| "file".into());
    sources.into_iter().map(|source| LocalFile { name: name(&source), source }).collect()
}

#[tauri::command(async)]
fn pick_files(handle: AppHandle) -> Vec<LocalFile> {
    let picked = handle.dialog().file().blocking_pick_files().unwrap_or_default();
    describe_files(handle, picked.iter().map(FilePath::to_string).collect())
}

fn open_local(handle: &AppHandle, path: FilePath, write: bool) -> Result<std::fs::File, String> {
    let mut options = OpenOptions::new();
    options.read(!write).write(write).create(write).truncate(write);
    handle.fs().open(path, options).map_err(|e| format!("Не удалось открыть файл на устройстве: {e}"))
}

/// Registers a transfer for as long as it runs.
struct Transfer<'a>(&'a App, String, Arc<AtomicBool>);

impl<'a> Transfer<'a> {
    fn new(app: &'a App, id: String) -> Self {
        let flag = Arc::new(AtomicBool::new(false));
        app.transfers.lock().unwrap().insert(id.clone(), flag.clone());
        Self(app, id, flag)
    }
}

impl Drop for Transfer<'_> {
    fn drop(&mut self) {
        self.0.transfers.lock().unwrap().remove(&self.1);
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn sftp_upload(
    handle: AppHandle,
    app: State<'_, App>,
    id: String,
    transfer: String,
    source: String,
    dir: String,
    name: String,
    overwrite: bool,
    progress: Channel<sftp::Progress>,
) -> Result<(), String> {
    let transfer = Transfer::new(&app, transfer);
    let path = sftp::join(&dir, sftp::check_name(&name)?);
    let sftp = app.sftp(&id)?;
    let Ok(source) = source.parse::<FilePath>();
    let file = open_local(&handle, source, false)?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("Папки загружать пока нельзя, выберите файлы".into());
    }
    // A content URI may be a pipe, which has no length.
    let total = meta.is_file().then(|| meta.len());
    let report = |p| drop(progress.send(p));
    sftp::upload(&sftp, &path, tokio::fs::File::from_std(file), total, overwrite, &transfer.2, report).await
}

/// Asks where to save, then downloads. Returns false if the user backed out.
#[tauri::command]
async fn sftp_download(
    handle: AppHandle,
    app: State<'_, App>,
    id: String,
    transfer: String,
    dir: String,
    name: String,
    progress: Channel<sftp::Progress>,
) -> Result<bool, String> {
    let transfer = Transfer::new(&app, transfer);
    let sftp = app.sftp(&id)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    handle.dialog().file().set_file_name(&name).save_file(move |path| drop(tx.send(path)));
    let Some(target) = rx.await.ok().flatten() else { return Ok(false) };
    let local = target.as_path().map(|p| p.to_path_buf());
    let file = open_local(&handle, target, true)?;
    let report = |p| drop(progress.send(p));
    let path = sftp::join(&dir, &name);
    let result = sftp::download(&sftp, &path, tokio::fs::File::from_std(file), &transfer.2, report).await;
    if let (Err(_), Some(local)) = (&result, local) {
        let _ = std::fs::remove_file(local);
    }
    result.map(|_| true)
}

#[tauri::command]
fn sftp_cancel(app: State<App>, transfer: String) {
    if let Some(flag) = app.transfers.lock().unwrap().get(&transfer) {
        flag.store(true, Ordering::Relaxed);
    }
}

// The next four run on the main thread on purpose: order matters for input.

#[tauri::command]
fn session_write(app: State<App>, id: String, data: String) {
    app.send(&id, Input::Data(data.into_bytes()));
}

#[tauri::command]
fn session_resize(app: State<App>, id: String, cols: u32, rows: u32) {
    app.send(&id, Input::Resize(cols, rows));
}

#[tauri::command]
fn session_ack(app: State<App>, id: String, bytes: usize) {
    app.send(&id, Input::Ack(bytes));
}

#[tauri::command]
fn session_reply(app: State<App>, id: String, reply: Reply) {
    if let Some(session) = app.sessions.lock().unwrap().get(&id) {
        session.ui.reply(reply);
    }
}

#[tauri::command]
fn session_close(app: State<App>, id: String) {
    if let Some(session) = app.sessions.lock().unwrap().remove(&id) {
        session.task.abort();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let vault = app
                .path()
                .app_data_dir()
                .map_err(|e| e.to_string())
                .and_then(|dir| Vault::open(&dir))
                .map(|v| Arc::new(Mutex::new(v)));
            app.manage(App { vault, sessions: Default::default(), transfers: Default::default() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot, save_host, delete_host, forget_known, generate_key, import_key, update_key, delete_key,
            export_key, export_key_file, connect, install_key, session_write, session_resize, session_ack,
            session_reply, session_close, open_files, sftp_list, sftp_mkdir, sftp_rename, sftp_remove, sftp_upload,
            sftp_download, sftp_cancel, pick_files, describe_files,
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}
