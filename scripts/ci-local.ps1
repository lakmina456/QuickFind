<#
.SYNOPSIS
  Run the same checks as GitHub CI before a push.

.DESCRIPTION
  Matches .github/workflows/ci.yml: rustfmt, clippy with warnings as errors,
  tests, the ignored search benchmark, and cargo deny. A non-zero exit means
  the push must not go out.

.EXAMPLE
  .\scripts\ci-local.ps1
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$app = Join-Path $root 'app'

function Invoke-Check {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][scriptblock]$Body
    )
    Write-Host "==> $Name"
    & $Body
    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed (exit $LASTEXITCODE). Fix this before git push."
    }
}

Push-Location $app
try {
    Invoke-Check 'Formatting' { cargo fmt --check }
    Invoke-Check 'Clippy' { cargo clippy --all-targets -- -D warnings }
    Invoke-Check 'Tests' { cargo test }
    $env:QF_BENCH_BUDGET_MS = '4000'
    Invoke-Check 'Search benchmark' { cargo test --release -- --ignored --nocapture query_benchmark }
    Invoke-Check 'Licences and advisories' { cargo deny --all-features check }
} finally {
    Pop-Location
}

Write-Host 'Local CI passed. Safe to git push.'
