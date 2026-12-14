# Installation Guide

This guide covers installing **LLM Watch (`v0.3.0-beta.1`)** on Linux desktops (tested on Ubuntu 24.04 GNOME 46, Wayland and X11).

---

## Option 1: Install from GitHub Releases (x86\_64 Binary)

### 1. Ensure runtime libraries are present

On Ubuntu / Debian:

```bash
sudo apt update && sudo apt install -y libgtk-4-1 libadwaita-1-0
```

### 2. Download, verify, and install

```bash
VERSION="v0.3.0-beta.1"
curl -LO "https://github.com/tamzidpeace/llm-watch/releases/download/${VERSION}/llm-watch-${VERSION}-linux-x86_64.tar.gz"
curl -LO "https://github.com/tamzidpeace/llm-watch/releases/download/${VERSION}/SHA256SUMS.txt"

sha256sum -c SHA256SUMS.txt

tar -xzf "llm-watch-${VERSION}-linux-x86_64.tar.gz"
cd "llm-watch-${VERSION}-linux-x86_64"
./install.sh
```

`./install.sh` detects the pre-built `./llm-watch` binary (no Rust/Cargo required), installs the launcher & icon, and **automatically downloads & SHA-256 verifies `codexbar` CLI** (`v0.85.0`) into `~/.local/bin/codexbar` if missing (pass `SKIP_CODEXBAR=1 ./install.sh` to skip).

Make sure `~/.local/bin` is in your `PATH` (add `export PATH="$HOME/.local/bin:$PATH"` to `~/.bashrc` or `~/.profile` if needed).

---

## Option 2: Build from Source

### 1. Install system dependencies

- **Ubuntu 24.04 / Debian:**
  ```bash
  sudo apt update && sudo apt install -y libgtk-4-dev libadwaita-1-dev pkg-config build-essential
  ```
- **Fedora:**
  ```bash
  sudo dnf install -y gtk4-devel libadwaita-devel pkgconf-pkg-config gcc
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -S --needed gtk4 libadwaita pkgconf base-devel
  ```

### 2. Install Rust (via `rustup`)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

### 3. Clone and run `./install.sh`

```bash
git clone https://github.com/tamzidpeace/llm-watch.git
cd llm-watch
./install.sh
```

`./install.sh` compiles the release binary (`cargo build --release`) and installs:
- Binary: `~/.local/bin/llm-watch`
- Icon: `~/.local/share/icons/hicolor/scalable/apps/llm-watch.svg`
- Desktop launcher: `~/.local/share/applications/llm-watch.desktop`
- Data engine (if missing): `~/.local/bin/codexbar` (`~/.local/lib/codexbar-cli/`)

---

## `codexbar` CLI Engine

`z.ai / GLM` works **100% natively in Rust** without `codexbar`.
For **Antigravity, Claude, Gemini, OpenAI Codex, Cursor, Copilot, OpenRouter, and DeepSeek**, `./install.sh` automatically installs the Linux `codexbar` CLI (**v0.85.0**, SHA-256 verified) from [steipete/CodexBar Releases](https://github.com/steipete/CodexBar/releases) whenever `codexbar` is not already present on your system.

Verify `codexbar` works:

```bash
codexbar --version
```

---

## GNOME Top-Bar Tray Extension

LLM Watch uses the StatusNotifierItem (`ksni` + `XAyatanaLabel`) protocol to show `[Provider Logo] 85%` in your top bar.

- **Ubuntu 24.04:** `ubuntu-appindicators@ubuntu.com` is installed and enabled by default.
- **Vanilla GNOME / Fedora / Arch:** install **AppIndicator and KStatusNotifierItem Support** (GNOME extension `appindicatorsupport@rgcjonas.gmail.com`) so the panel indicator appears.

---

## Autostart on Login

You can enable **Start on login** directly inside the **Settings…** page (`Ctrl+,`), which writes `~/.config/autostart/llm-watch.desktop`.

If you prefer LLM Watch to start silently in the top bar on login without popping open the overlay immediately, edit `Exec=` in `~/.config/autostart/llm-watch.desktop` to append `--tray`:

```ini
Exec=/home/YOUR_USER/.local/bin/llm-watch --tray
```

---

## Uninstall

```bash
pkill -x llm-watch || true
rm -f ~/.local/bin/llm-watch
rm -f ~/.local/share/applications/llm-watch.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/llm-watch.svg
rm -f ~/.config/autostart/llm-watch.desktop
```

Optionally remove user config, secrets, and cached snapshots:

```bash
rm -rf ~/.config/llm-watch ~/.cache/llm-watch
```
