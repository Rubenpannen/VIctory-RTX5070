# Starts the title with the settings this fork is played with (README.md, "How to run it").
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -RayTracing   the title's own ray-traced indirect light: lit interiors, about a third slower
# -Build        target\diag (the default, the build all measurements are of) or target\release
# -Display      the title's output size (VICTORY_OUTPUT): 2560x1440 (the default), 1920x1080,
#               1664x936, 1280x720, 'monitor' (this PC's main screen, if it is one of those or
#               3840x2160) or 'console' (left alone: 3840x2160, as the dump's settings say)
# -RenderScale  the title's own upscaler's scale (VICTORY_RENDER_SCALE, Series X): 1.0 (the
#               default: it renders at the output size), 0.5 to 1.0, or 'title' (its own 2/3)
# -Console      the console the title sees: series-x (the default) or series-s
# -Dlss         NVIDIA DLSS takes the title's upscaling (docs/dlss.md; NVIDIA's files from
#               scripts\get-nvidia-sdks.ps1): off (the default), dlaa, quality, balanced,
#               performance; the scene renders at that mode's scale (-RenderScale only if DLSS
#               turns out not to be available)
# -FrameGen     DLSS frame generation as well (needs -Dlss); -FrameGenX 2 to 6:
#               frames shown per frame rendered (2 by default); 7: DLSS's dynamic mode, as
#               many as the display's refresh rate asks (RTX 50; 2x on other cards)
# -More        other settings: -More @{VICTORY_PANEL='1'}
# -Log          also write the whole log to <data_dir>\logs\play-<date>-<time>.log (data_dir from
#               victory.toml or VICTORY_DATA_DIR); -LogFile <path> writes it there instead. The log
#               holds the title's data, so it may not be inside this repository . With either, a
#               diagnostics build also writes the textures shown late to
#               <data_dir>\logs\textures-<date>-<time>Z.csv (VICTORY_TEXTURE_MISS=1000).
# -NoSaved      leave out what the F1 settings menu saved
#
# Saved settings: what the in-game F1 menu saved, <data_dir>\victory-settings.txt (one
# VICTORY_NAME=value a line; an empty value: unset), applies over this script's own settings but
# under what is given on the command line (-Dlss, -FrameGen, -FrameGenX, -Display, -RenderScale,
# -RayTracing, -More). F3 in the game shows and hides the stats panel.
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$RayTracing,
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [ValidateSet('2560x1440', '1920x1080', '1664x936', '1280x720', '3840x2160', 'monitor', 'console')]
    [string]$Display = '2560x1440',
    [ValidatePattern('^(title|0\.[5-9]\d*|1(\.0*)?)$')][string]$RenderScale = '1.0',
    [ValidateSet('series-x', 'series-s')][string]$Console = 'series-x',
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'off',
    [switch]$FrameGen,
    [ValidateRange(2, 7)][int]$FrameGenX = 2,
    [hashtable]$More = @{},
    [switch]$Log,
    [string]$LogFile = '',
    [switch]$NoSaved
)
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
# Paths victory takes from this window (kept below, never taken from the saved settings).
$paths = 'VICTORY_CONFIG', 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_STREAMLINE_DIR'
$modes = '3840x2160', '2560x1440', '1920x1080', '1664x936', '1280x720'
$dlssModes = 'dlaa', 'quality', 'balanced', 'performance'
$scalePattern = '^(title|0\.[5-9]\d*|1(\.0*)?)$'

# The data folder, as victory finds it (victory_core::Config): VICTORY_DATA_DIR, else victory.toml's
# data_dir (or that of the file VICTORY_CONFIG names), else %LOCALAPPDATA%\victory\data.
$data = $env:VICTORY_DATA_DIR
if (-not $data) {
    $toml = if ($env:VICTORY_CONFIG) { $env:VICTORY_CONFIG } else { 'victory.toml' }
    if (-not [System.IO.Path]::IsPathRooted($toml)) { $toml = Join-Path $root $toml }
    if (Test-Path $toml) {
        $line = Select-String -Path $toml -Pattern '^\s*data_dir\s*=\s*[''"](.+)[''"]' | Select-Object -First 1
        if ($line) { $data = $line.Matches[0].Groups[1].Value }
    }
}
if (-not $data -and $env:LOCALAPPDATA) { $data = Join-Path $env:LOCALAPPDATA 'victory\data' }
if ($data -and -not [System.IO.Path]::IsPathRooted($data)) { $data = Join-Path $root $data }

