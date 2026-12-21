<p align="center">
  <img src="assets/ram-linux.svg" width="112" height="112" alt="Evanovar RAM icon">
</p>

<h1 align="center">Evanovar RAM for Linux</h1>

<p align="center">
  An open-source Roblox Account Manager for Linux.<br>
  Launch multiple accounts with <a href="https://github.com/CoderDayton/nightcap">Nightcap</a>.
</p>

<p align="center">
  <strong><a href="https://github.com/evanovar/RobloxAccountManagerLinux/releases">Download for Linux</a></strong> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="https://discord.gg/SZaZU8zwZA">Discord</a>
</p>

<p align="center">
  <img src="assets/account-manager.png" width="824" alt="Evanovar RAM showing five example profiles, account groups, and the Join Place panel">
</p>

## Requirements

- x86-64 Linux with glibc
- [Nightcap](https://github.com/CoderDayton/nightcap)

## Install

Choose an AppImage or archive from the [Releases page](https://github.com/evanovar/RobloxAccountManagerLinux/releases).

### AppImage

Steps:

1. Download the `.AppImage` file.
2. Run these commands in your download folder:

```sh
chmod +x evanovar-ram-*-x86_64.AppImage
./evanovar-ram-*-x86_64.AppImage
```

If FUSE is unavailable, add `--appimage-extract-and-run` to the second command.

### Linux archive

**Requirements:**
- GTK 4.6+
- Libadwaita 1.5+
- SQLite 3

Steps:

1. Extract `evanovar-ram-<version>-x86_64.tar.gz`.
2. Run `AppRun` inside the extracted folder.

## Build from source

Install [stable Rust and Cargo](https://rustup.rs/), then choose the command for your distribution.

### Install Dependencies

**Linux Mint 22.x, Ubuntu 24.04+, Debian 13+**

```sh
sudo apt update
sudo apt install git build-essential pkg-config libgtk-4-dev libadwaita-1-dev libsqlite3-dev libglib2.0-dev
```

**Fedora**

```sh
sudo dnf install git gcc pkgconf-pkg-config gtk4-devel libadwaita-devel sqlite-devel glib2-devel
```

**Arch Linux, EndeavourOS, Manjaro**

```sh
sudo pacman -S --needed git base-devel gtk4 libadwaita sqlite glib2-devel
```

On other distributions, install Git, Bash, a C compiler, pkg-config, `glib-compile-resources`, and the development packages for GTK4, Libadwaita and SQLite.

### Clone the repository

```sh
git clone https://github.com/evanovar/RobloxAccountManagerLinux.git
cd RobloxAccountManagerLinux
```

Choose one of the following options.

### Build only

```sh
./scripts/build.sh
```

Run RAM with `./target/release/evanovar-ram`.

### Build & install locally

Requires `desktop-file-utils`.

```sh
./scripts/build.sh --install
```

This installs RAM to `~/.local/bin` and adds it to your application menu.
