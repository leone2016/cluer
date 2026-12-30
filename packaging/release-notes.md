## Instalar con un comando (recomendado)

macOS (Apple Silicon) y Linux (x86_64):
```
curl -fsSL https://raw.githubusercontent.com/leone2016/cluer/main/install.sh | sh
```
Windows (PowerShell):
```
irm https://raw.githubusercontent.com/leone2016/cluer/main/install.ps1 | iex
```
Bajan esta versión, comprueban su SHA-256 y la instalan sin los avisos de «app no verificada».

## Descargas

| Sistema | Archivo | Estado |
|---|---|---|
| macOS (Apple Silicon, M1 o posterior) | `cluer-<versión>-macos-arm64.dmg` | ✔ Completo |
| Linux x86_64 (Ubuntu 24.04+, Debian 13, Fedora 40+) | `cluer-<versión>-linux-x86_64.AppImage` | ⚠️ Experimental: chat y transcripción; **sin captura de pantalla** todavía |
| Windows x64 | `cluer-<versión>-windows-x64-setup.exe` | ⚠️ Experimental: chat, captura de pantalla y transcripción (micrófono y audio del sistema); sin probar a fondo |

`SHA256SUMS` tiene la huella de cada archivo (`shasum -a 256 -c SHA256SUMS`).

## Primera vez: los instaladores no están firmados

Cluer es open source y por ahora no tiene firma de Apple ni de Microsoft, así que el sistema avisa la primera vez.

**macOS**: arrastra Cluer a Aplicaciones y ábrelo. Cuando macOS diga que no puede verificarlo, ve a
**Ajustes del Sistema → Privacidad y seguridad** y pulsa **«Abrir igualmente»**. También desde la terminal:

```
xattr -dr com.apple.quarantine /Applications/Cluer.app
```

**Windows**: si aparece «Windows protegió tu PC», pulsa **Más información → Ejecutar de todas formas**.

**Linux**:

```
chmod +x cluer-*-linux-x86_64.AppImage && ./cluer-*-linux-x86_64.AppImage
```

Para el audio hace falta `parec` (paquete `pulseaudio-utils` en Debian/Ubuntu, `libpulse` en Arch/Fedora).

## Tus datos

Cluer no tiene servidor propio ni telemetría. Las API keys se guardan en el llavero del sistema y solo se envían a su proveedor. La introducción de la primera vez explica qué sale del equipo y dónde se guarda cada cosa.
