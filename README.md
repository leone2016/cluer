# Cluer

**English** · [Español](README_ES.md)

Real-time desktop assistant: an overlay hidden from screenshots and screen sharing, live transcription (microphone + system audio), screen capture and LLM answers driven by modes.

**Paused:** Cluer Live, an agent that watches the screen continuously and operates the computer ([why](docs/LIVE.md)).

**Stack:** Rust · GTK4 · Relm4 · clean architecture (ports and adapters).

The project docs are written in Spanish:

- 📐 Architecture: [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md)
- ✅ Roadmap with a checklist per stage: [`docs/ROADMAP.md`](docs/ROADMAP.md)
- 🎙️ Cluer Live (design): [`docs/LIVE.md`](docs/LIVE.md)
- 🧹 Quality (lint, limits, coverage): [`docs/CALIDAD.md`](docs/CALIDAD.md)
- 🤖 Rules for AI agents: [`AGENTS.md`](AGENTS.md)
- 🔎 Reference analysis: [`docs/referencia-cluely.md`](docs/referencia-cluely.md)

## Layout

```
cluer/
├── apps/cluer/            composition root (main.rs)
├── crates/
│   ├── cluer-domain/      entities + ports (traits)
│   ├── cluer-application/ use cases (session, ask, prompts)
│   ├── cluer-cloak/       window cloaking  → macos.rs | windows.rs | linux/{x11,wayland}.rs
│   ├── cluer-audio/       audio capture    → macos.rs | windows.rs | linux.rs
│   ├── cluer-screen/      screen capture   → macos.rs | windows.rs | linux.rs
│   ├── cluer-stt/         transcription (stage 4)
│   ├── cluer-llm/         LLM (stage 5)
│   ├── cluer-storage/     persistence (stage 6)
│   └── cluer-ui/          Relm4 + native_handle/{macos,windows,linux}.rs
├── xtask/                 quality gates (cargo xtask …)
└── docs/
```

## Commands

```bash
cargo xtask hooks               # once: enables pre-commit / pre-push
cargo xtask quick               # fmt + lint + file size + architecture
cargo xtask ci                  # quick + tests with ≥ 90 % coverage  ← before every delivery
cargo xtask package             # ci and, if it passes, build --release (+ 🍎 Cluer.app and .dmg in target/dist)
cargo xtask bundle              # the same without ci (what the release workflow runs)
cargo test -p cluer-application # a single crate
cargo run -p cluer              # the full app (needs GTK4 installed)
RUST_LOG=debug cargo run -p cluer
```

Tools: `rustup component add rustfmt clippy llvm-tools-preview` and `cargo install cargo-llvm-cov`.

## Versions and releases

A version is the UTC date and time of the release: **`vcluler-YYYY-MM-DD-HH.MM.SS`** (git does not allow
`:` in a tag, so the time uses dots). The app shows it at the bottom of Settings.

```bash
cargo xtask version                       # the tag for right now
cargo xtask tag                           # create that tag locally (does not push it)
git push origin main vcluler-…            # pushing the tag starts .github/workflows/release.yml
```

The workflow builds the three installers on GitHub's runners and creates a **draft** release with them and
`SHA256SUMS`; it never publishes. Review it on GitHub and publish it by hand.

| System | File | Built with |
|---|---|---|
| 🍎 macOS (Apple Silicon) | `Cluer-macOS-arm64.dmg` | `cargo xtask bundle` (GTK from Homebrew inside the `.app`) |
| 🐧 Linux x86_64 | `Cluer-linux-x86_64.AppImage` | `packaging/linux/build-appimage.sh` (linuxdeploy + GTK plugin), on Ubuntu 24.04 |
| 🪟 Windows x64 | `Cluer-windows-x64-setup.exe` | `packaging/windows/build.ps1` (GTK from gvsbuild + Inno Setup) |

None of them is signed yet (no Apple Developer ID, no Windows certificate). The release notes
(`packaging/release-notes.md`) explain how to open them the first time.

## Setup per platform (development)

The build is the same on all three systems (`cargo xtask …`); only the way GTK4 is installed changes.

### 🍎 macOS
```bash
brew install gtk4 pkg-config librsvg     # audio is native (cpal), no extra programs
CLUER_WITH_GTK=1 cargo xtask ci          # checks that everything builds and the tests pass
RUST_LOG=info cargo run -p cluer         # opens Cluer
CLUER_WITH_GTK=1 cargo xtask package     # target/dist/Cluer.app + Cluer-<version>.dmg
```
Permissions (for Terminal/iTerm while developing): Microphone, Screen Recording and System Audio Recording.
Installed from the `.dmg`, Cluer.app asks for its own. The signature is local (not notarized): on another Mac,
the first time, System Settings → Privacy & Security → «Open Anyway». The `.dmg` needs the macOS version the
Homebrew libraries were built for (the bundle reads it from them into `LSMinimumSystemVersion`).

### 🐧 Linux
**1. Rust and dependencies** (once):
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Debian / Ubuntu
sudo apt install build-essential pkg-config libgtk-4-dev pulseaudio-utils
# Fedora
sudo dnf install gcc pkg-config gtk4-devel pulseaudio-utils
# Arch
sudo pacman -S base-devel pkgconf gtk4 libpulse
```

**2. Build and run:**
```bash
cargo install cargo-llvm-cov && rustup component add llvm-tools-preview   # CI only, once
CLUER_WITH_GTK=1 cargo xtask ci      # checks that everything builds and the tests pass
RUST_LOG=info cargo run -p cluer     # opens Cluer
cargo xtask package                  # final binary in target/release/cluer (.deb/Flatpak package: pending)
```

To test X11 and Wayland separately, from a Wayland session:
- `RUST_LOG=info cargo run -p cluer`: Wayland. Shortcuts go through the desktop portal (a dialog the first time).
- `GDK_BACKEND=x11 RUST_LOG=info cargo run -p cluer`: X11 (XWayland).

On Wayland, Cluer cannot stay above other windows (pending: `gtk4-layer-shell`, which does not work on GNOME).

### 🪟 Windows
MSYS2 is the simplest route ([gvsbuild](https://github.com/wingtk/gvsbuild) with MSVC also works).

**1. Install** (once):
1. Install [MSYS2](https://www.msys2.org) and open the **"MSYS2 UCRT64"** terminal.
2. GTK4 and tools:
   ```bash
   pacman -S mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-pkgconf mingw-w64-ucrt-x86_64-toolchain
   ```
3. Rust with [rustup](https://rustup.rs), GNU flavour (matches MSYS2):
   ```bash
   rustup toolchain install stable-x86_64-pc-windows-gnu
   rustup default stable-x86_64-pc-windows-gnu
   ```
4. If `cargo` is not found inside UCRT64: `export PATH="$PATH:/c/Users/<your-user>/.cargo/bin"`.

**2. Build and run** (from the UCRT64 terminal):
```bash
cd /c/path/to/cluer
CLUER_WITH_GTK=1 cargo xtask ci
RUST_LOG=info cargo run -p cluer
cargo xtask package                  # final binary in target\release\cluer.exe
```
That `.exe` needs the GTK DLLs from MSYS2, so for now it runs from the UCRT64 terminal
(the installer that bundles them is pending in stage 7).

### What to check on 🪟 / 🐧
These are the boxes marked ⚠️ in `docs/ROADMAP.md`:
- The window is visible and **moves with Ctrl + arrows**.
- **Clicks pass through** the transparent part; **Ctrl+Shift+Space** toggles click-through.
- It stays **above an app in full screen**.
- 🪟: at 125 % / 150 % display scaling, the area that takes clicks matches the card.
