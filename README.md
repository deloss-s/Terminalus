<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="128" alt="Terminalus icon"></p>

<h1 align="center">Terminalus</h1>

An SSH client for macOS, Windows and Android from one codebase: Tauri 2, a Rust core (`russh`), and a Svelte and `xterm.js` interface.

<p>
  <img src="docs/hosts-dark.webp" width="49%" alt="Hosts in the dark theme">
  <img src="docs/hosts-light.webp" width="49%" alt="Hosts in the light theme">
</p>

- Hosts as cards or a list in collapsible groups, arranged by dragging after pressing the arrange button, search, quick connect with `user@address`, terminals in tabs. The `+` in the tab bar opens a terminal or SFTP on any server, listed by group in the same order. Drag a tab to an edge of the window for a split screen, and back to the tab bar to undo it.
- Terminal opens a shell on the device itself: the login shell on macOS, PowerShell on Windows, `sh` in the app's folder on Android. Each press opens another one, as does Local under the `+`.
- Sign-in with a key, a password or keyboard-interactive (2FA). The server's fingerprint is checked on first connection, and a changed key triggers a warning.
- Files over SFTP: browse, upload (on a computer also by drag and drop) and download with progress, create folders, rename, delete.
- Keys: generate Ed25519, ECDSA and RSA, import OpenSSH, PEM and PuTTY (as text or a file), export with a passphrase, install on a server.
- Sync between devices through one of your own servers, and export and import of everything as one encrypted file.
- 17 colour themes (Catppuccin, Tokyo Night, Dracula, Nord, Gruvbox and others). The app has one for light and one for dark, switched by the system or by hand; the terminal has its own, which does not change with them.
- Six bundled Nerd Fonts, font size.
- On a computer the window opens where it was, at the same size.
- Android: a row with Ctrl, Tab, Esc, Alt and arrows under the terminal, long press to select, pinch to zoom, layouts for a folded and unfolded screen. A foreground service keeps open sessions alive. Android 17 asks for local network access on the first connection; without it, servers at home do not respond.

## Build

```sh
brew install rustup node mingw-w64 makensis
rustup default stable
rustup target add x86_64-pc-windows-gnu aarch64-linux-android
./build.sh              # all platforms, output in release/
./build.sh android      # just one
./build.sh publish      # release v<version> with the packages on the git server and GitHub
```

Xcode is not needed, Command Line Tools are enough. Android needs JDK 17, the SDK and the NDK.
The git server keeps only the latest release, GitHub keeps all of them.
The APK is signed with `src-tauri/gen/android/keystore.properties` and `release.jks`. They are not in git, but do not lose them: without them an update will not install over the existing app.

## Development

```sh
npm install
npm run tauri dev
npm test && (cd src-tauri && cargo test)   # starts a temporary sshd on loopback
```

## Where the data is

Everything is in one folder, shown in Settings:

| Platform | Folder |
|---|---|
| macOS | `~/Library/Application Support/net.delosss.terminalus` |
| Windows | `%APPDATA%\net.delosss.terminalus` |
| Android | the app's private folder |

- `vault.bin`: hosts, passwords, SSH keys and known hosts, encrypted with XChaCha20-Poly1305.
- `settings.json`: app theme, terminal theme, font and size, collapsed groups, order of groups and hosts, list options.
- `window.json` (macOS and Windows): size and position of the window.
- `vault.key`: the key that opens `vault.bin`.

Copy the folder to move everything to another computer. Anyone who has both files can read the passwords and SSH keys, so treat a copy of the folder as a secret.

Versions up to 0.3.0 kept the key in the macOS Keychain or the Windows Credential Manager. It is copied into the folder the first time a newer version opens an existing vault.

## Sync, export and import

Settings → Sync: choose one of your hosts and a sync password, then the same host and password on every other device. The app keeps one file on that server, `~/.terminalus/sync.bin`, over SFTP. It syncs on start, a few seconds after a change, when you return to the app, and every 5 minutes while it is open.

- Synced: hosts, passwords, SSH keys, known hosts, groups and the arrangement. Not synced: themes, font and other settings.
- Devices merge record by record, the later change wins and deletions spread. A server or key added by hand on two devices becomes one.
- The file is encrypted with XChaCha20-Poly1305, with a key made from the password by Argon2id. The password is not stored. If it is lost, "Replace synced data" starts over from one device.
- In the background the app asks nothing, so the server needs a key or a saved password.

Settings → Export and import writes the same data to a `.tlus` file, encrypted with a password of its own. Importing merges it in: nothing is deleted, of two versions of a host the later stays, and hosts deleted since the export come back.

## Third-party

The fonts in `src/fonts` are from [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) 3.5.1, converted to WOFF2. Their licences are in `src/fonts/licenses`. Terminal colours are from [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) (MIT).
