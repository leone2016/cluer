#!/bin/sh
# Instala (o actualiza) Cluer en macOS (Apple Silicon) o Linux (x86_64):
#
#   curl -fsSL https://raw.githubusercontent.com/leone2016/cluer/main/install.sh | sh
#
# Baja el último release publicado en GitHub, comprueba su SHA-256 con el SHA256SUMS del release
# y lo instala solo para tu usuario (sin sudo):
#   macOS  →  /Applications/Cluer.app (o ~/Applications si no se puede escribir en /Applications)
#   Linux  →  ~/.local/bin/cluer (AppImage) + acceso en el menú de aplicaciones
#
# Lo descargado con curl no lleva la marca de «descargado de internet», así que macOS no lo
# bloquea como a un .dmg bajado con el navegador (la app no está firmada con un Developer ID).
#
# Variables opcionales:
#   CLUER_VERSION=vcluer-AAAA-MM-DD-HH.MM.SS   una versión concreta en vez de la última
#   CLUER_INSTALL_DIR=/ruta                     dónde instalar (macOS: carpeta de Cluer.app; Linux: del binario)
set -eu

REPO="${CLUER_REPO:-leone2016/cluer}"
API="${CLUER_API:-https://api.github.com}"

say() { printf '%s\n' "$*"; }
fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}
need() { command -v "$1" >/dev/null 2>&1 || fail "falta el programa «$1»"; }

need curl
need uname

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t cluer)
mnt=""
cleanup() {
    status=$?
    if [ -n "$mnt" ]; then hdiutil detach "$mnt" -quiet >/dev/null 2>&1 || true; fi
    rm -rf "$tmp"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# --- Qué paquete toca --------------------------------------------------------------------------
os=$(uname -s)
arch=$(uname -m)
case "$os/$arch" in
    Darwin/arm64) suffix="-macos-arm64.dmg" ;;
    Darwin/*) fail "Cluer para Mac solo está compilado para Apple Silicon (M1 o posterior); este Mac es $arch" ;;
    Linux/x86_64 | Linux/amd64) suffix="-linux-x86_64.AppImage" ;;
    Linux/*) fail "Cluer para Linux solo está compilado para x86_64; este equipo es $arch" ;;
    *) fail "sistema no compatible: $os. En Windows usa install.ps1 (ver el README)" ;;
esac

# --- Release -----------------------------------------------------------------------------------
if [ -n "${CLUER_VERSION:-}" ]; then
    url="$API/repos/$REPO/releases/tags/$CLUER_VERSION"
else
    url="$API/repos/$REPO/releases/latest"
fi
say "→ Buscando la versión en github.com/${REPO}…"
curl -fsSL -H "Accept: application/vnd.github+json" "$url" -o "$tmp/release.json" ||
    fail "no se encontró ningún release publicado ($url)"

# Sin jq: cada valor "clave": "valor" en su propia línea.
field() { tr ',{}[' '\n' <"$tmp/release.json" | sed -n "s/^[[:space:]]*\"$1\"[[:space:]]*:[[:space:]]*\"\\([^\"]*\\)\".*/\\1/p"; }
tag=$(field tag_name | head -n 1)
[ -n "$tag" ] || fail "respuesta de GitHub inesperada"
asset_url=$(field browser_download_url | grep -- "$suffix\$" | head -n 1 || true)
sums_url=$(field browser_download_url | grep -- "/SHA256SUMS\$" | head -n 1 || true)
[ -n "$asset_url" ] || fail "el release $tag no tiene paquete para este sistema (*$suffix)"
[ -n "$sums_url" ] || fail "el release $tag no tiene SHA256SUMS"
file=$(basename "$asset_url")

# --- Descarga y comprobación -------------------------------------------------------------------
say "→ Descargando Cluer $tag ($file)…"
curl -fL --progress-bar "$asset_url" -o "$tmp/$file" || fail "no se pudo descargar $asset_url"
curl -fsSL "$sums_url" -o "$tmp/SHA256SUMS" || fail "no se pudo descargar SHA256SUMS"

expected=$(awk -v f="$file" '{ n = $2; sub(/^\*/, "", n); sub(/^.*\//, "", n); if (n == f) print $1 }' "$tmp/SHA256SUMS" | head -n 1)
[ -n "$expected" ] || fail "SHA256SUMS no incluye $file"
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/$file" | awk '{ print $1 }')
else
    actual=$(shasum -a 256 "$tmp/$file" | awk '{ print $1 }')
fi
[ "$actual" = "$expected" ] || fail "el SHA-256 de $file no coincide: descarga corrupta o alterada"
say "✔ SHA-256 comprobado"

# --- Instalación -------------------------------------------------------------------------------
install_macos() {
    need hdiutil
    dir="${CLUER_INSTALL_DIR:-/Applications}"
    if [ -z "${CLUER_INSTALL_DIR:-}" ] && [ ! -w "$dir" ]; then dir="$HOME/Applications"; fi
    mkdir -p "$dir"
    mnt="$tmp/mnt"
    mkdir -p "$mnt"
    hdiutil attach "$tmp/$file" -nobrowse -noautoopen -readonly -mountpoint "$mnt" -quiet ||
        fail "no se pudo abrir el .dmg"
    [ -d "$mnt/Cluer.app" ] || fail "el .dmg no contiene Cluer.app"
    rm -rf "$dir/Cluer.app"
    cp -R "$mnt/Cluer.app" "$dir/" || fail "no se pudo copiar Cluer.app a $dir"
    hdiutil detach "$mnt" -quiet >/dev/null 2>&1 || true
    mnt=""
    # Por si acaso (p. ej. si el .dmg vino de otro lado): sin cuarentena, macOS no la bloquea.
    xattr -dr com.apple.quarantine "$dir/Cluer.app" 2>/dev/null || true
    say "✔ Cluer instalado en $dir/Cluer.app"
    say "  Ábrelo desde Aplicaciones o con:  open \"$dir/Cluer.app\""
    say "  Si ya estaba abierto, ciérralo y ábrelo de nuevo para usar la versión nueva."
}

install_linux() {
    bin="${CLUER_INSTALL_DIR:-$HOME/.local/bin}"
    mkdir -p "$bin"
    # Se escribe al lado y se renombra: funciona aunque Cluer esté abierto.
    cp "$tmp/$file" "$bin/.cluer.new"
    chmod +x "$bin/.cluer.new"
    mv -f "$bin/.cluer.new" "$bin/cluer"

    apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
    mkdir -p "$apps" "$icons"
    curl -fsSL "https://raw.githubusercontent.com/$REPO/$tag/packaging/macos/icon.svg" \
        -o "$icons/app.cluer.Cluer.svg" 2>/dev/null || true
    cat >"$apps/app.cluer.Cluer.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Cluer
Comment=Asistente de IA en una barra flotante
Exec=$bin/cluer
Icon=app.cluer.Cluer
Categories=Utility;
Terminal=false
EOF
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" >/dev/null 2>&1 || true

    say "✔ Cluer instalado en $bin/cluer (y en el menú de aplicaciones)"
    case ":$PATH:" in
        *":$bin:"*) say "  Ábrelo desde el menú o con:  cluer" ;;
        *) say "  Ábrelo desde el menú o con:  $bin/cluer   ($bin no está en tu PATH)" ;;
    esac
    say "  Necesita glibc 2.39 o posterior (Ubuntu 24.04+, Debian 13, Fedora 40+)."
}

case "$os" in
    Darwin) install_macos ;;
    Linux) install_linux ;;
esac
