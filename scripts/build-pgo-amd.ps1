param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("train", "optimize")]
    [string]$Mode
)

$ErrorActionPreference = "Stop"

$env:CARGO_HOME = "E:\cargo"
$env:RUSTUP_HOME = "E:\rustup"
$env:RUSTUP_TOOLCHAIN = "1.98.1-x86_64-pc-windows-msvc"
$env:PATH = "E:\cargo\bin;$env:PATH"

$ProfileDir = "E:\magic-v3-run\home\profile"
$MergedProf = Join-Path $ProfileDir "merged.profdata"

if ($Mode -eq "train") {
    New-Item -ItemType Directory -Force -Path $ProfileDir | Out-Null
    Remove-Item (Join-Path $ProfileDir "*.profraw") -ErrorAction SilentlyContinue

    $env:DARNER_PROFILE_TRAIN = "1"
    $env:RUSTFLAGS = "-Cprofile-generate=$ProfileDir"
    $env:DARNER_NATIVE_DIR = "E:\magic-v3\native\target\release"

    Set-Location "E:\magic-v3\native"
    cargo build --release -p darner-native -p darner-pc
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Remove-Item Env:DARNER_PROFILE_TRAIN -ErrorAction SilentlyContinue
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Set-Location "E:\magic-v3"
    cargo build --release -p darner
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Copy-Item "E:\magic-v3\target\release\darner.exe" "E:\magic-v3-run\darner-magic-v3-pgo-train.exe" -Force
    Copy-Item "E:\magic-v3\native\target\release\darner_native.dll" "E:\magic-v3-run\native\darner_native.dll" -Force
    Copy-Item "E:\magic-v3\native\target\release\darner-native.exe" "E:\magic-v3-run\native\darner-native.exe" -Force

    Write-Host "PGO training build ready at E:\magic-v3-run\darner-magic-v3-pgo-train.exe" -ForegroundColor Green
    Write-Host "Play 2-3 minutes (driving + indoor/outdoor) so .profraw files are written to $ProfileDir, then run: .\scripts\build-pgo-amd.ps1 -Mode optimize"
}
elseif ($Mode -eq "optimize") {
    $ProfDataTool = Get-ChildItem "E:\rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\lib\rustlib\x86_64-pc-windows-msvc\bin\llvm-profdata.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
    if (-not $ProfDataTool) {
        Write-Error "llvm-profdata.exe not found under E:\rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\. Run: rustup component add llvm-tools --toolchain 1.98.1-x86_64-pc-windows-msvc"
        exit 1
    }
    $RawFiles = Get-ChildItem $ProfileDir -Filter "*.profraw" -ErrorAction SilentlyContinue
    if (-not $RawFiles) {
        Write-Error "No .profraw files found in $ProfileDir. Run -Mode train and play first."
        exit 1
    }
    & $ProfDataTool merge -o $MergedProf ($RawFiles | ForEach-Object { $_.FullName })
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $env:RUSTFLAGS = "-Cprofile-use=$MergedProf"
    $env:DARNER_NATIVE_DIR = "E:\magic-v3\native\target\release"

    Set-Location "E:\magic-v3\native"
    cargo build --release -p darner-native -p darner-pc
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Set-Location "E:\magic-v3"
    cargo build --release -p darner
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Copy-Item "E:\magic-v3\target\release\darner.exe" "E:\magic-v3-run\darner-magic-v3.exe" -Force
    Copy-Item "E:\magic-v3\native\target\release\darner_native.dll" "E:\magic-v3-run\native\darner_native.dll" -Force
    Copy-Item "E:\magic-v3\native\target\release\darner-native.exe" "E:\magic-v3-run\native\darner-native.exe" -Force

    Write-Host "PGO-optimized Magic V3.9 deployed to E:\magic-v3-run\darner-magic-v3.exe" -ForegroundColor Cyan
}
