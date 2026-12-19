# Terminalus

SSH-клиент для macOS, Windows и Android из одного кода: Tauri 2, ядро на Rust (`russh`), интерфейс на Svelte и `xterm.js`.

- Хосты карточками или списком, группы-папки, поиск, быстрое подключение по `user@адрес`, терминалы во вкладках.
- Вход по ключу, паролю и keyboard-interactive (2FA). Отпечаток сервера проверяется при первом входе, при смене ключа показывается предупреждение.
- Файлы по SFTP: просмотр папок, загрузка (на компьютере и перетаскиванием) и скачивание с прогрессом, создание папок, переименование, удаление.
- Ключи: создание Ed25519, ECDSA и RSA, импорт OpenSSH, PEM и PuTTY (текстом или файлом), экспорт с паролем, установка на сервер.
- Android: ряд клавиш Ctrl, Esc и стрелок, выделение долгим нажатием, масштаб щипком, раскладка под сложенный и раскрытый экран. Открытые сессии держит фоновый сервис.

## Сборка

```sh
brew install rustup node mingw-w64 makensis
rustup default stable
rustup target add x86_64-pc-windows-gnu aarch64-linux-android
./build.sh              # все платформы, результат в release/
./build.sh android      # только одна
```

Xcode не нужен, хватает Command Line Tools. Для Android нужны JDK 17, SDK и NDK.
Подпись APK: `src-tauri/gen/android/keystore.properties` и `release.jks`. В git их нет, но терять нельзя: без них обновление не встанет поверх установленного приложения.

## Разработка

```sh
npm install
npm run tauri dev
npm test && (cd src-tauri && cargo test)   # поднимает временный sshd на loopback
```

## Где данные

Хосты, пароли и ключи лежат в `vault.bin` (XChaCha20-Poly1305) в папке данных приложения `net.delosss.terminalus`. Ключ шифрования хранится в Связке ключей macOS или в Диспетчере учётных данных Windows. На Android он лежит рядом, в закрытой папке приложения. Отладочные сборки хранят его файлом `vault.key`.

Между устройствами данные не синхронизируются.
