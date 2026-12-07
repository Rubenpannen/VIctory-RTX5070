# Smoke check of the larp app without starting the title: build, CLI answers, and, when the
# title's folder is known, the paths and a read-only look at the title's executable.
#   powershell -ExecutionPolicy Bypass -File .claude\skills\run-larp\smoke.ps1 [-NoBuild] [-Exe <title exe>]
# -Exe defaults to the executable named in <LARP_GAME_DIR>\MicrosoftGame.config, if that
# variable is set. Nothing is written inside the repository.
param(
    [switch]$NoBuild,
    [string]$Exe = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$larp = Join-Path $root 'target\diag\larp.exe'
$failed = @()

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    & $body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "   FAILED (exit $LASTEXITCODE)" -ForegroundColor Red
        $script:failed += $name
    }
}

Push-Location $root
try {
    if (-not $NoBuild) {
        # The build compiles the replacement shaders with dxc: the one beside the validator
        # this fork uses, where it is there (else the build takes the Windows SDK's), as
        # scripts\make-larp-folder.ps1 does. A build with another dxc makes them all again.
        $dxc = 'C:\Tools\dxc\bin\x64\dxc.exe'
        if (-not $env:DXC -and (Test-Path $dxc)) { $env:DXC = $dxc }
        Invoke-Step 'build diag' { cargo build --locked --profile diag -p larp --features diagnostics }
    }
    if (-not (Test-Path $larp)) { Write-Host "No ${larp}: build first."; exit 1 }

    Invoke-Step 'version' { & $larp --version }
    Invoke-Step 'help' { & $larp --help }

    $game = $env:LARP_GAME_DIR
    if ($game) { Invoke-Step 'config' { & $larp config } }
    if (-not $Exe) {
        $cfg = if ($game) { Join-Path $game 'MicrosoftGame.config' }
        if ($cfg -and (Test-Path $cfg)) {
            $m = Select-String -Path $cfg -Pattern '<Executable Name="([^"]+)"' | Select-Object -First 1
            if ($m) { $Exe = Join-Path $game $m.Matches[0].Groups[1].Value }
        }
    }
    if ($Exe) {
        Invoke-Step 'inspect title exe' { & $larp inspect $Exe }
    } else {
        Write-Host '== inspect skipped: no -Exe and no LARP_GAME_DIR with a MicrosoftGame.config'
    }
} finally {
    Pop-Location
}
if ($failed) { Write-Host "FAILED: $($failed -join ', ')" -ForegroundColor Red; exit 1 }
Write-Host 'smoke OK' -ForegroundColor Green
