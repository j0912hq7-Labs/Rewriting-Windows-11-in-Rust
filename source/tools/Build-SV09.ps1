<#
Builds the programs of S2C 29716.1001 SV09 from this source. PowerShell 7.
  .\tools\Build-SV09.ps1 -Program Arke            explorer.exe and rex-ext-host.exe
  .\tools\Build-SV09.ps1 -Program Argus           Taskmgr.exe
  .\tools\Build-SV09.ps1 -Program Forwarders      the two 32-bit programs in SysWOW64
  add -Check to resolve the dependencies only, -Offline to use the Cargo cache only
Nothing is installed. The results go to -Out (default: a new folder in TEMP).
#>
param(
    [Parameter(Mandatory)][ValidateSet('Arke', 'Argus', 'Forwarders', 'ExtHost')][string]$Program,
    [string]$Out = (Join-Path ([IO.Path]::GetTempPath()) ('s2c-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))),
    [int]$Jobs = 4,
    [switch]$Check,
    [switch]$Offline
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$arke = Join-Path $root 'Arke\workspace-explorer'
$argus = Join-Path $root 'Argus\argus-26100'
$gnu = 'x86_64-pc-windows-gnu'; $msvc32 = 'i686-pc-windows-msvc'

$rustc = if ($env:RUSTC) { $env:RUSTC } else { 'rustc' }
$sysroot = (& $rustc --print sysroot).Trim()
$lld = Join-Path $sysroot "lib\rustlib\$gnu\bin\rust-lld.exe"
if (-not (Test-Path -LiteralPath $lld)) { throw "rust-lld.exe is missing. Use the Rust 1.100.0 $gnu toolchain." }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
if (-not $Check) { New-Item -ItemType Directory -Force $Out | Out-Null }

$env:S2C_WINDOWS_BUILD = '29716'
$env:ARKE_CHANNEL = 'stable'
$env:ARKE_COMMIT = 'c0ea349c36c3'
$env:ARKE_RELEASES_REPO = $null
$env:ARGUS_LOCALE = 'en-US'
$env:ARGUS_BUILD_METADATA = 'r5.sv09'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = "$Jobs"
$env:CARGO_TARGET_DIR = $Out
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $lld
$env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_LINKER = $lld

function Invoke-Cargo([string]$Folder, [string[]]$Rest) {
    $all = @($Rest) + '--locked'
    if ($Offline) { $all += '--offline' }
    Push-Location $Folder
    try { & cargo @all; if ($LASTEXITCODE) { throw "cargo ended with $LASTEXITCODE" } } finally { Pop-Location }
}
# The folders of the build computer do not go into the programs.
function Get-Remap([string]$Source, [string]$Name) {
    $pairs = @("$cargoHome=cargo-home", "$Out=target", "$(Split-Path -Parent $sysroot)=toolchain", "$Source=$Name")
    "target.$gnu.rustflags=[" + (($pairs | ForEach-Object { "'--remap-path-prefix=$_'" }) -join ',') + ']'
}

if ($Check) {
    foreach ($folder in $arke, $argus) {
        $env:CARGO_TARGET_DIR = $null
        Invoke-Cargo $folder @('metadata', '--format-version', '1', '--filter-platform', $gnu) | Out-Null
        "Dependencies resolved: $folder"
    }
    return
}
switch ($Program) {
    { $_ -in 'Arke', 'ExtHost' } {
        $map = Get-Remap (Join-Path $root 'Arke') 'arke'
        if ($_ -eq 'Arke') { Invoke-Cargo $arke @('build', '--release', '--config', $map, '-p', 'arke-app', '--bin', 'arke') }
        Invoke-Cargo $arke @('build', '--release', '--config', $map, '-p', 'rex-ext-host', '--bin', 'rex-ext-host')
    }
    'Argus' {
        $map = Get-Remap (Join-Path $root 'Argus') 'argus'
        Invoke-Cargo $argus @('build', '--release', '--config', $map, '-p', 'argus', '--bin', 'argus')
    }
    'Forwarders' {
        $env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUSTFLAGS = '-C linker-flavor=lld-link -C link-arg=/DEBUG:NONE'
        Invoke-Cargo $argus @('build', '--release', '-p', 's2c-taskmgr32', '--bin', 'Taskmgr32', '--target', $msvc32)
        $env:CARGO_PROFILE_RELEASE_PANIC = 'abort'
        $env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUSTFLAGS = '-C linker-flavor=lld-link -C panic=abort -C opt-level=z -C link-arg=/DEBUG:NONE'
        Invoke-Cargo $arke @('build', '--release', '-p', 's2c-explorer32', '--bin', 'explorer32', '--target', $msvc32)
    }
}
"Built in $Out"
Get-ChildItem -LiteralPath $Out -Recurse -Filter *.exe | Where-Object { $_.Directory.Name -eq 'release' } |
    ForEach-Object { '{0}  {1}  {2:N0} bytes' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name, $_.Length }
