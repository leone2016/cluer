# Cluer

[English](README.md) · **Español**

Asistente de escritorio en tiempo real: overlay oculto para las capturas de pantalla, transcripción en vivo (micrófono + audio del sistema), captura de pantalla y respuestas de un LLM por modos.

**En pausa:** Cluer Live, un agente que ve la pantalla de forma continua y maneja el ordenador ([motivo](docs/LIVE.md)).

**Stack:** Rust · GTK4 · Relm4 · arquitectura limpia (puertos y adaptadores).

- 📐 Arquitectura: [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md)
- ✅ Roadmap con checklist por etapas: [`docs/ROADMAP.md`](docs/ROADMAP.md)
- 🎙️ Cluer Live (diseño): [`docs/LIVE.md`](docs/LIVE.md)
- 🧹 Calidad (lint, límites, cobertura): [`docs/CALIDAD.md`](docs/CALIDAD.md)
- 🤖 Reglas para agentes de IA: [`AGENTS.md`](AGENTS.md)
- 🔎 Análisis de referencia: [`docs/referencia-cluely.md`](docs/referencia-cluely.md)

## Estructura

```
cluer/
├── apps/cluer/            composition root (main.rs)
├── crates/
│   ├── cluer-domain/      entidades + puertos (traits)
│   ├── cluer-application/ casos de uso (sesión, ask, prompts)
│   ├── cluer-cloak/       ocultación de ventana → macos.rs | windows.rs | linux/{x11,wayland}.rs
│   ├── cluer-audio/       captura de audio      → macos.rs | windows.rs | linux.rs
│   ├── cluer-screen/      captura de pantalla   → macos.rs | windows.rs | linux.rs
│   ├── cluer-stt/         transcripción (etapa 4)
│   ├── cluer-llm/         LLM (etapa 5)
│   ├── cluer-storage/     persistencia (etapa 6)
│   └── cluer-ui/          Relm4 + native_handle/{macos,windows,linux}.rs
├── xtask/                 puertas de calidad (cargo xtask …)
└── docs/
```

## Comandos

```bash
cargo xtask hooks               # una vez: activa pre-commit / pre-push
cargo xtask quick               # fmt + lint + tamaño + arquitectura
cargo xtask ci                  # quick + tests con cobertura ≥ 90 %  ← antes de cada entrega
cargo xtask package             # ci y, si pasa, build --release (+ 🍎 Cluer.app y .dmg en target/dist)
cargo test -p cluer-application # una sola pieza
cargo run -p cluer              # la app completa (necesita GTK4 instalado)
RUST_LOG=debug cargo run -p cluer
```

Herramientas: `rustup component add rustfmt clippy llvm-tools-preview` y `cargo install cargo-llvm-cov`.

## Instalación por plataforma (desarrollo)

En los tres sistemas se compila igual (`cargo xtask …`); solo cambia cómo se instala GTK4.

### 🍎 macOS
```bash
brew install gtk4 pkg-config librsvg     # el audio es nativo (cpal), sin programas extra
CLUER_WITH_GTK=1 cargo xtask ci          # comprueba que todo compila y pasan los tests
RUST_LOG=info cargo run -p cluer         # abre Cluer
CLUER_WITH_GTK=1 cargo xtask package     # target/dist/Cluer.app + Cluer-<versión>.dmg
```
Permisos (para Terminal/iTerm mientras desarrollas): Micrófono, Grabación de pantalla y Grabación de audio del sistema.
Instalada desde el `.dmg`, Cluer.app pide los suyos. La firma es local (sin notarizar): en otro Mac,
clic derecho → Abrir la primera vez.

### 🐧 Linux
**1. Rust y dependencias** (una vez):
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Debian / Ubuntu
sudo apt install build-essential pkg-config libgtk-4-dev pulseaudio-utils
# Fedora
sudo dnf install gcc pkg-config gtk4-devel pulseaudio-utils
# Arch
sudo pacman -S base-devel pkgconf gtk4 libpulse
```

**2. Compilar y abrir:**
```bash
cargo install cargo-llvm-cov && rustup component add llvm-tools-preview   # solo para el CI, una vez
CLUER_WITH_GTK=1 cargo xtask ci      # comprueba que todo compila y pasan los tests
RUST_LOG=info cargo run -p cluer     # abre Cluer
cargo xtask package                  # binario final en target/release/cluer (paquete .deb/Flatpak: pendiente)
```

Para probar X11 y Wayland por separado, en una sesión Wayland:
- `RUST_LOG=info cargo run -p cluer`: Wayland. Los atajos van por el portal del escritorio (diálogo la primera vez).
- `GDK_BACKEND=x11 RUST_LOG=info cargo run -p cluer`: X11 (XWayland).

En Wayland Cluer no puede ponerse por encima de las demás ventanas (pendiente: `gtk4-layer-shell`, no va en GNOME).

### 🪟 Windows
Lo más sencillo es MSYS2 (también vale [gvsbuild](https://github.com/wingtk/gvsbuild) con MSVC).

**1. Instalar** (una vez):
1. Instala [MSYS2](https://www.msys2.org) y abre la terminal **«MSYS2 UCRT64»**.
2. GTK4 y herramientas:
   ```bash
   pacman -S mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-pkgconf mingw-w64-ucrt-x86_64-toolchain
   ```
3. Rust con [rustup](https://rustup.rs), variante GNU (encaja con MSYS2):
   ```bash
   rustup toolchain install stable-x86_64-pc-windows-gnu
   rustup default stable-x86_64-pc-windows-gnu
   ```
4. Si `cargo` no aparece dentro de UCRT64: `export PATH="$PATH:/c/Users/<tu-usuario>/.cargo/bin"`.

**2. Compilar y abrir** (desde la terminal UCRT64):
```bash
cd /c/ruta/a/cluer
CLUER_WITH_GTK=1 cargo xtask ci
RUST_LOG=info cargo run -p cluer
cargo xtask package                  # binario final en target\release\cluer.exe
```
Ese `.exe` necesita las DLL de GTK de MSYS2, así que de momento se abre desde la terminal UCRT64
(el instalador que las mete dentro está pendiente en la etapa 7).

### Qué revisar en 🪟 / 🐧
Son las casillas con ⚠️ en `docs/ROADMAP.md`:
- La ventana se ve y se **mueve con Ctrl + flechas**.
- Los **clics pasan** por la parte transparente; **Ctrl+Shift+Espacio** activa y desactiva el click-through.
- Queda **encima de una app a pantalla completa**.
- 🪟: con la pantalla al 125 % / 150 %, la zona que recibe clics coincide con la tarjeta.
