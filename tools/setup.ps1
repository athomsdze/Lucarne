# Fabrique l'installateur unique : dist\Lucarne-Setup.exe
$root = Split-Path $PSScriptRoot
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$cargo = Join-Path $PSScriptRoot 'cargo.ps1'
# Le compilateur écrit l'emplacement des sources dans les programmes : sans cela, le nom du compte
# Windows s'y retrouverait.
$hide = "target.x86_64-pc-windows-gnu.rustflags=['--remap-path-prefix=$HOME=~']"
& $cargo build --config $hide --locked --release -p app -p guardian
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
try {
    $env:LUCARNE_PROGRAMS = Join-Path $target 'release'
    & $cargo build --config $hide --locked --release -p setup
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally { $env:LUCARNE_PROGRAMS = $null }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item (Join-Path $target 'release\setup.exe') (Join-Path $dist 'Lucarne-Setup.exe') -Force