# What the F1 menu saved (crates\victory-gpu\src\host\menu.rs), unless -NoSaved.
$savedFile = if ($data) { Join-Path $data 'victory-settings.txt' } else { $null }
$saved = [ordered]@{}
if (-not $NoSaved -and $savedFile -and (Test-Path $savedFile)) {
    foreach ($line in Get-Content $savedFile) {
        if ($line -match '^\s*(VICTORY_[A-Z0-9_]+)\s*=(.*)$' -and $Matches[1] -notin $paths) {
            $saved[$Matches[1]] = $Matches[2].Trim()
        }
    }
}
$given = @($PSBoundParameters.Keys)
# The command line as given, for the top of the log (before the saved settings change any value).
function Format-Value($value) {
    if ($value -is [System.Collections.IDictionary]) {
        $pairs = foreach ($k in ($value.Keys | Sort-Object)) { "$k=$(Format-Value $value[$k])" }
        return '@{' + ($pairs -join '; ') + '}'
    }
    "'" + ("$value" -replace "'", "''") + "'"
}
$typed = foreach ($name in $PSBoundParameters.Keys) {
    $value = $PSBoundParameters[$name]
    if ($value -is [System.Management.Automation.SwitchParameter]) {
        if ($value.IsPresent) { "-$name" } else { "-${name}:`$false" }
    } else { "-$name $(Format-Value $value)" }
}
$commandLine = (@('scripts\play.ps1') + @($typed)) -join ' '
# What this script says before the title starts, shown at once and written to the log as well.
$notes = New-Object System.Collections.Generic.List[string]
function Write-Note([string]$text) {
    Write-Host $text
    $notes.Add($text)
}
$applied = New-Object System.Collections.Generic.List[string]
$overruled = New-Object System.Collections.Generic.List[string]
$fromSaved = @{}
# A saved line taken (or one the command line kept its own value over).
function Register-Saved([string]$name, [bool]$taken) {
    $text = if ($saved[$name] -eq '') { "$name=(unset)" } else { "$name=$($saved[$name])" }
    if ($taken) { $applied.Add($text) } else { $overruled.Add($name) }
}
function Skip-Saved([string]$name, [string]$why) {
    $applied.Remove("$name=$($saved[$name])") | Out-Null
    Write-Note "Saved $name=$($saved[$name]) left out: $why ($savedFile; -NoSaved: without saved settings)."
}

# The saved switches this script has options for set those options, unless they were given.
if ($saved.Contains('VICTORY_DLSS') -or $saved.Contains('VICTORY_DLSS_MODE')) {
    $names = @('VICTORY_DLSS', 'VICTORY_DLSS_MODE') | Where-Object { $saved.Contains($_) }
    if ('Dlss' -in $given) {
        $names | ForEach-Object { Register-Saved $_ $false }
    } else {
        $on = if ($saved.Contains('VICTORY_DLSS')) { $saved['VICTORY_DLSS'] -eq '1' } else { $Dlss -ne 'off' }
        $mode = if ($saved['VICTORY_DLSS_MODE']) { $saved['VICTORY_DLSS_MODE'] } elseif ($Dlss -ne 'off') { $Dlss } else { 'quality' }
        if ($on -and $mode -notin $dlssModes) {
            Skip-Saved 'VICTORY_DLSS_MODE' "not one of $($dlssModes -join ', ')"
        } else {
            $Dlss = if ($on) { $mode } else { 'off' }
            $fromSaved.Dlss = $true
            $names | ForEach-Object { Register-Saved $_ $true }
        }
    }
}
if ($saved.Contains('VICTORY_FRAMEGEN')) {
    if ('FrameGen' -in $given) { Register-Saved 'VICTORY_FRAMEGEN' $false } else {
        $FrameGen = $saved['VICTORY_FRAMEGEN'] -eq '1'
        $fromSaved.FrameGen = $true
        Register-Saved 'VICTORY_FRAMEGEN' $true
    }
}
# Frames shown per frame rendered; 0 (ready but off, switched on from the F1 menu) only from there.
$fgTimes = "$FrameGenX"
if ($saved.Contains('VICTORY_FRAMEGEN_X')) {
    $value = $saved['VICTORY_FRAMEGEN_X']
    if ('FrameGenX' -in $given) { Register-Saved 'VICTORY_FRAMEGEN_X' $false }
    elseif ($value -eq '') { Register-Saved 'VICTORY_FRAMEGEN_X' $true }
    elseif ($value -match '^[02-7]$') { $fgTimes = $value; Register-Saved 'VICTORY_FRAMEGEN_X' $true }
    else { Skip-Saved 'VICTORY_FRAMEGEN_X' 'not 0 or 2 to 7' }
}
if ($saved.Contains('VICTORY_OUTPUT')) {
    $value = $saved['VICTORY_OUTPUT']
    if ('Display' -in $given) { Register-Saved 'VICTORY_OUTPUT' $false }
    elseif ($value -eq '' -or $value -in $modes) {
        $Display = if ($value -eq '') { 'console' } else { $value }
        $fromSaved.Display = $true
        Register-Saved 'VICTORY_OUTPUT' $true
    } else { Skip-Saved 'VICTORY_OUTPUT' "not one of $($modes -join ', ')" }
}
if ($saved.Contains('VICTORY_RENDER_SCALE')) {
    $value = $saved['VICTORY_RENDER_SCALE']
    if ('RenderScale' -in $given) { Register-Saved 'VICTORY_RENDER_SCALE' $false }
    elseif ($value -eq '' -or $value -match $scalePattern) {
        $RenderScale = if ($value -eq '') { 'title' } else { $value }
        Register-Saved 'VICTORY_RENDER_SCALE' $true
    } else { Skip-Saved 'VICTORY_RENDER_SCALE' 'not 0.5 to 1.0' }
}

