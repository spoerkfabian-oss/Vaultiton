# Vaultiton

A fast, local archive for presets and assets: one window to find every file made with Ambiton, Soundify, Musiton and Ungine. Your files stay where they are and are never changed.

**Status:** phase 1 of 4 is done: folders, scan, search and filters. Preview, tags by click, and drag and drop follow, see [ROADMAP.md](ROADMAP.md).

## Install

The easiest way is the [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub), which also keeps Vaultiton up to date. Or take a file from the [newest release](https://github.com/spoerkfabian-oss/Vaultiton/releases/latest):

- **Windows 10/11:** `Vaultiton-setup.exe`, or `Vaultiton-portable.zip` to unpack anywhere. The files are not signed, so Windows may warn: "More info", then "Run anyway".
- **Ubuntu, Zorin, Mint, Debian:** `Vaultiton-linux-amd64.deb`
- **Fedora:** `Vaultiton-linux-x86_64.rpm`
- **Other Linux:** `Vaultiton-linux-x86_64.tar.gz`

## Use

1. Click **Add folder …** and choose a folder. Add as many as you like.
2. Vaultiton lists the files. New and changed files are found at every start and with **Rescan**.
3. Type into the search field. All words must appear, parts of words count: `kick deep` finds `Deep Kick 01.wav`. Ctrl+F jumps to the field.
4. **Ambiton**, **Soundify**, **Musiton** and **Ungine** show one program's files; the menus beside them choose type and order.
5. The **×** beside a folder removes it from the list. The files stay on the disk.

## Build

Install [Rust](https://rustup.rs) (on Windows with the Visual Studio C++ build tools). The right version is fetched automatically.

```bash
cargo run --release -p vault-app
```

The index is `~/.local/share/vaultiton/index.db` on Linux and `%APPDATA%\Vaultiton\data\index.db` on Windows.

All checks: `scripts/check.sh`.

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). Rules for contributors: [CLAUDE.md](CLAUDE.md).

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your choice.
