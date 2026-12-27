<#
.SYNOPSIS
  Cut a QuickFind release: bump the version, commit, tag, and (with -Push) push.

.DESCRIPTION
  Pushing a tag v<version> starts .github/workflows/release.yml, which builds, signs,
  and publishes the GitHub Release. Running copies of QuickFind find that release
  through the in-app updater (GitHub "releases/latest" API).

  Merging develop into main also starts that workflow, which bumps the patch
  version and publishes. Use this script for a manual tag; do not also merge
  the same version to main.

  The updater compares the app's built-in version (app/Cargo.toml) with the tag, so
  the two must match. The release workflow refuses to publish when they don't.

.EXAMPLE
  .\scripts\release.ps1 0.2.0          # bump, commit, tag locally (review, then push)
  .\scripts\release.ps1 0.2.0 -Push    # ... and push main + the tag

.NOTES
  Pre-releases (0.3.0-beta.1) are tagged too, but publish them as a GitHub
  "pre-release": the updater only offers the latest full release.
#>
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [switch]$Push
)
$ErrorActionPreference = 'Stop'

# Windows PowerShell 5.1 turns any git stderr text (CRLF warnings, push progress) into a
# terminating error under 'Stop', so judge git by its exit code instead.
function Invoke-Git {
    $prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { git @args 2>&1 | ForEach-Object { "$_" } } finally { $ErrorActionPreference = $prev }
    if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' ') failed (exit $LASTEXITCODE)" }
}

Set-Location (Split-Path $PSScriptRoot -Parent)

$Version = $Version.TrimStart('v')
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "Version must look like 1.2.3 or 1.2.3-beta.1 (got '$Version')" }
$tag = "v$Version"

if (git status --porcelain) { throw "The working tree has uncommitted changes. Commit or stash them first." }
if (git tag --list $tag) { throw "Tag $tag already exists." }
$branch = git rev-parse --abbrev-ref HEAD
if ($branch -ne 'main' -and $branch -ne 'develop') { Write-Warning "You are on '$branch', not 'main' or 'develop'." }

$utf8 = New-Object System.Text.UTF8Encoding($false)
$toml = 'app\Cargo.toml'
$text = [IO.File]::ReadAllText($toml)
$current = [regex]::Match($text, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if ($current -eq $Version) { throw "app/Cargo.toml is already at $Version." }
[IO.File]::WriteAllText($toml, [regex]::Replace($text, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1), $utf8)

# Keep Cargo.lock in step (the package's own entry only; no dependency changes).
$lock = 'app\Cargo.lock'
$ltext = [IO.File]::ReadAllText($lock)
$ltext = [regex]::Replace($ltext, '(name = "quickfind"\r?\nversion = )"[^"]+"', "`$1`"$Version`"", 1)
[IO.File]::WriteAllText($lock, $ltext, $utf8)

Invoke-Git add $toml $lock
Invoke-Git commit -m "Release $tag"
Invoke-Git tag -a $tag -m "QuickFind $Version"
Write-Host "Bumped $current -> $Version and tagged $tag."

if ($Push) {
    & (Join-Path $PSScriptRoot 'ci-local.ps1')
    if ($LASTEXITCODE -ne 0) { throw "Local CI failed. The release was not pushed." }
    Invoke-Git push origin $branch
    Invoke-Git push origin $tag
    Write-Host "Pushed. Watch the build: https://github.com/lakmina456/QuickFind/actions"
} else {
    Write-Host "Review with 'git show', then publish with:  git push origin $branch; git push origin $tag"
}
