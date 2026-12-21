//! A shell on this device, in a pseudo-terminal: the same events and input
//! as an SSH terminal.

use std::io::{Read, Write};
use std::path::PathBuf;

use portable_pty::{ChildKiller, CommandBuilder, PtySize, native_pty_system};
use tokio::sync::mpsc;

use crate::ssh::{Event, Input, Ui};

const MAX_UNACKED: usize = 1 << 20;

/// The user's login shell; PowerShell on Windows.
fn shell(home: &Option<PathBuf>) -> CommandBuilder {
    #[cfg(windows)]
    let mut cmd = {
        let found = |name: &str| {
            std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
        };
        if found("pwsh.exe") {
            CommandBuilder::new("pwsh.exe")
        } else if found("powershell.exe") {
            CommandBuilder::new("powershell.exe")
        } else {
            CommandBuilder::new_default_prog()
        }
    };
    #[cfg(target_os = "android")]
    let mut cmd = CommandBuilder::new("/system/bin/sh");
    #[cfg(not(any(windows, target_os = "android")))]
    let mut cmd = CommandBuilder::new_default_prog();

    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    // Started from the Dock or the launcher, the app may have no locale.
    #[cfg(unix)]
    if std::env::var_os("LANG").is_none() {
        cmd.env("LANG", "en_US.UTF-8");
    }
    if let Some(home) = home {
        #[cfg(target_os = "android")]
        cmd.env("HOME", home);
        cmd.cwd(home);
    }
    cmd
}

/// Runs until the shell exits or the tab is closed, which ends the shell.
pub async fn run(home: Option<PathBuf>, ui: Ui, mut input: mpsc::UnboundedReceiver<Input>, (cols, rows): (u32, u32)) {
    let size = |cols: u32, rows: u32| PtySize { cols: cols.clamp(1, 1000) as u16, rows: rows.clamp(1, 1000) as u16, ..Default::default() };
    let fail = |e: anyhow::Error| format!("Could not start the shell: {e}");
    let result = async {
        let pty = native_pty_system().openpty(size(cols, rows)).map_err(fail)?;
        let mut child = pty.slave.spawn_command(shell(&home)).map_err(fail)?;
        drop(pty.slave);
        let _killer = Killer(child.clone_killer());
        let mut reader = pty.master.try_clone_reader().map_err(fail)?;
        let mut writer = pty.master.take_writer().map_err(fail)?;

        // Small, so that a reader nobody listens to stops reading.
        let (data, mut output) = mpsc::channel::<Vec<u8>>(8);
        std::thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(n @ 1..) = reader.read(&mut buffer) {
                if data.blocking_send(buffer[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        // On Windows the output does not end with the shell: wait for it instead.
        let (exited, mut exit) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = exited.send(child.wait().map(|s| s.exit_code()).ok());
        });
        ui.emit(Event::Ready);

        let mut unacked = 0usize;
        let mut code = None;
        let mut done = false;
        while !done {
            tokio::select! {
                chunk = output.recv(), if unacked < MAX_UNACKED => match chunk {
                    Some(chunk) => {
                        unacked += chunk.len();
                        ui.send(chunk);
                    }
                    // The shell is gone; its exit code comes next.
                    None => {
                        let status = tokio::time::timeout(std::time::Duration::from_secs(2), &mut exit).await;
                        code = Some(status.ok().and_then(Result::ok).flatten());
                        done = true;
                    }
                },
                status = &mut exit, if code.is_none() => {
                    code = Some(status.ok().flatten());
                    // What it printed last may still be on its way.
                    while let Ok(Some(chunk)) = tokio::time::timeout(std::time::Duration::from_millis(100), output.recv()).await {
                        ui.send(chunk);
                    }
                    done = true;
                },
                message = input.recv() => match message {
                    Some(Input::Data(bytes)) => {
                        if writer.write_all(&bytes).and_then(|_| writer.flush()).is_err() { done = true }
                    }
                    Some(Input::Resize(c, r)) => { let _ = pty.master.resize(size(c, r)); }
                    Some(Input::Ack(n)) => unacked = unacked.saturating_sub(n),
                    None => done = true,
                },
            }
        }
        Ok(code.flatten())
    }
    .await;
    ui.emit(match result {
        Ok(exit_code) => Event::Closed { error: None, exit_code },
        Err(error) => Event::Closed { error: Some(error), exit_code: None },
    });
}

/// Ends the shell when the session goes away, however it does.
struct Killer(Box<dyn ChildKiller + Send + Sync>);

impl Drop for Killer {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::Out;
    use std::time::Duration;

    async fn output(out: &mut mpsc::UnboundedReceiver<Out>, seen: &mut String, until: impl Fn(&str, &Option<Event>) -> bool) -> Option<Event> {
        loop {
            let message = tokio::time::timeout(Duration::from_secs(10), out.recv()).await.unwrap_or_else(|_| panic!("{seen:?}"));
            let event = match message.expect("closed") {
                Out::Data(d) => {
                    seen.push_str(&String::from_utf8_lossy(&d));
                    None
                }
                Out::Event(e) => Some(e),
            };
            if until(seen, &event) {
                return event;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shell_runs_in_home_and_reports_its_exit() {
        let home = tempfile::tempdir().unwrap();
        let (tx, mut out) = mpsc::unbounded_channel();
        let (input, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(Some(home.path().into()), Ui::new(tx), rx, (80, 24)));
        let mut seen = String::new();
        output(&mut out, &mut seen, |_, e| matches!(e, Some(Event::Ready))).await;
        input.send(Input::Resize(101, 37)).unwrap();
        input.send(Input::Data(b"stty size; pwd -P; echo $TERM $((6*7)); exit 3\n".to_vec())).unwrap();
        let end = output(&mut out, &mut seen, |_, e| matches!(e, Some(Event::Closed { .. }))).await;
        assert!(matches!(end, Some(Event::Closed { error: None, exit_code: Some(3) })), "{end:?}");
        assert!(seen.contains("37 101") && seen.contains("xterm-256color 42"), "{seen:?}");
        assert!(seen.contains(&*home.path().canonicalize().unwrap().to_string_lossy()), "{seen:?}");
        task.await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closing_the_tab_ends_the_shell() {
        let (tx, mut out) = mpsc::unbounded_channel();
        let (input, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(None, Ui::new(tx), rx, (80, 24)));
        let mut seen = String::new();
        input.send(Input::Data(b"echo pid=$$=\n".to_vec())).unwrap();
        let pid = |s: &str| s.split("pid=").filter_map(|p| p.split_once('=')).map(|(n, _)| n.to_string()).find(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        output(&mut out, &mut seen, |s, _| pid(s).is_some()).await;
        let pid = pid(&seen).unwrap();
        task.abort();
        let alive = || std::process::Command::new("kill").args(["-0", &pid]).status().unwrap().success();
        for _ in 0..50 {
            if !alive() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("shell {pid} still runs");
    }
}
