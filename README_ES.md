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

## Instalar

La forma más fácil. Baja el último release **publicado**, comprueba su SHA-256 con `SHA256SUMS` y lo instala
solo para tu usuario (sin `sudo` ni administrador). Vuelve a ejecutarlo para actualizar.

**macOS (Apple Silicon) y Linux (x86_64)**, en una terminal:
```bash
curl -fsSL https://raw.githubusercontent.com/leone2016/cluer/main/install.sh | sh
```
macOS → `/Applications/Cluer.app`. Linux → `~/.local/bin/cluer` y un acceso en el menú de aplicaciones.

**Windows (x64)**, en PowerShell:
```powershell
irm https://raw.githubusercontent.com/leone2016/cluer/main/install.ps1 | iex
```
Se instala en `%LOCALAPPDATA%\Programs\Cluer`, con acceso en el menú Inicio, y abre Cluer.

Los instaladores todavía no están firmados. Lo que se descarga así no lleva la marca de «descargado de
internet», así que ni el navegador, ni macOS, ni SmartScreen lo bloquean. Puedes leer los scripts antes:
[`install.sh`](install.sh), [`install.ps1`](install.ps1). Para una versión concreta:
`CLUER_VERSION=vcluer-… sh` / `$env:CLUER_VERSION = "vcluer-…"`.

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
cargo xtask bundle              # lo mismo sin ci (lo que usa el workflow de release)
cargo test -p cluer-application # una sola pieza
cargo run -p cluer              # la app completa (necesita GTK4 instalado)
RUST_LOG=debug cargo run -p cluer
```

Herramientas: `rustup component add rustfmt clippy llvm-tools-preview` y `cargo install cargo-llvm-cov`.
La versión de Rust está fijada en `rust-toolchain.toml` (la misma en todos los equipos, CI y releases).

## Versiones y releases

Una versión es la fecha y hora UTC del release: **`vcluer-AAAA-MM-DD-HH.MM.SS`** (git no admite `:` en un tag,
por eso la hora va con puntos). La app la muestra al final de Ajustes.

```bash
cargo xtask version                       # el tag de ahora mismo
cargo xtask tag                           # crea ese tag en local (no lo sube)
git push origin vcluer-…                  # subir el tag lanza .github/workflows/release.yml
```

El workflow compila los tres instaladores en los runners de GitHub y crea un release en **borrador** con ellos y
`SHA256SUMS`; nunca publica. Se revisa en GitHub y se publica a mano. `<v>` = el tag sin `vcluer-`.

| Sistema | Archivo | Cómo se hace |
|---|---|---|
| 🍎 macOS (Apple Silicon) | `cluer-<v>-macos-arm64.dmg` | `cargo xtask bundle` (GTK de Homebrew dentro del `.app`) |
| 🐧 Linux x86_64 | `cluer-<v>-linux-x86_64.AppImage` | `packaging/linux/build-appimage.sh` (linuxdeploy + plugin GTK), en Ubuntu 24.04 |
| 🪟 Windows x64 | `cluer-<v>-windows-x64-setup.exe` | `packaging/windows/build.ps1` (GTK de gvsbuild + Inno Setup) |

Ninguno va firmado todavía (sin Developer ID de Apple ni certificado de Windows). Las notas del release
(`packaging/release-notes.md`) explican cómo abrirlos la primera vez.

## Instalación por plataforma (desarrollo)

En los tres sistemas se compila igual (`cargo xtask …`); solo cambia cómo se instala GTK4.

### 🍎 macOS
```bash
brew install gtk4 pkg-config librsvg     # el audio es nativo (cpal), sin programas extra
CLUER_WITH_GTK=1 cargo xtask ci          # comprueba que todo compila y pasan los tests
RUST_LOG=info cargo run -p cluer         # abre Cluer
CLUER_WITH_GTK=1 cargo xtask package     # target/dist/Cluer.app + cluer-<versión>-macos-arm64.dmg
```
Permisos (para Terminal/iTerm mientras desarrollas): Micrófono, Grabación de pantalla y Grabación de audio del sistema.
Instalada desde el `.dmg`, Cluer.app pide los suyos. La firma es local (sin notarizar): en otro Mac, la primera
vez, Ajustes del Sistema → Privacidad y seguridad → «Abrir igualmente». El `.dmg` pide la macOS para la que se
compilaron las librerías de Homebrew (el bundle la lee de ellas y la pone en `LSMinimumSystemVersion`).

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
Lo mismo que el workflow de release: **MSVC** + GTK 4 de [gvsbuild](https://github.com/wingtk/gvsbuild).
(MSYS2 / la variante GNU de Rust no sirve: ONNX Runtime, que usan los modelos locales de transcripción, solo trae
binarios para MSVC.) Comandos para **PowerShell**.

**1. Instalar** (una vez):
1. [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) con la carga
   **«Desarrollo para el escritorio con C++»**.
2. Rust con [rustup](https://rustup.rs) (MSVC, la opción por defecto). La versión sale de `rust-toolchain.toml`.
3. GTK 4: descarga `GTK4_Gvsbuild_2026.12.0_x64.zip` de los
   [releases de gvsbuild](https://github.com/wingtk/gvsbuild/releases/tag/2026.12.0) (el mismo que fija el
   workflow de release) y descomprímelo en `C:\gtk` (debe existir `C:\gtk\bin\gtk-4-1.dll`).
4. Variables de entorno de tu usuario y luego **abre una terminal nueva**:
   ```powershell
   [Environment]::SetEnvironmentVariable("PKG_CONFIG_PATH", "C:\gtk\lib\pkgconfig", "User")
   $p = [Environment]::GetEnvironmentVariable("Path", "User")
   [Environment]::SetEnvironmentVariable("Path", "$p;C:\gtk\bin", "User")
   $l = [Environment]::GetEnvironmentVariable("LIB", "User")
   [Environment]::SetEnvironmentVariable("LIB", "C:\gtk\lib;$l", "User")
   ```

**2. Compilar y abrir** (desde la carpeta del repo):
```powershell
rustup show                                     # instala el Rust fijado la primera vez
$env:RUST_LOG = "info"; cargo run -p cluer      # build de desarrollo: deja la consola y ahí salen los logs
$env:CLUER_WITH_GTK = "1"; cargo xtask ci       # todo, como en CI
```
`cargo run` funciona porque `C:\gtk\bin` está en el `Path` (las DLL de GTK). El instalador con GTK dentro lo arma
`packaging/windows/build.ps1` (ver «Versiones y releases»).

### Qué revisar en 🪟 / 🐧
Son las casillas con ⚠️ en `docs/ROADMAP.md`:
- La ventana se ve y se **mueve con Ctrl + flechas**.
- Los **clics pasan** por la parte transparente; **Ctrl+Shift+Espacio** activa y desactiva el click-through.
- Queda **encima de una app a pantalla completa**.
- 🪟: con la pantalla al 125 % / 150 %, la zona que recibe clics coincide con la tarjeta.
