# Package a Nuclear Sunset fork release in the shape the launcher's updater installs
# (crates/nvf-launcher/src/fork.rs, update.rs): NVForever-<tag>-x86_64-pc-windows-msvc.zip
# with one top folder of the same name, and SHA256SUMS.txt beside it.
#
#   tools\nuclear-sunset\package.ps1 -Tag ns-2026.11.27 -EngineTarget <dir> -RootTarget <dir> -Out <dir>
#
# The tag's date must equal fork::BUILD (the launcher compares the two). Builds nothing:
# build nvforever + nvf-viewer (engine), fnvtool, nvforever-launcher and forever-sunset-helper
# (root) in release first.
# Packs no game data: our programs, the schemas, lang, the licences and the docs.
#
#   Forever Sunset.exe       the launcher, the one program a player starts
#   Read me first.txt
#   Game\                    the game, its viewer and tool, schemas, lang
#   Docs\                    guides and licences
#   nvforever-launcher.exe   both only start the real ones: launchers up to 2026.12.13 update only
#   nvforever.exe            to an archive with these names. A new install drops them at its first
#                            start (crates/nvf-launcher/src/update.rs, helpers and settle_layout)
param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$EngineTarget,
    [Parameter(Mandatory)][string]$RootTarget,
    [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = 'Stop'
$Src = (Resolve-Path "$PSScriptRoot\..\..").Path
$build = (Select-String -Path "$Src\crates\nvf-launcher\src\fork.rs" -Pattern 'pub const BUILD: &str = "([^"]+)"').Matches[0].Groups[1].Value
if ($Tag -ne "ns-$build") { throw "tag $Tag does not match fork::BUILD $build (raise BUILD first)" }

$name = "NVForever-$Tag-x86_64-pc-windows-msvc"
$dist = Join-Path $Out $name
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Force "$dist\Game", "$dist\Docs" | Out-Null
$programs = [ordered]@{
    "$RootTarget\release\nvforever-launcher.exe"    = @('Forever Sunset.exe')
    "$RootTarget\release\forever-sunset-helper.exe" = @('nvforever-launcher.exe', 'nvforever.exe')
    "$EngineTarget\release\nvforever.exe"           = @('Game\nvforever.exe')
    "$EngineTarget\release\nvf-viewer.exe"          = @('Game\nvf-viewer.exe')
    "$RootTarget\release\fnvtool.exe"               = @('Game\fnvtool.exe')
}
foreach ($from in $programs.Keys) {
    if (-not (Test-Path -LiteralPath $from)) { throw "missing $from" }
    foreach ($to in $programs[$from]) { Copy-Item -LiteralPath $from "$dist\$to" }
}
# The launcher takes a file of this size or more for a real program, not a helper (HELPER_MAX).
if ((Get-Item "$dist\nvforever.exe").Length -ge 4MB) { throw 'forever-sunset-helper.exe is 4 MB or more' }
Copy-Item -Recurse "$Src\schemas" "$dist\Game\schemas"
Copy-Item -Recurse "$Src\lang" "$dist\Game\lang"
Copy-Item "$Src\tools\nuclear-sunset\Read me first.txt" $dist
foreach ($f in 'README.md', 'LICENSE', 'LEGAL.md', 'NUCLEAR-SUNSET.md', 'tools\release\README-release.md') {
    Copy-Item "$Src\$f" "$dist\Docs"
}
New-Item -ItemType Directory -Force "$dist\Docs\nuclear-sunset" | Out-Null
Copy-Item "$Src\docs\nuclear-sunset\*.md" "$dist\Docs\nuclear-sunset"
# The licence list asks cargo; the owner's PC keeps a portable toolchain off PATH.
$tools = 'D:\ai stuff\tools'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path "$tools\rust\cargo\bin\cargo.exe")) {
    $env:CARGO_HOME = "$tools\rust\cargo"; $env:RUSTUP_HOME = "$tools\rust\rustup"; $env:PATH = "$tools\rust\cargo\bin;$env:PATH"
}
$py = if (Test-Path "$tools\python\python.exe") { "$tools\python\python.exe" } else { 'python' }
$ErrorActionPreference = 'Continue'
& $py "$Src\tools\release\third_party_licenses.py" --target x86_64-pc-windows-msvc --out "$dist\Docs\THIRD-PARTY-LICENSES.txt" 2>&1 | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'third_party_licenses.py failed' }
$ErrorActionPreference = 'Stop'

$zip = Join-Path $Out "$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
# Windows' own bsdtar: `/` between parts (Windows PowerShell's Compress-Archive writes `\`).
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $Out $name
if ($LASTEXITCODE -ne 0) { throw 'tar failed' }
$hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
"$hash  $name.zip" | Set-Content -Encoding ascii (Join-Path $Out 'SHA256SUMS.txt')
"packed $zip"
"sha256 $hash"
