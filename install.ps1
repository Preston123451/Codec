# Build + install Codec for the current Windows user (no admin needed).
# Your music, accounts and playlists live in %LOCALAPPDATA%\Codec and are never touched.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\Codec'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $exe = Join-Path $dir 'codec-player.exe'
    try { Copy-Item (Join-Path $target 'release\codec-player.exe') $exe -Force }
    catch { throw "Could not replace $exe. Close Codec and run this again." }
    $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Codec.lnk'))
    $lnk.TargetPath = $exe
    $lnk.WorkingDirectory = $dir
    $lnk.Description = 'Free, ad-free music player'
    $lnk.Save()
    Write-Host "Installed: $exe (find Codec in the Start menu)"
} finally { Pop-Location }