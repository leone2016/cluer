# Cluer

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
cargo xtask package             # ci y, si pasa, build --release
cargo test -p cluer-application # una sola pieza
cargo run -p cluer              # la app completa (necesita GTK4 instalado)
RUST_LOG=debug cargo run -p cluer
```

Herramientas: `rustup component add rustfmt clippy llvm-tools-preview` y `cargo install cargo-llvm-cov`.

## Instalación por plataforma (desarrollo)

### 🍎 macOS
```bash
brew install gtk4 pkg-config sox     # sox = micrófono v0
# Audio del sistema: binario audiotee (macOS 14.2+)
export CLUER_AUDIOTEE=/ruta/a/audiotee
```
Permisos (para Terminal/iTerm mientras desarrollas): Micrófono, Grabación de pantalla y Grabación de audio del sistema.

### 🪟 Windows
GTK4 mediante [gvsbuild](https://github.com/wingtk/gvsbuild) (MSVC) o MSYS2 (`mingw-w64-ucrt-x86_64-gtk4`). Hay que añadir `bin` al `PATH` y `lib/pkgconfig` a `PKG_CONFIG_PATH`.

### 🐧 Linux
```bash
# Debian/Ubuntu
sudo apt install libgtk-4-dev pkg-config pulseaudio-utils
# Fedora
sudo dnf install gtk4-devel pulseaudio-utils
# Arch
sudo pacman -S gtk4 libpulse
# Wayland + overlay (etapa 1): gtk4-layer-shell
```
