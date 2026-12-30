<#
Starts Liberty-Factions with a fresh test character: no story, no locked gates, docked at a base.
Choose "New Game" in the main menu.

The test characters live in their own profile (target\test-profile), so your real saves are not touched.

  .\new-character.ps1
  .\new-character.ps1 -Money 50000 -Base Li01_02_Base
  .\new-character.ps1 -Rep 'fc_j_grp=0.9', 'li_p_grp=-0.7'
  .\new-character.ps1 -Cargo fc_j_gun01_mark02
#>
param(
    [int]$Money = 2000,
    # Any base nickname. Li01_01_Base is Planet Manhattan.
    [string]$Base = 'Li01_01_Base',
    # Standings that differ from the usual start, each as faction=value from -1 to 1.
    [string[]]$Rep = @(),
    # Equipment or commodities in the hold, one of each.
    [string[]]$Cargo = @(),
    # The Freelancer DATA folder, or the folder that holds it.
    [string]$Data = $env:LIBERTY_DATA,
    [string]$Settings = 'Factions.enabled=true;Factions.panel=true',
    # Only writes the character.
    [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'
$latin = [Text.Encoding]::GetEncoding(28591)

if ($Base -notmatch '^([A-Za-z]{2}\d{2})_\d{2}_Base$') { throw "'$Base' is not a base nickname such as Li01_01_Base." }
$system = $Matches[1]
$standings = @{}
foreach ($entry in ($Rep -split ',')) {
    if ($entry -notmatch '^\s*(\w+)\s*=\s*(-?(?:0?\.\d+|[01](?:\.\d+)?))\s*$') { throw "'$entry' is not a standing such as fc_j_grp=0.9." }
    $standings[$Matches[1].ToLower()] = $Matches[2]
}

$items = @($Cargo -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
foreach ($item in $items) { if ($item -notmatch '^\w+$') { throw "'$item' is not an item such as fc_j_gun01_mark02." } }

# Like the game, look for DATA in this folder and the ones above it when none is given.
$folders = @()
if ($Data) { $folders = $Data, (Join-Path $Data 'DATA') } else {
    for ($folder = $PSScriptRoot; $folder; $folder = Split-Path $folder) { $folders += Join-Path $folder 'DATA' }
}
$Data = $folders | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'initialworld.ini') } | Select-Object -First 1
if (-not $Data) { throw 'Freelancer''s DATA folder was not found. Pass its path with -Data.' }
$world = Join-Path $Data 'initialworld.ini'

# The game's own starting character, without its story.
$template = Join-Path $PSScriptRoot 'Rust/liberty-host/newplayer.fl'
$section = ''
$used = @{}
$lines = foreach ($line in ($latin.GetString([IO.File]::ReadAllBytes($template)) -split '\r?\n')) {
    if ($line -match '^\s*\[(\w+)\]') { $section = $Matches[1] }
    if ($section -eq 'StoryInfo') { continue }
    switch -Regex ($line) {
        '^\s*(;|$)' { break }
        '^\s*(locked_gate|pos|rotate|log)\s*=' { break }
        '^\s*money\s*=' { "money = $Money"; break }
        '^\s*cargo\s*=' { $line; foreach ($item in $items) { "cargo = $item, 1" }; $items = @(); break }
        '^\s*system\s*=' { "system = $system"; "base = $Base"; "last_base = $Base"; break }
        '^\s*house\s*=\s*[^,]+,\s*(\w+)' {
            $faction = $Matches[1].ToLower()
            if ($standings.ContainsKey($faction)) {
                $used[$faction] = $true
                "house = $($standings[$faction]), $faction"
            } else { $line }
            break
        }
        default { $line }
    }
}
$unknown = @($standings.Keys | Where-Object { -not $used.ContainsKey($_) })
if ($unknown) { throw "Unknown faction: $($unknown -join ', '). They look like fc_j_grp or li_p_grp." }

# 42 is the state after the last story mission, so none ever starts and the level follows net worth.
$lines += '', '[StoryInfo]', 'ship_bought = true', 'Mission = No_Mission', 'MissionNum = 42', 'delta_worth = -1', ''
$text = ($lines -join "`r`n") + "`r`n" + $latin.GetString([IO.File]::ReadAllBytes($world))

$testProfile = Join-Path $PSScriptRoot 'target/test-profile'
$saves = Join-Path $testProfile 'Accts/SinglePlayer'
[void][IO.Directory]::CreateDirectory($saves)
[IO.File]::WriteAllBytes((Join-Path $saves 'Restart.fl'), $latin.GetBytes($text))

# The first time, bring your controls and options along.
$usual = [IO.Path]::Combine([Environment]::GetFolderPath('MyDocuments'), 'My Games', 'Freelancer')
foreach ($name in 'PerfOptions.ini', 'UserKeyMap.ini') {
    $from = Join-Path $usual $name
    $to = Join-Path $testProfile $name
    if ((Test-Path -LiteralPath $from) -and -not (Test-Path -LiteralPath $to)) { Copy-Item -LiteralPath $from -Destination $to }
}
Write-Host "Game data: $Data"
Write-Host "New character ready at $Base with $Money credits. Choose New Game in the main menu."
if ($NoLaunch) { return }

$before = $env:LIBERTY_DATA, $env:LIBERTY_USER_DATA, $env:LIBERTY_SETTINGS
Push-Location $PSScriptRoot
try {
    $env:LIBERTY_DATA = $Data
    $env:LIBERTY_USER_DATA = $testProfile
    $env:LIBERTY_SETTINGS = $Settings
    cargo run --release --bin Lancer -- --no-movies
} finally {
    Pop-Location
    $env:LIBERTY_DATA, $env:LIBERTY_USER_DATA, $env:LIBERTY_SETTINGS = $before
}
