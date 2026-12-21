@echo off
setlocal EnableExtensions DisableDelayedExpansion
echo S2C SV08  /  Offline diagnostics
echo Run inside the affected test VM only. Do not sign in or go online in the VM.
echo Collects build info, recent event IDs and local component error counts.
echo No upload. Review the log before sharing it. GitHub attachments are public.
"%SystemRoot%\System32\choice.exe" /C YN /N /M "Create a local report on this desktop? [Y/N] "
if errorlevel 2 exit /b 0
if not errorlevel 1 exit /b 1
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -Command ^
  "$ErrorActionPreference = 'Stop';" ^
  "$now = [DateTime]::UtcNow;" ^
  "$dest = [Environment]::GetFolderPath('DesktopDirectory');" ^
  "if (!$dest -or ![IO.Directory]::Exists($dest)) { $dest = [IO.Path]::GetTempPath() };" ^
  "$name = 'S2C-Logs-' + $now.ToString('yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0,6);" ^
  "$base = [IO.Path]::Combine($dest,$name);" ^
  "$rows = [Collections.Generic.List[string]]::new();" ^
  "$rows.Add('S2C / SV08 diagnostics v1   UTC ' + $now.ToString('u'));" ^
  "try {" ^
  "  $os = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion';" ^
  "  $rows.Add(('Build={0}.{1}  OS64={2}  PS={3}' -f [int]$os.CurrentBuildNumber,[int]$os.UBR,[Environment]::Is64BitOperatingSystem,$PSVersionTable.PSVersion))" ^
  "} catch { $rows.Add('Build unavailable') };" ^
  "$rows.Add('Windows events - last 24 hours, latest 50 per channel. Level 1=critical 2=error 3=warning');" ^
  "$rows.Add('UTC | Level | Event ID | Provider group | Related app | Exception');" ^
  "$providers = @('Application Error','Application Hang','Windows Error Reporting','.NET Runtime','Microsoft-Windows-Kernel-Power','Microsoft-Windows-WHEA-Logger','Microsoft-Windows-Servicing','Microsoft-Windows-WER-SystemErrorReporting','Service Control Manager','Microsoft-Windows-WindowsUpdateClient','Microsoft-Windows-Setup','Microsoft-Windows-Kernel-PnP','disk','Ntfs','Display','EventLog','VSS');" ^
  "$apps = @('arke.exe','argus.exe','taskmgr.exe','explorer.exe','s2c-featctl.exe','setup.exe','dwm.exe','ctfmon.exe');" ^
  "foreach ($channel in 'System','Application','Setup') {" ^
  "  $rows.Add('[' + $channel + ']');" ^
  "  try {" ^
  "    $events = @(Get-WinEvent -FilterHashtable @{LogName=$channel;Level=1,2,3;StartTime=$now.AddDays(-1).ToLocalTime()} -MaxEvents 50 -ErrorAction Stop);" ^
  "    if (!$events.Count) { $rows.Add('No matching events') };" ^
  "    foreach ($ev in $events) {" ^
  "      $provider = 'Other';" ^
  "      foreach ($key in $providers) { if ($key -eq $ev.ProviderName) { $provider=$key; break } };" ^
  "      $app='-';" ^
  "      $code='-';" ^
  "      if ($provider -in 'Application Error','Application Hang') {" ^
  "        try {" ^
  "          $props=$ev.Properties;" ^
  "          foreach ($key in $apps) { if ($key -eq $props[0].Value) { $app=$key; break } };" ^
  "          if ($ev.Id -eq 1000 -and [string]$props[6].Value -match '^(?:0x)?([a-f0-9]{8})\z') { $code='0x' + $Matches[1] }" ^
  "        } catch {}" ^
  "      };" ^
  "      $rows.Add(('{0} | {1} | {2} | {3} | {4} | {5}' -f $ev.TimeCreated.ToUniversalTime().ToString('u'),[int]$ev.Level,[int]$ev.Id,$provider,$app,$code))" ^
  "    }" ^
  "  } catch {" ^
  "    if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') { $rows.Add('No matching events') } else { $rows.Add('Channel unavailable or incomplete') }" ^
  "  }" ^
  "};" ^
  "$rows.Add('[Component logs - keyword counts in up to 500 recent lines per file, any date]');" ^
  "$logs = [ordered]@{Arke='Arke\arke.log';Argus='dev.argus.taskmanager\logs\diagnostics\argus.log';Taskmgr='dev.argus.taskmanager\logs\diagnostics\taskmgr.log'};" ^
  "foreach ($key in $logs.Keys) {" ^
  "  try {" ^
  "    $file=[IO.Path]::Combine($env:LOCALAPPDATA,$logs[$key]);" ^
  "    $check = $file;" ^
  "    while ($check) {" ^
  "      if ([IO.File]::GetAttributes($check) -band [IO.FileAttributes]::ReparsePoint) { throw 'Link' };" ^
  "      $check=[IO.Path]::GetDirectoryName($check)" ^
  "    };" ^
  "    if ((Get-Item -LiteralPath $file -Force).Length -gt 32MB) { throw 'Too large' };" ^
  "    $sample = @(Get-Content -LiteralPath $file -Encoding UTF8 -Tail 500 -ErrorAction Stop);" ^
  "    $rows.Add(('{0} lines={1} warn={2} error={3} panic={4}' -f $key,$sample.Count,($sample -match '\bwarn(ing)?\b').Count,($sample -match '\berror\b').Count,($sample -match '\bpanic(ked)?\b').Count))" ^
  "  } catch { $rows.Add($key + ' unavailable') }" ^
  "};" ^
  "$bytes=[Text.Encoding]::UTF8.GetBytes(($rows -join [Environment]::NewLine) + [Environment]::NewLine);" ^
  "$out=[IO.File]::Open($base+'.log','CreateNew','Write','None');" ^
  "try { $out.Write($bytes,0,$bytes.Length) } finally { $out.Dispose() };" ^
  "Write-Host ('Review this file first: ' + $base + '.log');" ^
  "try {" ^
  "  Add-Type -AssemblyName System.IO.Compression;" ^
  "  $memory=[IO.MemoryStream]::new();" ^
  "  $archive=[IO.Compression.ZipArchive]::new($memory,'Create',$true);" ^
  "  try {" ^
  "    $stream=$archive.CreateEntry('report.log').Open();" ^
  "    try { $stream.Write($bytes,0,$bytes.Length) } finally { $stream.Dispose() }" ^
  "  } finally { $archive.Dispose() };" ^
  "  $zip=[IO.File]::Open($base+'.zip','CreateNew','Write','None');" ^
  "  try { $memory.WriteTo($zip) } finally { $zip.Dispose(); $memory.Dispose() };" ^
  "  Write-Host ('Optional attachment: ' + $base + '.zip')" ^
  "} catch { Write-Host 'ZIP failed. Use the reviewed .log only.' };"
if errorlevel 1 (
  echo Unable to finish. Report the error code and steps manually.
  pause
  exit /b 1
)
echo Only share a reviewed file from a trusted device. No files were uploaded.
echo https://github.com/j0912hq7-a11y/Rewriting-Windows-11-in-Rust/issues/new/choose
pause
exit /b 0
