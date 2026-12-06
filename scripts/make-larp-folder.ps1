# Builds the folder the title is run from, out of what this repo builds (this fork's script,
# not larp's): the exe, the replacement shaders the build compiled, larp's own launchers from
# docs\launchers, and NVIDIA's DLSS files.
#
#   .\scripts\make-larp-folder.ps1                 fills D:\Larp from the release build
#   .\scripts\make-larp-folder.ps1 -Build          builds the release exe first
#   .\scripts\make-larp-folder.ps1 -Folder E:\Larp -GameDir E:\Games\TheTitle
#
# Run it again after every build: it copies the exe and the replacement shaders anew. It never
# touches the folder's cache\, data\, logs\, mods\ or controls.ini, and it refuses to run while
# a larp.exe of that folder is running. Nothing is written inside the repository.
#
# The defaults below are this PC's (the fork is kept for one PC): change them here or pass the
# parameters.
param(
    # The folder to fill. It must lie outside the repository.
    [string]$Folder = 'D:\Larp',
    # The game's folder (the one with game_scarlett_master.exe), written to game-dir.txt.
    [string]$GameDir = 'D:\Games\GTA6.Xbox.v1.0.2.1',
    # Where NVIDIA's DLSS files (nvngx_dlss*.dll) lie on this PC. Skipped with a note if absent.
    [string]$DlssFrom = 'D:\victory-data\data\nvidia-sdk\Streamline\bin\x64',
    # Build the release exe first (cargo build --locked --release -p larp).
    [switch]$Build
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$exe = Join-Path $repo 'target\release\larp.exe'
$replacements = Join-Path $repo 'target\shader-replace'
$launchers = Join-Path $repo 'docs\launchers'

# The folder holds a cache and logs of the game: never below the repository.
$full = [IO.Path]::GetFullPath($Folder).TrimEnd('\')
if (($full + '\').StartsWith($repo.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw "$full lies inside the repository: choose a folder outside it"
}

# Not under a running title: Windows would refuse the exe, and the shaders would change under it.
$bin = Join-Path $full 'bin'
$running = Get-Process larp -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($full + '\', [StringComparison]::OrdinalIgnoreCase) }
if ($running) { throw "a larp.exe of $full is running (pid $($running.Id -join ', ')): close the title first" }

if ($Build) {
    Push-Location $repo
    try {
        # The build compiles the replacement shaders with dxc: the one beside the validator
        # this fork uses, where it is there (else the build takes the Windows SDK's).
        $dxc = 'C:\Tools\dxc\bin\x64\dxc.exe'
        if (-not $env:DXC -and (Test-Path $dxc)) { $env:DXC = $dxc }
        cargo build --locked --release -p larp
        if ($LASTEXITCODE -ne 0) { throw "the release build failed (exit $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path $exe)) { throw "no $exe : build first (-Build)" }
if (-not (Test-Path $replacements)) { throw "no $replacements : build first (-Build)" }

New-Item -ItemType Directory -Force $bin | Out-Null

# The exe.
Copy-Item $exe (Join-Path $bin 'larp.exe') -Force

# The replacement shaders, mirrored: one that the build no longer makes goes from the folder too.
robocopy $replacements (Join-Path $bin 'shader-replace') /MIR /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy of the replacement shaders failed (exit $LASTEXITCODE)" }
$global:LASTEXITCODE = 0

# larp's launchers (docs\launchers\README.md says what each sets).
Copy-Item (Join-Path $launchers '*.bat') $full -Force

# NVIDIA's DLSS files.
$dlss = @()
if (Test-Path $DlssFrom) { $dlss = @(Get-ChildItem (Join-Path $DlssFrom 'nvngx_dlss*.dll')) }
if ($dlss) {
    New-Item -ItemType Directory -Force (Join-Path $bin 'dlss') | Out-Null
    $dlss | Copy-Item -Destination (Join-Path $bin 'dlss') -Force
}

# The game's folder, as the launchers read it: one line, no byte order mark.
$gameFile = Join-Path $full 'game-dir.txt'
$game = $GameDir.Trim().Trim('"').TrimEnd('\')
if (Test-Path (Join-Path $game 'game_scarlett_master.exe')) {
    [IO.File]::WriteAllText($gameFile, $game + "`r`n", (New-Object Text.UTF8Encoding($false)))
} elseif (Test-Path $gameFile) {
    Write-Warning "no game_scarlett_master.exe in ${game}: game-dir.txt is left as it was"
} else {
    Write-Warning "no game_scarlett_master.exe in ${game}: no game-dir.txt written; run 1-Select-Game-Folder.bat in $full"
}

# What is there now.
$built = (Get-Item $exe).LastWriteTime
$count = @(Get-ChildItem (Join-Path $bin 'shader-replace') -Recurse -File).Count
Write-Host "folder        $full"
Write-Host "larp.exe      built $($built.ToString('yyyy-MM-dd HH:mm'))"
Write-Host "replacements  $count files"
Write-Host "launchers     $(@(Get-ChildItem (Join-Path $full '*.bat')).Count) .bat files"
if ($dlss) {
    Write-Host "DLSS          $(($dlss | ForEach-Object Name) -join ', ')"
} else {
    Write-Host "DLSS          none copied: no nvngx_dlss*.dll in $DlssFrom"
}
if (Test-Path $gameFile) { Write-Host "game          $((Get-Content $gameFile -TotalCount 1).Trim())" }
foreach ($kept in 'cache', 'data', 'logs') {
    if (Test-Path (Join-Path $full $kept)) { Write-Host "kept as it is $kept\" }
}
# Is a source file newer than the exe? Only said, not acted on.
$newer = @(git -C $repo ls-files -- apps crates shaders Cargo.toml Cargo.lock rust-toolchain.toml 2>$null |
    ForEach-Object { Get-Item -LiteralPath (Join-Path $repo $_) -ErrorAction SilentlyContinue } |
    Where-Object { $_.LastWriteTime -gt $built })
if ($newer) {
    Write-Warning "$($newer.Count) source file(s) are newer than the exe (for instance $($newer[0].Name)): run this script with -Build"
}
Write-Host "start it with one of the launchers in $full, for instance:"
Write-Host "  & $full\4-Play-SeriesX-Gamepad-Xbox.bat"
