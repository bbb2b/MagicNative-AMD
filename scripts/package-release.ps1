param(
    [string]$Version = "MagicNative-AMD-v1.0.0",
    [string]$D3D12Dir = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$NativeDir = Join-Path $RepoRoot "native"
$NativeReleaseDir = Join-Path $NativeDir "target\release"
$DistRoot = Join-Path $RepoRoot "dist"
$StageDir = Join-Path $DistRoot $Version
$ZipPath = Join-Path $DistRoot "$Version-win64.zip"

if (-not $SkipBuild) {
    Write-Host "==> Building native runtime (darner-native)..." -ForegroundColor Cyan
    Push-Location $NativeDir
    try {
        cargo build --release --locked -p darner-native
        if ($LASTEXITCODE -ne 0) { throw "native build failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }

    if (-not (Test-Path (Join-Path $NativeReleaseDir "darner_native.dll"))) {
        throw "Missing darner_native.dll in $NativeReleaseDir"
    }
    if (-not (Test-Path (Join-Path $NativeReleaseDir "darner-native.exe"))) {
        throw "Missing darner-native.exe in $NativeReleaseDir"
    }

    $env:DARNER_BUILD = $Version
    $env:DARNER_NATIVE_DIR = $NativeReleaseDir
    if ($D3D12Dir -and (Test-Path (Join-Path $D3D12Dir "D3D12Core.dll"))) {
        $env:DARNER_D3D12_DIR = $D3D12Dir
        Write-Host "==> Bundling D3D12 Agility SDK from $D3D12Dir" -ForegroundColor Cyan
    } else {
        Remove-Item Env:DARNER_D3D12_DIR -ErrorAction SilentlyContinue
        Write-Host "==> D3D12Dir not provided or missing D3D12Core.dll; building without bundled D3D12" -ForegroundColor Yellow
    }

    Write-Host "==> Building launcher ($Version)..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    try {
        cargo build --release --locked -p darner
        if ($LASTEXITCODE -ne 0) { throw "darner build failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

$ExeSource = Join-Path $RepoRoot "target\release\darner.exe"
if (-not (Test-Path $ExeSource)) {
    throw "Missing built executable: $ExeSource"
}

if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
New-Item -ItemType Directory -Path (Join-Path $StageDir "docs") -Force | Out-Null

$ExeDest = Join-Path $StageDir "MagicNative-AMD.exe"
Copy-Item $ExeSource $ExeDest -Force
Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md") -Force
Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE") -Force
Copy-Item (Join-Path $RepoRoot "NOTICE.md") (Join-Path $StageDir "NOTICE.md") -Force
Copy-Item (Join-Path $RepoRoot "docs\PORTWATCH_AMD_NATIVE.md") (Join-Path $StageDir "docs\PORTWATCH_AMD_NATIVE.md") -Force

$LaunchBat = @'
@echo off
setlocal
cd /d "%~dp0"

REM === MagicNative-AMD Portable Launcher ===
REM 1. Set GAME_DIR to your lawfully obtained Xbox Series v1.0.2.1 (b99f876b) folder:
set "GAME_DIR=C:\Games\GTA6"

REM 2. Optional: keep data/cache portable inside this folder (comment out to use %LOCALAPPDATA%\darner):
set "DARNER_HOME=%~dp0home"
set "DARNER_DATA_DIR=%~dp0home\data"
set "DARNER_CACHE_DIR=%~dp0cache"
set "DARNER_DATA_DIR_PICKED=1"

REM 3. Optional AMD/XeSS paths (if placed beside MagicNative-AMD.exe):
if exist "%~dp0fsr\amd_fidelityfx_loader_dx12.dll" set "DARNER_FIDELITYFX_DIR=%~dp0fsr"
if exist "%~dp0xess\libxess.dll" set "DARNER_XESS_PATH=%~dp0xess"

if not exist "%GAME_DIR%\game_scarlett_master.exe" (
    echo [ERROR] Please edit launch-magic-amd.bat and set GAME_DIR to the folder containing game_scarlett_master.exe.
    echo         Current GAME_DIR: "%GAME_DIR%"
    pause
    exit /b 1
)

"%~dp0MagicNative-AMD.exe" run "%GAME_DIR%\game_scarlett_master.exe" --execute
endlocal
'@
Set-Content -Path (Join-Path $StageDir "launch-magic-amd.bat") -Value $LaunchBat -Encoding ASCII

$ShaLines = Get-ChildItem -Path $StageDir -Recurse -File | Sort-Object FullName | ForEach-Object {
    $hash = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $rel = $_.FullName.Substring($StageDir.Length + 1).Replace('\', '/')
    "$hash  $rel"
}
$ShaPath = Join-Path $StageDir "SHA256SUMS.txt"
Set-Content -Path $ShaPath -Value $ShaLines -Encoding ASCII

Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -Force
$ZipHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$ZipSize = (Get-Item $ZipPath).Length

Write-Host ""
Write-Host "Release package ready:" -ForegroundColor Green
Write-Host "  Folder : $StageDir"
Write-Host "  Archive: $ZipPath ($ZipSize bytes)"
Write-Host "  SHA-256: $ZipHash"
