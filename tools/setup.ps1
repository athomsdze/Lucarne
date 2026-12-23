# Fabrique l'installateur unique : dist\Lucarne-Setup.exe
$root = Split-Path $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$cargo = Join-Path $PSScriptRoot 'cargo.ps1'
& $cargo build --locked --release -p app -p guardian
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
try {
    $env:LUCARNE_PROGRAMS = Join-Path $target 'release'
    & $cargo build --locked --release -p setup
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally { $env:LUCARNE_PROGRAMS = $null }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item (Join-Path $target 'release\setup.exe') (Join-Path $dist 'Lucarne-Setup.exe') -Force
