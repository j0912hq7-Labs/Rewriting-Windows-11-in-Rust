@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "SV08_DIR=%~dp0"
echo S2C 29716.1001  /  SV08  /  x64 zh-CN
echo.
echo Keep the three .iso.001 to .iso.003 files next to this tool.
echo Allow at least 5 GB of free space on NTFS or exFAT.
echo This tool only joins and checks the ISO. It does not install Windows.
echo.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -Command ^
    "$ErrorActionPreference = 'Stop';" ^
    "$root = $env:SV08_DIR;" ^
    "$prefix = 'S2C-29716.1001-SV08-x64-zh-CN.iso.';" ^
    "$parts = @('001', '002', '003');" ^
    "$sizes = @(1677721600, 1677721600, 1577900032);" ^
    "$hashes = @(" ^
    "    'bbfd4c128f2fc98867739bf3c52789f20389e3b2d3bfc1f69605c027bbdfdb37'," ^
    "    '969f442c1f181125a5e997c78fe01773ef776285ff7e387ae306fad94fe5c9f0'," ^
    "    '00107b31fcc518f622fbc0786ed39d73cdb5e13f11f471740ec8981bb7e7ee5e'" ^
    ");" ^
    "$expected = '8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07';" ^
    "$iso = [IO.Path]::Combine($root, 'S2C_29716.1001_x64_zh-CN.iso');" ^
    "$sources = @(); $partial = $null; $output = $null; $result = 1;" ^
    "function Get-SV08Digest([IO.Stream] $stream) {" ^
    "    $sha = [Security.Cryptography.SHA256]::Create();" ^
    "    try { $stream.Position = 0; return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant() }" ^
    "    finally { $sha.Dispose() }" ^
    "};" ^
    "try {" ^
    "    if ([IO.File]::Exists($iso) -or [IO.Directory]::Exists($iso)) { throw ('Destination already exists. Nothing was replaced. ' + $iso) };" ^
    "    for ($i = 0; $i -lt 3; $i++) {" ^
    "        $file = $prefix + $parts[$i]; $path = [IO.Path]::Combine($root, $file);" ^
    "        if (-not [IO.File]::Exists($path)) { throw ('Missing part. ' + $file) };" ^
    "        if ([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint) { throw ('Use regular local files. ' + $file) };" ^
    "        $inputFile = [IO.File]::Open($path, 'Open', 'Read', 'Read'); $sources += $inputFile;" ^
    "        if ($inputFile.Length -ne $sizes[$i]) { throw ('Wrong file length. Download this part again. ' + $file) }" ^
    "    };" ^
    "    for ($i = 0; $i -lt 3; $i++) {" ^
    "        Write-Host ('Checking SHA-256 of part ' + $parts[$i] + ' ...');" ^
    "        if ((Get-SV08Digest $sources[$i]) -ne $hashes[$i]) { throw ('SHA-256 mismatch. Download this part again. ' + $prefix + $parts[$i]) }" ^
    "    };" ^
    "    Write-Host 'All three parts match. Joining the ISO ...';" ^
    "    $staging = $iso + '.joining-' + [Guid]::NewGuid().ToString('N');" ^
    "    $output = [IO.File]::Open($staging, 'CreateNew', 'ReadWrite', 'None'); $partial = $staging;" ^
    "    foreach ($part in $sources) { $part.Position = 0; $part.CopyTo($output, 4194304) };" ^
    "    $output.Flush($true);" ^
    "    Write-Host 'Verifying the complete ISO ...';" ^
    "    if ($output.Length -ne 4933343232L -or (Get-SV08Digest $output) -ne $expected) { throw 'ISO verification failed.' };" ^
    "    $output.Dispose(); $output = $null;" ^
    "    [IO.File]::Move($partial, $iso); $partial = $null;" ^
    "    Write-Host ('Verified ISO   ' + $iso);" ^
    "    Write-Host ('SHA-256        ' + $expected);" ^
    "    Write-Host 'Use as a virtual DVD in an isolated, offline UEFI VM with a blank virtual disk.';" ^
    "    $result = 0" ^
    "} catch {" ^
    "    Write-Host ('ERROR  ' + $_.Exception.Message) -ForegroundColor Red" ^
    "} finally {" ^
    "    if ($null -ne $output) { $output.Dispose() };" ^
    "    foreach ($part in $sources) { $part.Dispose() };" ^
    "    if ($partial) { Write-Host ('Incomplete file. Do not use it. ' + $partial) }" ^
    "}; exit $result"
set "SV08_STATUS=%ERRORLEVEL%"
echo.
if not defined SV08_NO_PAUSE pause
exit /b %SV08_STATUS%
