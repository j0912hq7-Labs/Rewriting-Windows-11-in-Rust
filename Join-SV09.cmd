@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "SV09_DIR=%~dp0"
echo S2C 29716.1001  /  SV09  /  x64 zh-CN
echo.
echo Keep the three .iso.001 to .iso.003 files next to this tool.
echo Allow at least 5 GB of free space on NTFS or exFAT.
echo This tool only joins and checks the ISO. It does not install Windows.
echo.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -Command ^
    "$ErrorActionPreference = 'Stop';" ^
    "$root = $env:SV09_DIR;" ^
    "$prefix = 'S2C-29716.1001-SV09-x64-zh-CN.iso.';" ^
    "$parts = @('001', '002', '003');" ^
    "$sizes = @(1677721600, 1677721600, 1583679488);" ^
    "$hashes = @(" ^
    "    'd55de3c2a32c554cafa399d32c6cabd97738264cf496299fbc5b9a5608dc40f8'," ^
    "    '81558bd0837d57d5cc96bc570aaf799577a55dc58d4f927407bb95c0a209cef1'," ^
    "    'b25bc00ef47df170f55b8bb333baebed4f15a710cf71608e1a8d191697e9e859'" ^
    ");" ^
    "$expected = '05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3';" ^
    "$iso = [IO.Path]::Combine($root, 'S2C_29716.1001_x64_zh-CN_SV09.iso');" ^
    "$sources = @(); $partial = $null; $output = $null; $result = 1;" ^
    "function Get-SV09Digest([IO.Stream] $stream) {" ^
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
    "        if ((Get-SV09Digest $sources[$i]) -ne $hashes[$i]) { throw ('SHA-256 mismatch. Download this part again. ' + $prefix + $parts[$i]) }" ^
    "    };" ^
    "    Write-Host 'All three parts match. Joining the ISO ...';" ^
    "    $staging = $iso + '.joining-' + [Guid]::NewGuid().ToString('N');" ^
    "    $output = [IO.File]::Open($staging, 'CreateNew', 'ReadWrite', 'None'); $partial = $staging;" ^
    "    foreach ($part in $sources) { $part.Position = 0; $part.CopyTo($output, 4194304) };" ^
    "    $output.Flush($true);" ^
    "    Write-Host 'Verifying the complete ISO ...';" ^
    "    if ($output.Length -ne 4939122688L -or (Get-SV09Digest $output) -ne $expected) { throw 'ISO verification failed.' };" ^
    "    $output.Dispose(); $output = $null;" ^
    "    [IO.File]::Move($partial, $iso); $partial = $null;" ^
    "    Write-Host ('Verified ISO   ' + $iso);" ^
    "    Write-Host ('SHA-256        ' + $expected);" ^
    "    Write-Host 'Back up first. You choose the disk in Setup. Before going online, set a password and turn on the firewall and UAC.';" ^
    "    $result = 0" ^
    "} catch {" ^
    "    Write-Host ('ERROR  ' + $_.Exception.Message) -ForegroundColor Red" ^
    "} finally {" ^
    "    if ($null -ne $output) { $output.Dispose() };" ^
    "    foreach ($part in $sources) { $part.Dispose() };" ^
    "    if ($partial) { Write-Host ('Incomplete file. Do not use it. ' + $partial) }" ^
    "}; exit $result"
set "SV09_STATUS=%ERRORLEVEL%"
echo.
if not defined SV09_NO_PAUSE pause
exit /b %SV09_STATUS%
