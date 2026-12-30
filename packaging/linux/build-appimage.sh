#!/usr/bin/env bash
# Arma target/dist/cluer-<versión>-linux-<arch>.AppImage con GTK 4 dentro (linuxdeploy + su plugin de GTK).
#
# Antes: `cargo xtask bundle` (o `cargo build --release -p cluer` con CLUER_VERSION).
# Necesita: libgtk-4-dev, librsvg2-dev (y librsvg2-bin para el icono), file, curl.
# Las herramientas se descargan en versiones fijas y se comprueba su SHA-256.
#
# En ejecución hace falta `parec` (pulseaudio-utils) para el audio: no va dentro.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
arch="$(uname -m)"
version="${CLUER_VERSION:-dev}"
file_version="${version#vcluer-}"
work="$root/target/appimage"
dist="$root/target/dist"

LINUXDEPLOY_TAG="1-alpha-20251107-1"
PLUGIN_GTK_COMMIT="87d45fbe85bfcb31d885c4c66baba34b26443997"
PLUGIN_GTK_SHA256="2e5ca25dd35816e963f37f4e98479c928eea841dc75aed1314cb6cccee136207"
case "$arch" in
  x86_64) LINUXDEPLOY_SHA256="c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d" ;;
  aarch64) LINUXDEPLOY_SHA256="620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff" ;;
  *) echo "arquitectura no soportada: $arch" >&2; exit 1 ;;
esac

exe="$root/target/release/cluer"
[ -x "$exe" ] || { echo "falta $exe: antes, cargo xtask bundle" >&2; exit 1; }

fetch() { # url destino sha256
  curl -fsSL --retry 3 -o "$2" "$1"
  echo "$3  $2" | sha256sum -c --quiet - || { echo "SHA-256 distinto: $1" >&2; exit 1; }
  chmod +x "$2"
}

rm -rf "$work"
mkdir -p "$work" "$dist"
cd "$work"
fetch "https://github.com/linuxdeploy/linuxdeploy/releases/download/$LINUXDEPLOY_TAG/linuxdeploy-$arch.AppImage" \
  linuxdeploy "$LINUXDEPLOY_SHA256"
fetch "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/$PLUGIN_GTK_COMMIT/linuxdeploy-plugin-gtk.sh" \
  linuxdeploy-plugin-gtk.sh "$PLUGIN_GTK_SHA256"

rsvg-convert -w 256 -h 256 "$root/packaging/macos/icon.svg" -o app.cluer.Cluer.png

# Sin FUSE (contenedores, CI): las AppImage de las herramientas se extraen y ejecutan.
export APPIMAGE_EXTRACT_AND_RUN=1
export DEPLOY_GTK_VERSION=4
export LINUXDEPLOY_OUTPUT_VERSION="$version"
export PATH="$work:$PATH"
./linuxdeploy --appdir AppDir \
  --executable "$exe" \
  --desktop-file "$root/packaging/linux/app.cluer.Cluer.desktop" \
  --icon-file app.cluer.Cluer.png \
  --plugin gtk \
  --output appimage

out="$dist/cluer-$file_version-linux-$arch.AppImage"
mv Cluer-*"$arch".AppImage "$out"
echo "→ $out"
