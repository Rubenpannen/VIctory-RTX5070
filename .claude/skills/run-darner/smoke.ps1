# Smoke check of the darner app without starting the title: build, CLI answers, config,
# a read-only look at the title's executable, and the asset-policy check.
#   powershell -ExecutionPolicy Bypass -File .claude\skills\run-darner\smoke.ps1 [-NoBuild] [-Exe <title exe>] [-Policy]
# -Exe defaults to the executable named in <game_dir>\MicrosoftGame.config, if game_dir is set
# (darner.toml or DARNER_GAME_DIR). Nothing is written inside the repository.
param(
    [switch]$NoBuild,
    [string]$Exe = '',
    [switch]$Policy
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$darner = Join-Path $root 'target\diag\darner.exe'
$failed = @()

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "   FAILED (exit $LASTEXITCODE)" -ForegroundColor Red
        $script:failed += $name
    }
}

Push-Location $root   # darner.toml is looked for in the current folder
try {
    if (-not $NoBuild) {
        Invoke-Step 'build diag' { cargo build --locked --profile diag -p darner --features diagnostics }
    }
    if (-not (Test-Path $darner)) { Write-Host "No ${darner}: build first."; exit 1 }

    Invoke-Step 'version' { & $darner --version }
    Invoke-Step 'config' { & $darner config }

    if (-not $Exe) {
        $game = $env:DARNER_GAME_DIR
        if (-not $game -and (Test-Path darner.toml)) {
            $line = Select-String -Path darner.toml -Pattern '^\s*game_dir\s*=\s*[''"](.+)[''"]' |
                Select-Object -First 1
            if ($line) { $game = $line.Matches[0].Groups[1].Value }
        }
        $cfg = if ($game) { Join-Path $game 'MicrosoftGame.config' }
        if ($cfg -and (Test-Path $cfg)) {
            $m = Select-String -Path $cfg -Pattern '<Executable Name="([^"]+)"' | Select-Object -First 1
            if ($m) { $Exe = Join-Path $game $m.Matches[0].Groups[1].Value }
        }
    }
    if ($Exe) {
        Invoke-Step 'inspect title exe' { & $darner inspect $Exe }
    } else {
        Write-Host '== inspect skipped: no -Exe and no game_dir with a MicrosoftGame.config'
    }

    if ($Policy) { Invoke-Step 'asset policy' { cargo xtask policy } }
} finally {
    Pop-Location
}
if ($failed) { Write-Host "FAILED: $($failed -join ', ')" -ForegroundColor Red; exit 1 }
Write-Host 'smoke OK' -ForegroundColor Green