# What this script always set as a switch is the code's only way now (thin lists, the relay, card
# steps and the rest); what is left here are settings, which the F1 menu also changes.
$settings = @{
    VICTORY_AMBIENT = '0.8'; VICTORY_D3D12_DRED = 'light'
    # Title buffers from 64 KiB up get a copy in the card's memory (unset: sized from the budget).
    VICTORY_CARD_BUFFERS_MIN_KB = '64'
    # The light stand-in: the air scatters at most 1.5 times the light around (a change of the
    # picture, not of speed).
    VICTORY_AMBIENT_AIR = '1.5'
    # Static samplers are made in one order in every process, so the driver's cache finds the
    # pipelines that have them again in every run (they are never in our library): without it a
    # run after a driver update made some 630 of them after the world had started, a 17 s stall
    # (2026-12-02). `victory warm` is to be run with the same switch set.
    VICTORY_SAMPLER_ORDER = '1'
    # Console wave64 compute programs on this card's 32-lane waves: the branches that close or
    # leave their loops are taken by each host wave together, so cross-lane code behind a loop
    # sees the whole wave (the dark tiles of open water). A program that does not translate so
    # is translated as without it. In the shader cache's key: the first run with it (or without
    # it again) translates every shader anew, and `victory shaders` / `victory warm` are to be
    # run with the same value.
    VICTORY_LOOPS_WAVE = '1'
    # Says, for each shader translated (not those served from the cache), why a console wave64
    # program keeps 64 lanes and which form it took, the APPROXIMATE ones among them (in the log
    # with -Log). -More @{VICTORY_WAVE_WHY=''} leaves it out.
    VICTORY_WAVE_WHY = '1'
    # Above 85 % of the card's budget, idle host copies of textures the title fills are let go
    # even though descriptor slots still show them (at most 256 MiB a sweep, down to 75 %); those
    # slots show nothing until the title uses the texture again. -More @{VICTORY_SLOT_EVICT=''}
    # leaves it out.
    VICTORY_SLOT_EVICT = '1'
    # While the card is at the texture queue's line, the emptiest 64 MiB texture blocks are
    # emptied so they go back to the card whole: new textures are kept out of them, idle copies in
    # them are let go, and those slots show are made anew in another block (at most 32 MiB a
    # second). The textures of a play otherwise leave blocks part-full, and the card went past its
    # budget with them (run of 2026-12-02 21:11). -More @{VICTORY_BLOCK_DRAIN=''} leaves it out.
    VICTORY_BLOCK_DRAIN = '1'
    # New memory is waited for (made resident and mapped on the card) for texture blocks and
    # textures only; new buffers are made without the wait. The card's losses of 2026-11-25 lay in
    # texture blocks; the buffers' waits were most of them, two per host copy of a title buffer,
    # and 4.2 s of waits (on several threads) fell within a 5.5 s load hitch (run of 2026-12-03
    # 16:35). With this the run
    # of 2026-12-03 17:05 had 800 waits, 151 ms, and a load hitch of 3.7 s, and its card was not
    # lost. -More @{VICTORY_WAIT_RESIDENT=''} waits for buffers too.
    VICTORY_WAIT_RESIDENT = 'textures'
}
if ($RayTracing) { $settings.VICTORY_BVH_BUILDER = '1' }
# The title takes its output size from its own settings (3840x2160 in a Series X dump), not from
# the display mode it is told of: VICTORY_OUTPUT patches it to one of the sizes it has a mode for.
$output = $Display
if ($Display -eq 'monitor') {
    # In real pixels (unlike Windows.Forms, which a window without DPI awareness gets scaled).
    $screen = Get-CimInstance Win32_VideoController | Where-Object CurrentHorizontalResolution | Select-Object -First 1
    $size = if ($screen) { "$($screen.CurrentHorizontalResolution)x$($screen.CurrentVerticalResolution)" }
    $output = if ($size -in $modes) { $size } else { '2560x1440' }
    if ($size -notin $modes) { Write-Note "This screen ($size) is no size the title has a mode for: $output." }
}
if ($output -ne 'console') { $settings.VICTORY_OUTPUT = $output }
# Frame generation from the saved settings that cannot run is left out (with a line saying so);
# given on the command line, the start stops.
$fgSaved = $FrameGen -and $fromSaved.FrameGen
if ($FrameGen -and $Dlss -eq 'off') {
    if ($fgSaved) { Skip-Saved 'VICTORY_FRAMEGEN' 'frame generation needs DLSS'; $FrameGen = $false } else {
        $where = if ($fromSaved.Dlss) { " DLSS is off in the saved settings ($savedFile)." } else { '' }
        Write-Host "-FrameGen needs -Dlss (frame generation alone stops the title).$where"; exit 1
    }
}
if ($FrameGen -and $output -in 'console', '3840x2160') {
    # The frame without the interface is the scene plane, which a 3840x2160 output does not have.
    if ($fgSaved) { Skip-Saved 'VICTORY_FRAMEGEN' 'it needs an output smaller than 3840x2160'; $FrameGen = $false } else {
        $where = if ($fromSaved.Display) { " The output size is from the saved settings ($savedFile)." } else { '' }
        Write-Host "-FrameGen needs an output smaller than 3840x2160 (the interface on a plane of its own).$where"; exit 1
    }
}
if ($Dlss -ne 'off') {
    # DLSS sets the scene's size; the render scale below is left out then (said in the log), and
    # applies only if DLSS is not available (NVIDIA's files missing, another card).
    $settings.VICTORY_DLSS = '1'; $settings.VICTORY_DLSS_MODE = $Dlss
    if ($FrameGen) { $settings.VICTORY_FRAMEGEN = '1'; $settings.VICTORY_FRAMEGEN_X = $fgTimes }
}
if ($RenderScale -ne 'title') { $settings.VICTORY_RENDER_SCALE = $RenderScale }
# A run whose log is kept is one that is looked at afterwards: a diagnostics build then also writes
# the file of the textures shown late or not at all, beside the log (lines for waits of a second
# and more). -More @{VICTORY_TEXTURE_MISS=''} leaves it out, another number there sets the wait.
if ($Log -or $LogFile) { $settings.VICTORY_TEXTURE_MISS = '1000' }
$shown = if ($output -eq 'console') { 'the title''s own (3840x2160)' } else { $output }
$scale = if ($Dlss -ne 'off') {
    $fg = if (-not $FrameGen) { '' } elseif ($fgTimes -eq '0') { ', frame generation ready (off)' } elseif ($fgTimes -eq '7') { ', frame generation dynamic' } else { ", frame generation ${fgTimes}x" }
    "DLSS $Dlss$fg"
} elseif ($RenderScale -eq 'title') { 'its own 2/3' } else { $RenderScale }
Write-Note "Output size: $shown; render scale: $scale"
# The other saved switches, over this script's own; an empty value removes one.
$options = 'VICTORY_DLSS', 'VICTORY_DLSS_MODE', 'VICTORY_FRAMEGEN', 'VICTORY_FRAMEGEN_X', 'VICTORY_OUTPUT', 'VICTORY_RENDER_SCALE'
# What the F1 menu saved of switches that are none since 2026-12-02 (nothing reads them).
$gone = 'VICTORY_RELAY', 'VICTORY_CARD_STEPS', 'VICTORY_INDIRECT_BATCH', 'VICTORY_WC_NO_BACK', 'VICTORY_TEXTURE_NO_WAIT'
foreach ($k in $saved.Keys) {
    if ($k -in $options) { continue }
    if ($k -in $gone) { Skip-Saved $k 'no switch any more'; continue }
    if ($k -in $More.Keys -or ($k -eq 'VICTORY_BVH_BUILDER' -and 'RayTracing' -in $given)) { Register-Saved $k $false; continue }
    if ($saved[$k] -eq '') { $settings.Remove($k) } else { $settings[$k] = $saved[$k] }
    Register-Saved $k $true
}
if ($saved.Count) {
    $kept = if ($overruled.Count) { "; the command line's kept over $($overruled -join ', ')" } else { '' }
    Write-Note "Saved settings (F1 menu, $savedFile): $($applied -join ', ')$kept. -NoSaved: without them."
}
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$victory = Join-Path $PSScriptRoot "..\target\$Build\victory.exe"
if (-not (Test-Path $victory)) { Write-Host "No $victory. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
# (Other settings left over in this window go; where your files are stays.)
$inherited = @(Get-ChildItem Env:VICTORY_* | Where-Object { $_.Name -notin $paths })
foreach ($entry in $inherited) { Remove-Item "Env:$($entry.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
$discarded = $inherited | Where-Object {
    $_.Name -notin $More.Keys -and -not $_.Value.Equals([Environment]::GetEnvironmentVariable($_.Name))
} | Sort-Object Name
if ($discarded) {
    Write-Note "Discarded inherited values for $($discarded.Name -join ', '). Use -More to pass them explicitly."
}
$Exe = (Resolve-Path $Exe).Path

if ($Log -and -not $LogFile) {
    if (-not $data) { Write-Host "No data_dir in victory.toml or VICTORY_DATA_DIR: give -LogFile <path>."; exit 1 }
    $LogFile = Join-Path $data "logs\play-$(Get-Date -Format 'yyyyMMdd-HHmmss').log"
}
$writer = $null
if ($LogFile) {
    $LogFile = [System.IO.Path]::GetFullPath($LogFile)
    if ($LogFile.StartsWith($root.TrimEnd('\') + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        Write-Host "The log holds the title's data: write it outside this repository, not $LogFile."
        exit 1
    }
    New-Item -ItemType Directory -Force (Split-Path $LogFile) | Out-Null
    # UTF-8 without colour codes, flushed line by line so that a crash keeps all of it.
    $writer = New-Object System.IO.StreamWriter($LogFile, $false, (New-Object System.Text.UTF8Encoding($false)))
    $writer.AutoFlush = $true
    Write-Host "Log: $LogFile"
    # What this run was started with: the command line, what the script said, every switch it set
    # and the path switches kept from this window.
    $writer.WriteLine("Command: $commandLine")
    foreach ($note in $notes) { $writer.WriteLine($note) }
    $set = $settings.Keys | Sort-Object | ForEach-Object { "$_=$($settings[$_])" }
    $writer.WriteLine("Switches: $($set -join ' ')")
    $fromWindow = $paths | Where-Object { [Environment]::GetEnvironmentVariable($_) } |
        ForEach-Object { "$_=$([Environment]::GetEnvironmentVariable($_))" }
    if ($fromWindow) { $writer.WriteLine("Paths from this window: $($fromWindow -join ' ')") }
    $writer.WriteLine("Running: $victory run $Exe --execute --console $Console")
}

Push-Location $root   # victory.toml is looked for here
try {
    if ($writer) {
        # The log comes on the error stream: each line as text, so that PowerShell does not show
        # it as errors (red, NativeCommandError).
        $ErrorActionPreference = 'Continue'
        & $victory run $Exe --execute --console $Console 2>&1 | ForEach-Object {
            $text = "$_"
            $writer.WriteLine(($text -replace "$([char]27)\[[0-9;]*m", ''))
            $text
        }
    } else {
        & $victory run $Exe --execute --console $Console
    }
    # What `victory run` returned: a title that failed is a failed start for whoever called this.
    $code = $LASTEXITCODE
} finally {
    if ($writer) { $writer.Dispose() }
    Pop-Location
}
exit $code
