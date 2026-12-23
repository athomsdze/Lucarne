# Fabrique, signe et publie une nouvelle version sur GitHub : le Lucarne installé se met à jour tout seul.
# Le projet doit être envoyé sur GitHub avant. -Local dépose la version sur ce PC, sans GitHub.
# La clé privée, chiffrée pour ce compte Windows, vit hors du projet et n'en sort jamais.
param([switch]$Local, [string]$Notes, [switch]$NouvelleCle, [switch]$DejaFabrique)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$secret = Join-Path $HOME '.lucarne\signature.dpapi'
$public = Join-Path $root 'crates\sys-windows\src\update.pub'
$user = [Security.Cryptography.DataProtectionScope]::CurrentUser
if ($NouvelleCle) {
    if (Test-Path $secret) { throw 'Une clé existe déjà : la remplacer couperait les mises à jour.' }
    $key = [Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256)
    New-Item -ItemType Directory -Force (Split-Path $secret) | Out-Null
    $closed = [Security.Cryptography.ProtectedData]::Protect($key.ExportPkcs8PrivateKey(), $null, $user)
    [IO.File]::WriteAllBytes($secret, $closed)
    $q = $key.ExportParameters($false).Q
    [IO.File]::WriteAllText($public, [Convert]::ToHexString([byte[]]($q.X + $q.Y)) + "`n")
    return
}
if (-not $Local) {
    $env:PATH = "$env:ProgramFiles\GitHub CLI;$env:ProgramFiles\Git\cmd;$env:LOCALAPPDATA\Programs\Git\cmd;$env:PATH"
    if (git -C $root status --porcelain) { throw 'Des changements ne sont pas enregistrés dans git.' }
    $commit = git -C $root rev-parse HEAD
    if ((git -C $root ls-remote origin refs/heads/main) -notlike "$commit*") { throw 'Le projet n''est pas à jour sur GitHub : git push.' }
}
$Vers = if ($Local) { Join-Path $HOME 'Lucarne\Mises à jour' } else { Join-Path $root 'dist\publication' }
if (-not $DejaFabrique) { & (Join-Path $PSScriptRoot 'setup.ps1'); if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE } }
$setup = Join-Path $root 'dist\Lucarne-Setup.exe'
# Rien de ce PC ne doit partir : ni dossier personnel, ni nom du compte Windows.
$bytes = [IO.File]::ReadAllBytes($setup)
$private = '(?i)[\\/]Users[\\/]' + [regex]::Escape((Split-Path $HOME -Leaf))
foreach ($e in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
    if ($e.GetString($bytes) -match $private) { throw 'L''installateur contient un chemin de ce PC : publication arrêtée.' }
}
$version = (Get-Item $setup).VersionInfo.ProductVersion.Trim()
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
$key = [Security.Cryptography.ECDsa]::Create(); $read = 0
$key.ImportPkcs8PrivateKey([Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($secret), $null, $user), [ref]$read)
$text = [Text.Encoding]::UTF8.GetBytes("Lucarne`n$version`n$hash")
$signature = [Convert]::ToHexString($key.SignData($text, [Security.Cryptography.HashAlgorithmName]::SHA256)).ToLower()
New-Item -ItemType Directory -Force $Vers | Out-Null
Copy-Item $setup $Vers -Force
# L'annonce arrive en dernier : Lucarne ne lit jamais un installateur à moitié copié.
$notice = [ordered]@{ version = $version; sha256 = $hash; signature = $signature } | ConvertTo-Json -Compress
[IO.File]::WriteAllText((Join-Path $Vers 'annonce.tmp'), $notice)
Move-Item (Join-Path $Vers 'annonce.tmp') (Join-Path $Vers 'mise-a-jour.json') -Force
if ($Local) { "Version $version déposée."; return }
if (-not $Notes) { $Notes = "Lucarne $version" }
# GitHub ne montre la version qu'une fois les deux fichiers reçus.
Push-Location $root
try {
    gh release create "v$version" (Join-Path $Vers 'Lucarne-Setup.exe') (Join-Path $Vers 'mise-a-jour.json') --target $commit --title "Lucarne $version" --notes $Notes
    if ($LASTEXITCODE -ne 0) { throw 'Publication refusée par GitHub.' }
} finally { Pop-Location }
"Version $version publiée."
