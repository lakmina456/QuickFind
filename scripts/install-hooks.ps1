<#
.SYNOPSIS
  Install the pre-push hook that runs scripts/ci-local.ps1.

.DESCRIPTION
  Copies .githooks/pre-push into .git/hooks so git push refuses to upload
  when local CI fails. Does not change git config.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$src = Join-Path $root '.githooks\pre-push'
$gitDir = Join-Path $root '.git'
if (-not (Test-Path $gitDir)) { throw "No .git directory at $root" }
$hooks = Join-Path $gitDir 'hooks'
New-Item -ItemType Directory -Force -Path $hooks | Out-Null
$dest = Join-Path $hooks 'pre-push'
# Git for Windows runs hooks with sh; CRLF in the shebang breaks that.
$text = [IO.File]::ReadAllText($src) -replace "`r`n", "`n" -replace "`r", "`n"
$utf8 = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText($dest, $text, $utf8)
Write-Host "Installed pre-push hook at $dest"
