# Fabrique d'abord notre mini-outil dlltool, puis lance cargo avec lui.
# Exemple : .\tools\cargo.ps1 test --locked --workspace
$cargo = Join-Path $HOME '.cargo\bin\cargo.exe'
$path = $env:PATH
Push-Location (Split-Path $PSScriptRoot)
try {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Get-Location) 'target' }
    $tools = Join-Path $target 'outils'
    & $cargo build --quiet --locked --release -p dlltool --target-dir $tools
    $code = $LASTEXITCODE
    if ($code -eq 0) {
        $env:PATH = "$tools\release;$path"
        & $cargo @args
        $code = $LASTEXITCODE
    }
} finally {
    $env:PATH = $path
    Pop-Location
}
exit $code