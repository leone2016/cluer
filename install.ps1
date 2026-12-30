# Instala (o actualiza) Cluer en Windows x64. En PowerShell:
#
#   irm https://raw.githubusercontent.com/leone2016/cluer/main/install.ps1 | iex
#
# Baja el instalador del último release publicado en GitHub, comprueba su SHA-256 con el
# SHA256SUMS del release y lo ejecuta en modo silencioso, solo para tu usuario (sin permisos de
# administrador): queda en %LOCALAPPDATA%\Programs\Cluer, con acceso en el menú Inicio.
#
# Lo descargado así no lleva la marca de «descargado de internet», por lo que Windows SmartScreen
# no lo frena (el instalador no está firmado).
#
# Variable opcional: $env:CLUER_VERSION = "vcluer-AAAA-MM-DD-HH.MM.SS" (una versión concreta).
#
# Todo va dentro de una función: con `irm | iex`, un `exit` cerraría la ventana de PowerShell.

function Install-Cluer {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # la barra de progreso hace lentísimo Invoke-WebRequest
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    $repo = if ($env:CLUER_REPO) { $env:CLUER_REPO } else { 'leone2016/cluer' }
    $api = if ($env:CLUER_API) { $env:CLUER_API } else { 'https://api.github.com' }
    $suffix = '-windows-x64-setup.exe'

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'Cluer para Windows solo está compilado para 64 bits (x64).'
    }

    $url = "$api/repos/$repo/releases/latest"
    if ($env:CLUER_VERSION) { $url = "$api/repos/$repo/releases/tags/$($env:CLUER_VERSION)" }
    Write-Host "→ Buscando la versión en github.com/${repo}…"
    try {
        $release = Invoke-RestMethod -Uri $url -Headers @{ 'User-Agent' = 'cluer-install'; 'Accept' = 'application/vnd.github+json' }
    } catch {
        throw "No se encontró ningún release publicado ($url): $($_.Exception.Message)"
    }
    $tag = $release.tag_name
    $asset = $release.assets | Where-Object { $_.name.EndsWith($suffix) } | Select-Object -First 1
    $sums = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS' } | Select-Object -First 1
    if (-not $asset) { throw "El release $tag no tiene instalador para Windows (*$suffix)." }
    if (-not $sums) { throw "El release $tag no tiene SHA256SUMS." }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("cluer-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $exe = Join-Path $tmp $asset.name
        Write-Host "→ Descargando Cluer $tag ($($asset.name))…"
        Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exe -UseBasicParsing
        $sumsText = (Invoke-WebRequest -Uri $sums.browser_download_url -UseBasicParsing).Content
        if ($sumsText -is [byte[]]) { $sumsText = [Text.Encoding]::UTF8.GetString($sumsText) }

        $expected = $null
        foreach ($line in ($sumsText -split "`n")) {
            $parts = $line.Trim() -split '\s+', 2
            if ($parts.Count -eq 2 -and (Split-Path -Leaf $parts[1].TrimStart('*')) -eq $asset.name) {
                $expected = $parts[0].ToLowerInvariant()
                break
            }
        }
        if (-not $expected) { throw "SHA256SUMS no incluye $($asset.name)." }
        $actual = (Get-FileHash -Algorithm SHA256 -Path $exe).Hash.ToLowerInvariant()
        if ($actual -ne $expected) { throw "El SHA-256 de $($asset.name) no coincide: descarga corrupta o alterada." }
        Write-Host '✔ SHA-256 comprobado'

        # Si Cluer está abierto, el instalador no puede reemplazar sus archivos.
        Get-Process -Name 'cluer' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

        Write-Host '→ Instalando…'
        $p = Start-Process -FilePath $exe -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER' -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "El instalador terminó con el código $($p.ExitCode)." }
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }

    $app = Join-Path $env:LOCALAPPDATA 'Programs\Cluer\bin\cluer.exe'
    Write-Host "✔ Cluer $tag instalado. Está en el menú Inicio."
    if (Test-Path $app) {
        Start-Process -FilePath $app
    }
}

try {
    Install-Cluer
} catch {
    Write-Host "error: $($_.Exception.Message)" -ForegroundColor Red
}
