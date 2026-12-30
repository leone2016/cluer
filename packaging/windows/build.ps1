# Arma target\dist\cluer-<versión>-windows-x64-setup.exe con GTK 4 dentro.
#
# Antes: GTK 4 de gvsbuild descomprimido en $env:GTK_DIR (lo hace el workflow de release) y
# `cargo xtask bundle` (binario --release con CLUER_VERSION). Necesita Inno Setup 6 (iscc).
#
# Estructura instalada (GTK la busca relativa a bin\):
#   bin\cluer.exe + DLLs   share\glib-2.0\schemas   share\icons   lib\gdk-pixbuf-2.0   cluer.ico
param(
    [Parameter(Mandatory)] [string] $Version,      # el tag (vcluer-...)
    [Parameter(Mandatory)] [string] $WinVersion,   # a.b.c.d (cargo xtask version <tag>)
    [string] $Gtk = $env:GTK_DIR
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$stage = "$root\target\windows\Cluer"
$dist = "$root\target\dist"
$exe = "$root\target\release\cluer.exe"
if (-not $Gtk -or -not (Test-Path "$Gtk\bin\gtk-4-1.dll")) { throw "GTK_DIR no apunta a GTK 4 de gvsbuild" }
if (-not (Test-Path $exe)) { throw "falta ${exe}: antes, cargo xtask bundle" }

Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$stage\bin", "$stage\share\glib-2.0\schemas", "$stage\lib", $dist | Out-Null

Copy-Item $exe "$stage\bin\"
# Todas las DLL de GTK y sus dependencias (sin los .pdb de depuración).
Copy-Item "$Gtk\bin\*.dll" "$stage\bin\"
Copy-Item "$Gtk\bin\gdk-pixbuf-query-loaders.exe" "$stage\bin\"

# Esquemas de ajustes de GTK, compilados.
Copy-Item "$Gtk\share\glib-2.0\schemas\*.xml" "$stage\share\glib-2.0\schemas\"
& "$Gtk\bin\glib-compile-schemas.exe" "$stage\share\glib-2.0\schemas"
if ($LASTEXITCODE -ne 0) { throw "glib-compile-schemas falló" }

# Lectores de imágenes (SVG para los iconos); la caché se escribe al instalar.
Copy-Item -Recurse "$Gtk\lib\gdk-pixbuf-2.0" "$stage\lib\"
Remove-Item -Force "$stage\lib\gdk-pixbuf-2.0\2.10.0\loaders.cache" -ErrorAction SilentlyContinue
Get-ChildItem -Recurse "$stage\lib" -Include *.pdb, *.lib | Remove-Item -Force
foreach ($theme in "hicolor", "Adwaita") {
    if (Test-Path "$Gtk\share\icons\$theme") {
        New-Item -ItemType Directory -Force "$stage\share\icons" | Out-Null
        Copy-Item -Recurse "$Gtk\share\icons\$theme" "$stage\share\icons\"
    }
}

# Icono: SVG → PNG 256 px → .ico (un .ico puede llevar el PNG tal cual).
$png = "$root\target\windows\cluer.png"
& "$Gtk\bin\rsvg-convert.exe" -w 256 -h 256 "$root\packaging\macos\icon.svg" -o $png
if ($LASTEXITCODE -ne 0) { throw "rsvg-convert falló" }
$bytes = [IO.File]::ReadAllBytes($png)
$ico = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter($ico)
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]1)           # cabecera: 1 imagen
$w.Write([Byte]0); $w.Write([Byte]0); $w.Write([Byte]0); $w.Write([Byte]0) # 256x256, sin paleta
$w.Write([UInt16]1); $w.Write([UInt16]32); $w.Write([UInt32]$bytes.Length); $w.Write([UInt32]22)
$w.Write($bytes)
[IO.File]::WriteAllBytes("$stage\cluer.ico", $ico.ToArray())

$iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
if (-not $iscc) { $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
$name = "cluer-$($Version -replace '^vcluer-', '')-windows-x64-setup"
& $iscc /Q "/DOutName=$name" "/DAppVersion=$Version" "/DWinVersion=$WinVersion" "/DStage=$stage" "/DOutDir=$dist" "$PSScriptRoot\cluer.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup falló" }
Write-Output "→ $dist\$name.exe"
