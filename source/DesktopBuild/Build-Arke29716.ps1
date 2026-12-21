#requires -Version 5.1
# S2C 29716.1001 menu08. Default is a read-only source check. No installation.
[CmdletBinding()]
param(
    [ValidateSet('Check','Tools','Metadata','Build','Test')][string]$Mode='Check',
    [string]$ArkeRoot=(Join-Path (Split-Path -Parent $PSScriptRoot) 'Arke'),
    [string]$RustBin, [string]$MinGWBin, [string]$CargoHome, [string]$WorkParent
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
function Resolve-ArkeDirectory([string]$Name,[string]$Value) {
    if (!$Value) { throw "Specify -$Name" }
    $item=Get-Item -LiteralPath $Value -Force
    if (!$item.PSIsContainer -or $item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Invalid $Name" }
    $item.FullName
}
function Get-ArkeDigest([string]$File) { (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLowerInvariant() }
function Test-ArkeDigest([string]$File,[string]$Pin) {
    if ((Get-ArkeDigest $File) -cne $Pin) { throw "SHA-256 mismatch: $File" }
}
$root=Resolve-ArkeDirectory ArkeRoot $ArkeRoot
$workspace=Join-Path $root 'workspace-explorer'
$lock=Join-Path $workspace 'Cargo.lock'
$tree='f1b6b174ac12ffbbf69d0030ffc80037c0174b2005f6229bfb08e51b89211fab'
$paths=[Collections.Generic.SortedDictionary[string,string]]::new([StringComparer]::Ordinal)
$inputs=@(Get-Item -LiteralPath (Join-Path $root 'build_arke.py'))
foreach ($part in 'workspace-explorer','shared') {
    $folder=Resolve-ArkeDirectory $part (Join-Path $root $part)
    $inputs+=@(Get-ChildItem -LiteralPath $folder -Force -File -Recurse)
}
foreach ($file in $inputs) {
    $key=$file.FullName.Substring($root.Length+1).Replace('\','/')
    if ($key -cnotmatch '^[a-zA-Z0-9._/-]+$' -or $file.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Unexpected file: $key" }
    $paths.Add($key,(Get-ArkeDigest $file.FullName))
}
$entries=foreach ($key in $paths.Keys) { '"'+$key+'":"'+$paths[$key]+'"' }
$hasher=[Security.Cryptography.SHA256]::Create()
try { $actual=[BitConverter]::ToString($hasher.ComputeHash([Text.Encoding]::ASCII.GetBytes('{'+($entries -join ',')+'}'))).Replace('-','').ToLowerInvariant() }
finally { $hasher.Dispose() }
if ($paths.Count -ne 1572 -or $actual -cne $tree) { throw "Expected original menu08 tree. Got $($paths.Count) files, $actual" }
Test-ArkeDigest $lock '38a4dad006658245c1db66db5a49dbb3298d4912e1bb3de1b83a7bf2b6de4da9'
$pattern='(?m)^name = "([a-zA-Z0-9._-]+)"\r?\nversion = "([a-zA-Z0-9._+-]+)"\r?\nsource = "registry\+https://github.com/rust-lang/crates.io-index"\r?\nchecksum = "([0-9a-f]{64})"'
$deps=[regex]::Matches([IO.File]::ReadAllText($lock),$pattern)
if ($deps.Count -ne 756) { throw 'Lockfile layout mismatch' }
Write-Output "Verified 1572 source files and 756 registry checksums. $actual"
if ($Mode -eq 'Check') { return }

$rust=Resolve-ArkeDirectory RustBin $RustBin
$gnu=Resolve-ArkeDirectory MinGWBin $MinGWBin
$cache=Resolve-ArkeDirectory CargoHome $CargoHome
$lld=Join-Path (Split-Path -Parent $rust) 'lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe'
$imm=Join-Path (Split-Path -Parent $gnu) 'x86_64-w64-mingw32\lib\libimm32.a'
$immPin='0a332b0abc3d95f40689d339435c50a5c2a2a381dce141887b1860432c020de8'
Test-ArkeDigest "$rust\cargo.exe" '659c0875b8f79566558f96c72da6043ae635bf54e8d0e3f026b10eb3aa4e2693'
Test-ArkeDigest "$rust\rustc.exe" '367c3e35a480e00fb9110b175995a2aa4a23693ae71d268bf740debb5eefbab8'
Test-ArkeDigest "$rust\rustdoc.exe" '04e4aaa324c0552353133fafbce5edb5ab8e6550189d77d8db18123cb9ee6c01'
Test-ArkeDigest "$gnu\dlltool.exe" '757f050a9ff58bb64d485c9f0117c01dcdd988c23b185bfe4318876757eb105c'
Test-ArkeDigest $lld '8e516893ce45348e1038b25612593d3c2c8b83a6cdedbd14edcd4c2912e2b138'
Test-ArkeDigest $imm $immPin
$repo='index.crates.io-1949cf8c6b5b557f'
$index="registry\index\$repo"
$files=@{}
$files["$index\config.json"]='5b943a2c6f7eb743f7308aba07bdbb47d9ae44aafecd832d7f15df186afbafb3'
$crates=0
foreach ($dep in $deps) {
    $name=$dep.Groups[1].Value
    $package="registry\cache\$repo\$name-$($dep.Groups[2].Value).crate"
    if ([IO.File]::Exists("$cache\$package")) { $files[$package]=$dep.Groups[3].Value; $crates++ }
    $low=$name.ToLowerInvariant()
    $prefix=if ($low.Length -lt 3) { [string]$low.Length } elseif ($low.Length -eq 3) { '3\'+$low[0] } else { $low.Substring(0,2)+'\'+$low.Substring(2,2) }
    $sparse="$index\.cache\$prefix\$low"
    if (!$files.ContainsKey($sparse) -and [IO.File]::Exists("$cache\$sparse")) { $files[$sparse]=Get-ArkeDigest "$cache\$sparse" }
}
foreach ($rel in $files.Keys) { Test-ArkeDigest "$cache\$rel" $files[$rel] }
if (!$crates) { throw 'No locked crates in the specified sparse Cargo cache' }
Write-Output "Verified pinned tools and $crates cached crates. Registry inputs: $($files.Count). Metadata checks dependency closure."
if ($Mode -eq 'Tools') { return }

$parent=Resolve-ArkeDirectory WorkParent $WorkParent
foreach ($inputDir in $root,$cache,$gnu,$rust) {
    if (($parent+'\').StartsWith($inputDir+'\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Choose a work directory outside inputs' }
}
$work=Join-Path $parent ('arke29716-'+[guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $work
Write-Output "Private build directory: $work"
function Copy-ArkeInput([string]$Source,[string]$Destination,[string]$Pin) {
    $null=[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Destination))
    [IO.File]::Copy($Source,$Destination,$false)
    Test-ArkeDigest $Destination $Pin
}
foreach ($rel in $paths.Keys) { Copy-ArkeInput "$root\$rel" "$work\src\$rel" $paths[$rel] }
foreach ($rel in $files.Keys) { Copy-ArkeInput "$cache\$rel" "$work\home\$rel" $files[$rel] }
Copy-ArkeInput $imm "$work\imm\libimm32.a" $immPin
foreach ($part in 'profile\local','profile\roam','tmp','target') { $null=[IO.Directory]::CreateDirectory("$work\$part") }
$flags=@('-C','linker-flavor=ld.lld','-C','link-self-contained=yes',"-Lnative=$work\imm") -join [char]31
$child=@{
    ARKE_COMMIT='f1b6b174ac12'; ARKE_CHANNEL='stable'; ARKE_RELEASES_REPO=''; S2C_WINDOWS_BUILD='29716'
    CARGO_HOME="$work\home"; CARGO_TARGET_DIR="$work\target"; CARGO_NET_OFFLINE='true'; CARGO_BUILD_JOBS='6'
    CARGO_CACHE_AUTO_CLEAN_FREQUENCY='never'; CARGO_INCREMENTAL='0'; CARGO_ENCODED_RUSTFLAGS=$flags
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$lld; RUSTC="$rust\rustc.exe"; RUSTDOC="$rust\rustdoc.exe"
    TMP="$work\tmp"; TEMP="$work\tmp"; TMPDIR="$work\tmp"; USERPROFILE="$work\profile"; HOME="$work\profile"
    APPDATA="$work\profile\roam"; LOCALAPPDATA="$work\profile\local"; PATH="$rust;$gnu;$env:SystemRoot\System32;$env:SystemRoot"
}
function Invoke-ArkeCargo([string]$Arguments,[bool]$Metadata=$false) {
    $si=[Diagnostics.ProcessStartInfo]::new("$rust\cargo.exe",$Arguments)
    $si.WorkingDirectory="$work\src\workspace-explorer"
    $si.UseShellExecute=$false
    $si.CreateNoWindow=$true
    $si.RedirectStandardOutput=$Metadata
    $si.EnvironmentVariables.Clear()
    foreach ($name in 'SYSTEMDRIVE','WINDIR','SYSTEMROOT','PATHEXT','COMSPEC','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE','PROGRAMFILES','PROGRAMFILES(X86)','COMMONPROGRAMFILES','OS') {
        $v=[Environment]::GetEnvironmentVariable($name)
        if ($v) { $si.EnvironmentVariables[$name]=$v }
    }
    foreach ($name in $child.Keys) { $si.EnvironmentVariables[$name]=$child[$name] }
    Write-Output "cargo $Arguments"
    $proc=[Diagnostics.Process]::Start($si)
    try {
        if ($Metadata) { $result=$proc.StandardOutput.ReadToEnd() }
        $proc.WaitForExit()
        if ($proc.ExitCode -ne 0) { throw "Cargo exit code $($proc.ExitCode)" }
        if ($Metadata) { Write-Output "Metadata packages: $([regex]::Matches($result,'"manifest_path"\s*:').Count)" }
    } finally { $proc.Dispose() }
}
Invoke-ArkeCargo 'metadata --format-version 1 --filter-platform x86_64-pc-windows-gnu --locked --offline' $true
if ($Mode -eq 'Metadata') { return }
if ($Mode -eq 'Test') {
    Invoke-ArkeCargo 'test --release -p arke-app --lib --locked --offline -- --test-threads=1 s2c_shell::'
    return
}
Invoke-ArkeCargo 'build --release -p arke-app --bin arke --locked --offline'
$output="$work\target\release\arke.exe"
if ([Diagnostics.FileVersionInfo]::GetVersionInfo($output).FileVersion -ne '10.0.29716.1001') { throw 'Version mismatch' }
Write-Output "Build output: $output"
Get-FileHash -LiteralPath $output -Algorithm SHA256
