# Assemble la page des fenêtres Mails et Drive avec un faux Google, pour l'ouvrir dans un navigateur.
# Rien n'est envoyé nulle part. Mode : « mails » ou « drive », avec « clair » au besoin.
param([Parameter(Mandatory)][string]$Out, [string]$Mode = 'mails')
$ErrorActionPreference = 'Stop'
$dir = Join-Path $PSScriptRoot '..\crates\app\src\page'
$read = { param($n) [IO.File]::ReadAllText((Join-Path $dir $n)) }
$script = "window.ESSAI = '$Mode';`n" + ('essai.js', 'commun.js', 'mails.js', 'drive.js' | ForEach-Object { & $read $_ }) -join "`n"
$page = (& $read 'page.html').Replace('NONCE', 'essai').Replace("`nSCRIPT`n", "`n$script`n")
[IO.File]::WriteAllText($Out, $page)
