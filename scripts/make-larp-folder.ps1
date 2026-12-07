# Builds the folder the title is run from, out of what this repo builds (this fork's script,
# not larp's): the exe, the replacement shaders the build compiled, larp's own launchers from
# docs\launchers, NVIDIA's DLSS files, and Microsoft's Direct3D 12 runtime (fetched from
# nuget.org the first time; see below).
#
#   .\scripts\make-larp-folder.ps1                 fills D:\Larp from the release build
#   .\scripts\make-larp-folder.ps1 -Build          builds the release exe first
#   .\scripts\make-larp-folder.ps1 -NoD3D12        leaves Microsoft's runtime out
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
    [switch]$Build,
    # Leave Microsoft's Direct3D 12 runtime out (larp then uses Windows' own).
    [switch]$NoD3D12
)
$ErrorActionPreference = 'Stop'

# Microsoft's Direct3D 12 runtime, the D3D12 Agility SDK: the one larp is written for
# (`apps\larp\src\agility.rs`: D3D12SDKVersion 620). It is the one part of the folder that
# neither this repo builds nor this PC already has: Microsoft's own package
# Microsoft.Direct3D.D3D12 from nuget.org (33 MB), of which two DLLs are kept. Without it larp
# runs on Windows' own runtime, which has no buffer views by byte offset
# (`crates\larp-gpu\src\byteviews.rs`): a view ending past a buffer's first 4 GiB then removes
# the device. The package and the DLLs are checked against the SHA-256 of the copies this fork
# was tried with, and the DLLs against Microsoft's signature. Microsoft's licence is saved
# beside them; this repository does not carry the files.
$D3D12 = @{
    Version = '1.620.2'
    Package = '70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC'
    Files   = [ordered]@{
        'D3D12Core.dll'      = '70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0'
        'd3d12SDKLayers.dll' = '3140822F550003D322B0A0681E0C40AF7364C561296A1D7EEB96B3258C9CD32D'
    }
}

# Puts the two DLLs into `$dir` unless they are there already; what to say of it.
function Get-D3D12Runtime([string]$dir) {
    $there = $true
    foreach ($name in $D3D12.Files.Keys) {
        $file = Join-Path $dir $name
        if (-not (Test-Path $file) -or (Get-FileHash $file -Algorithm SHA256).Hash -ne $D3D12.Files[$name]) { $there = $false }
    }
    if ($there) { return "Microsoft's $($D3D12.Version), as it was" }
    $version = $D3D12.Version
    $url = "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/$version/microsoft.direct3d.d3d12.$version.nupkg"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $part = Join-Path $dir "microsoft.direct3d.d3d12.$version.nupkg.part"
    $progress = $ProgressPreference
    $ProgressPreference = 'SilentlyContinue'
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        Write-Host "getting Microsoft's Direct3D 12 runtime $version from nuget.org (33 MB) ..."
        Invoke-WebRequest -Uri $url -OutFile $part -UseBasicParsing
        $hash = (Get-FileHash $part -Algorithm SHA256).Hash
        if ($hash -ne $D3D12.Package) { throw "the package is not the one this fork was tried with (SHA-256 $hash)" }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($part)
        try {
            foreach ($name in $D3D12.Files.Keys) {
                $entry = $zip.Entries | Where-Object FullName -eq "build/native/bin/x64/$name"
                if (-not $entry) { throw "the package has no build/native/bin/x64/$name" }
                $new = Join-Path $dir "$name.part"
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $new, $true)
                $hash = (Get-FileHash $new -Algorithm SHA256).Hash
                $signature = Get-AuthenticodeSignature $new
                if ($hash -ne $D3D12.Files[$name]) { throw "$name is not the file this fork was tried with (SHA-256 $hash)" }
                if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') {
                    throw "$name is not validly signed by Microsoft ($($signature.Status))"
                }
            }
            $licence = $zip.Entries | Where-Object FullName -eq 'LICENSE.txt'
            if ($licence) { [IO.Compression.ZipFileExtensions]::ExtractToFile($licence, (Join-Path $dir 'microsoft-d3d12-license.txt'), $true) }
        } finally {
            $zip.Dispose()
        }
        # Both checked: only now do they take their names.
        foreach ($name in $D3D12.Files.Keys) { Move-Item (Join-Path $dir "$name.part") (Join-Path $dir $name) -Force }
        return "Microsoft's $version, fetched from nuget.org"
    } catch {
        Write-Warning "Microsoft's Direct3D 12 runtime was not put in place: $($_.Exception.Message)"
        # larp takes whatever D3D12Core.dll lies there (`apps\larp\src\agility.rs`), so an
        # older copy left in place is said, not passed over as "none".
        if (Test-Path (Join-Path $dir 'D3D12Core.dll')) {
            return "not Microsoft's ${version}: the files already in $dir stay and larp uses those (see the warning above)"
        }
        return "none: larp uses Windows' own (see the warning above)"
    } finally {
        $ProgressPreference = $progress
        Get-ChildItem $dir -Filter '*.part' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    }
}
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$exe = Join-Path $repo 'target\release\larp.exe'
$replacements = Join-Path $repo 'target\shader-replace'
$launchers = Join-Path $repo 'docs\launchers'

# The folder holds a cache and logs of the game: never below the repository.
# A relative -Folder is taken from PowerShell's own location: .NET's current directory is
# the one the process was started in, which `cd` does not move.
$full = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Folder).TrimEnd('\')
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

# Microsoft's Direct3D 12 runtime, beside the exe where larp looks for it.
$runtime = if ($NoD3D12) { "not asked for (-NoD3D12): larp uses Windows' own" } else { Get-D3D12Runtime (Join-Path $bin 'D3D12') }

# The game's folder, as the launchers read it: one line, no byte order mark.
$gameFile = Join-Path $full 'game-dir.txt'
$game = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($GameDir.Trim().Trim('"')).TrimEnd('\')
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
Write-Host "D3D12 runtime $runtime"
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
