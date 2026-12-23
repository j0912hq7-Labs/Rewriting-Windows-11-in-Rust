@echo off
setlocal EnableExtensions DisableDelayedExpansion
title SV09 - WSL + WLAN + Windows flyout logs
set "SV09_FILE=%~f0"
set "SV09_WORKER="
set "SV09_MODE=normal"
if /i "%~1"=="--admin" set "SV09_MODE=admin"
if /i "%~1"=="--quiet" set "SV09_MODE=quiet"
if /i "%~1"=="--test" set "SV09_MODE=test"
set "SV09_PS=%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"
if exist "%SystemRoot%\Sysnative\WindowsPowerShell\v1.0\powershell.exe" set "SV09_PS=%SystemRoot%\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
if not exist "%SV09_PS%" (
  echo Windows PowerShell 5.1 is missing. No log was created.
  pause
  exit /b 2
)
pushd "%SystemRoot%\System32"
"%SV09_PS%" -NoLogo -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop';try{$s=[IO.File]::ReadAllText($env:SV09_FILE,[Text.Encoding]::UTF8);$i=$s.IndexOf(([string][char]10+'#SV09-POWERSHELL'),[StringComparison]::Ordinal);if($i -lt 0){throw 'Damaged collector'}; . ([scriptblock]::Create($s.Substring($i+1)))}catch{[Console]::Error.WriteLine($_.Exception.Message+'  '+$_.ScriptStackTrace);exit 1}"
set "SV09_RESULT=%errorlevel%"
popd
if "%SV09_RESULT%"=="42" exit /b 0
if "%SV09_MODE%"=="quiet" exit /b %SV09_RESULT%
if "%SV09_MODE%"=="test" exit /b %SV09_RESULT%
echo.
pause
exit /b %SV09_RESULT%
#SV09-POWERSHELL
# SV09 29716 / 2026-12-23. Windows PowerShell 5.1. All collection stays local.
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$mode=$env:SV09_MODE
$self=[IO.Path]::GetFullPath($env:SV09_FILE)
$quiet=$mode -in @('quiet','test')
$test=$mode -eq 'test'
$admin=([Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$utf=[Text.UTF8Encoding]::new($false)
$nl=[Environment]::NewLine
$began=[DateTimeOffset]::Now
if(!$admin -and $mode -eq 'normal' -and !$env:SV09_WORKER){
    Write-Host '请允许管理员权限，以读取 CBS 和系统事件。'
    try {
        Start-Process -FilePath $self -ArgumentList '--admin' -Verb RunAs -ErrorAction Stop
        exit 42
    } catch {Write-Host '未获得管理员权限，将尽量采集，并记录跳过的项目。' -ForegroundColor Yellow}
}
$sys=[Environment]::SystemDirectory
$win=[Environment]::GetFolderPath('Windows')
$here=[IO.Path]::GetDirectoryName($self)
$stamp=Get-Date -Format 'yyyyMMdd_HHmmss'
$id=[Guid]::NewGuid().ToString('N')

function Sha-File([string]$file){
    $alg=[Security.Cryptography.SHA256]::Create()
    $st=[IO.File]::OpenRead($file)
    try{return [BitConverter]::ToString($alg.ComputeHash($st)).Replace('-','')}finally{$st.Dispose();$alg.Dispose()}
}
function Close-StatusFile {
    if(!$journal -or ![IO.File]::Exists($journal)){return}
    try{
        $fi=[IO.FileInfo]::new($journal)
        if($fi.Name -ceq ('SV09_UI_'+$id+'.txt') -and $fi.DirectoryName -eq [IO.Path]::GetTempPath().TrimEnd('\') -and !($fi.Attributes -band 1024)){
            Remove-Item -LiteralPath $journal -ErrorAction Stop
        }
    }catch{}
}
function Display([string]$msg) {
    Write-Host $msg
    if($worker){
        try{[IO.File]::AppendAllText($journal,$msg+$nl,$utf)}catch{}
    }
}
function Stop-Requested {
    if($mode -eq 'quiet'){return $true}
    if($stopSignal -and $stopSignal.WaitOne(0)){return $true}
    if($worker){
        try{return (!$owner -or $owner.HasExited)}catch{return $true}
    }
    return $false
}
function Run-Console {
    $eventObj=[Threading.EventWaitHandle]::new($false,[Threading.EventResetMode]::ManualReset,$eventName)
    $process=$null
    try{
        Write-Host 'SV09 诊断   启动后持续记录，按 Q 或回车停止并打包。' -ForegroundColor Cyan
        Write-Host '先等到“正在记录”再操作。请勿关机或重启，日志仅保存在本地。'
        Write-Host '日志可能包含用户路径、设备和网络名称，请勿公开上传。'
        if(!$admin){Write-Host '权限不足，系统维护日志可能不完整。' -ForegroundColor Yellow}
        $me=[Diagnostics.Process]::GetCurrentProcess()
        $bootCmd='$ErrorActionPreference=''Stop'';$f=$env:SV09_FILE;$bytes=[IO.File]::ReadAllBytes($f);$sha=[Security.Cryptography.SHA256]::Create();if([BitConverter]::ToString($sha.ComputeHash($bytes)).Replace(''-'','''') -ne $env:SV09_HASH){exit 8};$s=[Text.Encoding]::UTF8.GetString($bytes);$i=$s.IndexOf(([string][char]10+''#SV09-POWERSHELL''),[StringComparison]::Ordinal);if($i -lt 0){exit 9};. ([scriptblock]::Create($s.Substring($i+1)))'
        $si=[Diagnostics.ProcessStartInfo]::new()
        $si.FileName=Join-Path $PSHOME 'powershell.exe'
        $si.WorkingDirectory=$sys
        $si.UseShellExecute=$false
        $si.CreateNoWindow=$true
        $si.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
        $si.EnvironmentVariables['SV09_PARENT']=[string]$PID
        $si.EnvironmentVariables['SV09_START']=[string]$me.StartTime.ToUniversalTime().Ticks
        $si.EnvironmentVariables['SV09_WORKER']=$id
        $si.EnvironmentVariables['SV09_HASH']=Sha-File $self
        $si.Arguments='-NoLogo -NoProfile -NonInteractive -Command "'+$bootCmd+'"'
        $process=[Diagnostics.Process]::Start($si)
        $printed=0;$signalSent=$false;$ready=$null;$waitTimer=[Diagnostics.Stopwatch]::StartNew()
        $canRead=$true
        do{
            $done=$process.WaitForExit(180)
            if([IO.File]::Exists($journal)){
                try{
                    $messages=[IO.File]::ReadAllLines($journal,$utf)
                    while($printed -lt $messages.Count){
                        $msg=$messages[$printed];$printed++
                        if($msg.StartsWith('正在记录')){
                            $ready=[Diagnostics.Stopwatch]::StartNew()
                            Write-Host $msg -ForegroundColor Green
                        }elseif($msg.StartsWith('ZIP  ')){Write-Host $msg -ForegroundColor Green}
                        else{Write-Host $msg}
                    }
                }catch{}
            }
            if(!$done -and !$signalSent){
                $shouldStop=$false
                if($test -and $ready -and $ready.Elapsed.TotalSeconds -ge 4){$shouldStop=$true}
                if($test -and $waitTimer.Elapsed.TotalSeconds -gt 60){$shouldStop=$true}
                if($canRead -and !$test){
                    try{
                        if([Console]::KeyAvailable){
                            $key=[Console]::ReadKey($true)
                            $shouldStop=$key.Key -in @([ConsoleKey]::Q,[ConsoleKey]::Enter)
                        }
                    }catch{$canRead=$false;Write-Host '此窗口不能读按键。关闭此窗口即可停止采样并自动打包。'}
                }
                if($shouldStop){[void]$eventObj.Set();$signalSent=$true;Write-Host '停止指令已收到。正在保存，请等待 ZIP 校验完成。' -ForegroundColor Cyan}
            }
        }while(!$done)
        if($process.ExitCode -ne 0){Write-Host ('采集进程返回 '+$process.ExitCode+'，请查看上方提示。') -ForegroundColor Red}
        return [int]$process.ExitCode
    }finally{
        [void]$eventObj.Set();$eventObj.Dispose()
        if($process){$process.Dispose()}
        Close-StatusFile
    }
}
$worker=$env:SV09_WORKER -match '^[a-f0-9]{32}$'
if($worker){$id=$env:SV09_WORKER}
$eventName='Local\SV09_Stop_'+$id
$journal=[IO.Path]::Combine([IO.Path]::GetTempPath(),'SV09_UI_'+$id+'.txt')
$stopSignal=$null
$owner=$null
if(!$worker -and $mode -ne 'quiet'){exit (Run-Console)}
if($worker){
    try {
        $owner=[Diagnostics.Process]::GetProcessById([int]$env:SV09_PARENT)
        if($owner.StartTime.ToUniversalTime().Ticks -ne [long]$env:SV09_START){throw 'Invalid parent'}
        $stopSignal=[Threading.EventWaitHandle]::OpenExisting($eventName)
    }catch{exit 4}
}

$tag='SV09_Log_'+$stamp+'_'+$id.Substring(0,6)
if($test){$tag='TEST_'+$tag}
$trace=[Collections.Generic.List[string]]::new()
$problems=[Collections.Generic.List[string]]::new()
$catalog=[Collections.Generic.List[object]]::new()
$names=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$zip=$null
$back=$null
$stage=$null
$partial=$null
$final=$null
$work=[IO.Path]::Combine([IO.Path]::GetTempPath(),'SV09_'+$id)
$made=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
function Note([string]$msg) {
    $trace.Add(('[{0:HH:mm:ss.fff}] {1}' -f [datetime]::Now,$msg))
}
function Warn([string]$msg) {
    $problems.Add($msg)
    Note ('WARNING '+$msg)
}
function Step([string]$msg){
    Display $msg
    Note $msg
}
function Local-Temp([string]$leaf){
    if($leaf -notmatch '^[a-zA-Z0-9][a-zA-Z0-9_.-]+$'){throw 'Invalid scratch filename'}
    $tmp=[IO.Path]::Combine($work,$leaf)
    [void]$made.Add($tmp)
    return $tmp
}
function Clean-Temp {
    if(!$stage -or $stage.FullName -cne $work -or $stage.Name -cne ('SV09_'+$id)){return}
    try {
        $stage.Refresh()
        if(!$stage.Exists -or ($stage.Attributes -band 1024)){return}
        foreach($f in $stage.GetFiles()){
            if($made.Contains($f.FullName) -and $f.DirectoryName -ceq $work -and !($f.Attributes -band 1024)){
                Remove-Item -LiteralPath $f.FullName -ErrorAction Stop
            }
        }
        if($stage.GetFileSystemInfos().Count -eq 0){$stage.Delete($false)}
    } catch { Write-Host ('临时文件未全部清除  '+$work) -ForegroundColor Yellow }
}
function Begin-Output {
    Add-Type -AssemblyName System.IO.Compression
    if([IO.Directory]::Exists($work)){throw 'Temporary name collision'}
    $script:stage=[IO.Directory]::CreateDirectory($work)
    if($stage.Attributes -band 1024){throw 'Unexpected scratch link'}
    $dirs=@($here,[Environment]::GetFolderPath('DesktopDirectory'),$env:LOCALAPPDATA,[IO.Path]::GetTempPath())
    foreach($dir in $dirs) {
        if(!$dir -or $dir.StartsWith('\\') -or ![IO.Directory]::Exists($dir)){continue}
        try {
            $dir=[IO.Path]::GetFullPath($dir)
            $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($dir))
            if($drive.DriveType -eq [IO.DriveType]::Network){continue}
            if($drive.AvailableFreeSpace -lt 256MB){Note ('Low free space on '+$drive.Name);continue}
            $script:final=[IO.Path]::Combine($dir,$tag+'.zip')
            $script:partial=$final+'.partial'
            $script:back=[IO.FileStream]::new($partial,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
            break
        } catch {Note ('Output fallback  '+$_.Exception.Message)}
    }
    if(!$back){throw ('没有可写的输出位置，请把 CMD 放在有足够空间的本地文件夹。 '+($trace -join ' | '))}
    $script:zip=[IO.Compression.ZipArchive]::new($back,[IO.Compression.ZipArchiveMode]::Create,$true,$utf)
}
function Add-Stream([string]$name,[IO.Stream]$stream,[long]$length,[string]$when=''){
    if($name -match '(^/|:|\\|(^|/)\.\.(/|$))' -or !$names.Add($name)){throw "Invalid or duplicate ZIP entry $name"}
    $level=[IO.Compression.CompressionLevel]::Fastest
    if($name -match '\.(cab|zip|gz)$'){$level=[IO.Compression.CompressionLevel]::NoCompression}
    $entry=$zip.CreateEntry($name,$level)
    $dest=$entry.Open()
    $sha=[Security.Cryptography.SHA256]::Create()
    $buffer=New-Object byte[] 131072
    $left=$length
    try {
        while($left -gt 0){
            $n=$stream.Read($buffer,0,[int][math]::Min([long]$buffer.Length,[long]$left))
            if(!$n){throw "File changed or became unreadable $name"}
            $dest.Write($buffer,0,$n)
            [void]$sha.TransformBlock($buffer,0,$n,$buffer,0)
            $left-=$n
        }
        [void]$sha.TransformFinalBlock($buffer,0,0)
        $hex=[BitConverter]::ToString($sha.Hash).Replace('-','')
    } finally {$dest.Dispose();$sha.Dispose()}
    $catalog.Add([pscustomobject]@{File=$name;Bytes=$length;SHA256=$hex;SourceLastWrite=$when})
}
function Add-Text([string]$name,[string]$text) {
    $mem=[IO.MemoryStream]::new($utf.GetBytes($text))
    try {Add-Stream $name $mem $mem.Length} finally {$mem.Dispose()}
}
function Add-Source([string]$path,[string]$name,[bool]$required=$false){
    if(![IO.File]::Exists($path)){
        if($required){Warn ("缺失或无权读取  "+$name)}else{Note ("Not present  "+$name)}
        return
    }
    $file=$null
    try{
        $info=[IO.FileInfo]::new($path)
        if($info.Attributes -band 1024){Warn ('Skip link '+$name);return}
        $file=[IO.FileStream]::new($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
        $want=$file.Length
        $ts=$info.LastWriteTimeUtc.ToString('o')
        Add-Stream $name $file $want $ts
        if($file.Length -ne $want){Note "Live file grew during snapshot $name, saved $want bytes"}
    }catch{Warn ('Read '+$name+'  '+$_.Exception.Message)}
    finally{if($file){$file.Dispose()}}
}
function Add-Tree([string]$dir,[string]$prefix,[bool]$required=$false,[int]$depth=0){
    if(![IO.Directory]::Exists($dir)){
        if($required){Warn ('目录缺失或不可访问  '+$prefix)}else{Note ('Directory absent  '+$prefix)}
        return
    }
    try {
        $root=[IO.DirectoryInfo]::new($dir)
        if(($root.Attributes -band 1024) -or $depth -gt 12){Warn ('Not traversed '+$prefix);return}
        $before=$catalog.Count
        foreach($f in $root.GetFiles()){Add-Source $f.FullName ($prefix+'/'+$f.Name) $true}
        foreach($sub in $root.GetDirectories()){Add-Tree $sub.FullName ($prefix+'/'+$sub.Name) $false ($depth+1)}
        Note ("Directory $prefix  "+($catalog.Count-$before)+' entries')
    }catch{Warn ('Directory '+$prefix+'  '+$_.Exception.Message)}
}
function Probe([string]$name,[scriptblock]$body) {
    try {
        $v=(& $body | Out-String -Width 4096)
        if([string]::IsNullOrWhiteSpace($v)){$v='[No matching records]'}
    } catch {
        $v='[Unavailable] '+$_.Exception.Message
        Warn ($name+'  '+$v)
    }
    Add-Text $name $v
}

function Decode-Output([byte[]]$b,[int]$cp){
    if(!$b -or !$b.Length){return ''}
    if($b.Length -ge 2 -and (($b[0] -eq 255 -and $b[1] -eq 254) -or ($b.Length -gt 6 -and !$b[1] -and !$b[3] -and !$b[5]))){return [Text.Encoding]::Unicode.GetString($b).TrimStart([char]65279)}
    $strict=[Text.UTF8Encoding]::new($false,$true)
    try{return $strict.GetString($b).TrimStart([char]65279)}catch{}
    if($cp -eq 65001){$cp=[Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage}
    $native=[Text.Encoding]::GetEncoding($cp)
    $ans=[Text.StringBuilder]::new()
    $first=0
    while($first -lt $b.Length){
        $last=[Array]::IndexOf($b,[byte]10,$first)
        if($last -lt 0){$last=$b.Length-1}
        $num=$last+1-$first
        try{$part=$strict.GetString($b,$first,$num)}catch{$part=$native.GetString($b,$first,$num)}
        [void]$ans.Append($part)
        $first=$last+1
    }
    return $ans.ToString()
}

function Tool([string]$name,[string]$program,[string]$arguments,[int]$seconds=60,[int]$codepage=0){
    $exe=Join-Path $sys $program
    if(![IO.File]::Exists($exe)){Warn ('Tool missing '+$program);Add-Text $name ('Not present  '+$program);return}
    $proc=[Diagnostics.Process]::new()
    $stdout=[IO.MemoryStream]::new();$stderr=[IO.MemoryStream]::new()
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $out='';$err='';$status='not started'
    try {
        $si=$proc.StartInfo
        $si.FileName=$exe;$si.Arguments=$arguments;$si.WorkingDirectory=$sys
        $si.CreateNoWindow=$true;$si.UseShellExecute=$false
        $si.RedirectStandardOutput=$true;$si.RedirectStandardError=$true;$si.RedirectStandardInput=$true
        if(!$codepage){$codepage=[Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage}
        $si.StandardOutputEncoding=[Text.Encoding]::GetEncoding($codepage)
        $si.StandardErrorEncoding=$si.StandardOutputEncoding
        [void]$proc.Start()
        $proc.StandardInput.Close()
        $a=$proc.StandardOutput.BaseStream.CopyToAsync($stdout);$b=$proc.StandardError.BaseStream.CopyToAsync($stderr)
        if(!$proc.WaitForExit(1000*$seconds)){
            $status='timeout'
            Warn ("Timeout $name after $seconds s")
            try{$proc.Kill();[void]$proc.WaitForExit(3000)}catch{}
        }else{
            $status='exit '+$proc.ExitCode
            if($proc.ExitCode -ne 0){Warn ($name+'  '+$status)}
        }
        if($a.Wait(3000)){$out=Decode-Output $stdout.ToArray() $codepage}
        if($b.Wait(3000)){$err=Decode-Output $stderr.ToArray() $codepage}
    }catch{$err=$_.Exception.Message;Warn ($name+'  '+$err)}
    finally{$proc.Dispose();$stdout.Dispose();$stderr.Dispose()}
    if($name -ceq '03_WSL/DISM/Features.txt'){$script:featureList=$out}
    Note ("$name  $status  "+$timer.ElapsedMilliseconds+' ms')
    Add-Text $name (@(($program+' '+$arguments),$status,$out,$err) -join $nl)
}
function Dism-Read([string]$label,[string]$options) {
    if(!$admin){Note ('Needs administrator  '+$label);return}
    $dlog=Local-Temp 'collector-dism.log'
    [void](Local-Temp 'collector-dism.log.bak')
    $argv='/Online /English /NoRestart /LogLevel:2 /LogPath:"'+$dlog+'" '+$options
    Tool ('03_WSL/DISM/'+$label+'.txt') 'dism.exe' $argv 120
}
function Read-Registry {
    $items=[ordered]@{
        'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'='ProductName,EditionID,CompositionEditionID,CurrentBuild,UBR,DisplayVersion,BuildLabEx,InstallationType'
        'HKLM:\SYSTEM\CurrentControlSet\Control\ProductOptions'='ProductType,ProductSuite'
        'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'='Shell'
        'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Winlogon'='Shell'
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Servicing'='UseWindowsUpdate,RepairContentServerSource,LocalSourcePath'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'='DoNotConnectToWindowsUpdateInternetLocations,DisableWindowsUpdateAccess,SetDisableUXWUAccess,SetPolicyDrivenUpdateSourceForOtherUpdates,SetPolicyDrivenUpdateSourceForQualityUpdates,WUServer'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'='NoAutoUpdate,UseWUServer,AUOptions,UseUpdateClassPolicySource'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Windows Subsystem for Linux'='AllowWSL,AllowInboxWSL,AllowWSL1,AllowWSL2'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\LocationAndSensors'='DisableLocation,DisableWindowsLocationProvider,DisableSensors'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy'='LetAppsAccessLocation'
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location'='Value'
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location'='Value'
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged'='Value'
        'HKLM:\SYSTEM\CurrentControlSet\Services\lfsvc\Service\Configuration'='Status'
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer'='SettingsPageVisibility,HideSCANetwork,HideSCAVolume,DisableControlCenter'
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer'='SettingsPageVisibility,HideSCANetwork,HideSCAVolume,DisableControlCenter'
        'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Explorer'='DisableControlCenter,DisableNotificationCenter'
        'HKCU:\SOFTWARE\Policies\Microsoft\Windows\Explorer'='DisableControlCenter,DisableNotificationCenter'
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Lxss'='DefaultVersion,NatGatewayIpAddress'
    }
    foreach($key in $items.Keys) {
        '['+$key+']'
        if(!(Test-Path -LiteralPath $key)){'(key absent)';continue}
        $k=Get-Item -LiteralPath $key
        foreach($n in $items[$key].Split(',')){
            $value=$k.GetValue($n,$null)
            if($null -eq $value){continue}
            if($n -in @('WUServer','LocalSourcePath','NatGatewayIpAddress')){$value='[configured]'}
            $n+' = '+($value -join ', ')
        }
    }
    '[Pending status]'
    foreach($part in @('Component Based Servicing\RebootPending','Component Based Servicing\PackagesPending','Component Based Servicing\SessionsPending','WindowsUpdate\Auto Update\RebootRequired')){
        $part+' = '+(Test-Path -LiteralPath ('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\'+$part))
    }
    'PendingFileRenameOperations = '+[bool]((Get-Item -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager').GetValue('PendingFileRenameOperations',$null))
}
function Snapshot-Services {
    $services='TrustedInstaller,wuauserv,BITS,DoSvc,UsoSvc,WaaSMedicSvc,AppXSvc,ClipSVC,InstallService,CryptSvc,EventLog,Winmgmt,StateRepository,AppReadiness,WslService,LxssManager,vmcompute,vmms,HvHost,hns,SharedAccess,iphlpsvc,vmickvpexchange,vmswitch,WinNat,NetSetupSvc,WlanSvc,Wcmsvc,WwanSvc,NlaSvc,netprofm,Netman,nsi,Dhcp,RmSvc,lfsvc,SensrSvc,DeviceAssociationService,ShellHWDetection,NetworkUXBroker,CDPSvc,bthserv,BthAvctpSvc,BTAGService,Audiosrv,AudioEndpointBuilder,MMCSS,AudioSrv,DevicesFlowUserSvc,DeviceInstall,PlugPlay'
    $keys=@(Get-Service -ErrorAction SilentlyContinue)
    $lookup=@{}
    foreach($svc in $keys){$lookup[$svc.Name]=[string]$svc.Status}
    $ids=@($services.Split(','))+@($lookup.Keys|Where-Object{$_ -match '^(LxssManagerUser|BluetoothUserService|DevicesFlowUserSvc|DevicePickerUserSvc|BcastDVRUserService|CDPUserSvc|Netwtw|WlanSvc|WlanAutoConfig|BTHUSB|BthA2dp)'})
    foreach($n in ($ids|Sort-Object -Unique)){
        $path='HKLM:\SYSTEM\CurrentControlSet\Services\'+$n
        $v=Get-ItemProperty -LiteralPath $path -ErrorAction SilentlyContinue
        [pscustomobject]@{Name=$n;State=$lookup[$n];Registered=[bool]$v;Start=$v.Start;Delayed=$v.DelayedAutoStart;Depends=($v.DependOnService -join ',')}
    }
}
function Snapshot-Packages {
    $dir=Join-Path $win 'servicing\Packages'
    $pattern='Subsystem[-.](for[-.])?Linux|Lxss|Win32[-.]WSL|[-.]WSL[-.]|VirtualMachinePlatform|HypervisorPlatform|Hyper-V-(Hypervisor|Compute|Host|Common|Services)|Containers-DisposableClientVM|Client-Features-Package|Server-Features-Package|WLAN-Service|WirelessNetworking|Wireless-Networking'
    $pkgroot='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages'
    $files=@(Get-ChildItem -LiteralPath $dir -Filter '*.mum' -File|Where-Object {$_.BaseName -match $pattern})
    $reg=@(Get-ChildItem -LiteralPath $pkgroot -ErrorAction SilentlyContinue|Where-Object {$_.PSChildName -match $pattern}|ForEach-Object {$_.PSChildName})
    $both=@($reg)+@($files|ForEach-Object{$_.BaseName})
    $rows=foreach($n in ($both|Sort-Object -Unique)){
        $p=Join-Path $dir ($n+'.mum')
        $present=[IO.File]::Exists($p)
        if($present){Add-Source $p ('03_WSL/Packages/'+$n+'.mum')}
        $r=Get-ItemProperty -LiteralPath ($pkgroot+'\'+$n) -ErrorAction SilentlyContinue
        [pscustomobject]@{Package=$n;Registry=[bool]$r;State=$r.CurrentState;Visibility=$r.Visibility;Mum=$present;Cat=[IO.File]::Exists(($p -replace '\.mum$','.cat'))}
    }
    $rows | ConvertTo-Csv -NoTypeInformation
}
function Snapshot-Wsl {
    Probe '03_WSL/01_Registry.txt' {Read-Registry}
    Probe '03_WSL/02_Services-before.csv' {Snapshot-Services | ConvertTo-Csv -NoTypeInformation}
    Probe '03_WSL/03_Platform.txt' {
        'Local time '+[DateTimeOffset]::Now.ToString('o')
        'PowerShell '+$PSVersionTable.PSVersion
        '64-bit process '+[Environment]::Is64BitProcess
        'OS volume free bytes '+[IO.DriveInfo]::new([IO.Path]::GetPathRoot($win)).AvailableFreeSpace
        Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 12 | Format-List Caption,Version,BuildNumber,OSArchitecture,OperatingSystemSKU,ProductType,LastBootUpTime
        Get-CimInstance Win32_ComputerSystem -OperationTimeoutSec 12 | Format-List Manufacturer,Model,HypervisorPresent
        Get-CimInstance Win32_Processor -OperationTimeoutSec 12 | Format-List Name,VirtualizationFirmwareEnabled,VMMonitorModeExtensions,SecondLevelAddressTranslationExtensions
        Get-CimInstance Win32_BIOS -OperationTimeoutSec 12 | Format-List Manufacturer,SMBIOSBIOSVersion
    }
    Probe '03_WSL/04_ComponentPackages.csv' {Snapshot-Packages}
    Probe '03_WSL/05_Payload.txt' {
        foreach($bin in @('wsl.exe','wslapi.dll','wslconfig.exe','wslhost.exe','lxssmanager.dll','vmcompute.exe','vmwp.exe','hvix64.exe','hvax64.exe','optionalfeatures.exe','dism.exe','dismapi.dll','wlanapi.dll','wlanui.dll','bthprops.cpl','SndVol.exe','sndvolsso.dll','ShellExperienceHost.exe','NetworkUXBroker.exe','drivers\lxss.sys','drivers\lxcore.sys','drivers\vmswitch.sys','drivers\vid.sys','drivers\vmbus.sys')){
            $p=Join-Path $sys $bin
            if([IO.File]::Exists($p)){$bin+'  '+[Diagnostics.FileVersionInfo]::GetVersionInfo($p).FileVersion}else{$bin+'  missing'}
        }
        'Installer service '+(Test-Path -LiteralPath (Join-Path $win 'servicing\TrustedInstaller.exe'))
        'Store WSL service binary '+(Test-Path -LiteralPath (Join-Path $env:ProgramFiles 'WSL\wslservice.exe'))
        'WSL distros registered for collecting user (count only)  '+@(Get-ChildItem -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss' -ErrorAction SilentlyContinue).Count
        '--- WinSxS directory names ---'
        [IO.Directory]::EnumerateDirectories((Join-Path $win 'WinSxS'))|ForEach-Object{[IO.Path]::GetFileName($_)}|Where-Object{$_ -match 'linux|lxss|wsl[-_.]|virtualmachineplatform|hypervisorplatform|hyper-v-compute|wlan-service'}|Sort-Object
    }
    Probe '03_WSL/06_SystemApps.txt' {
        Get-ChildItem -LiteralPath (Join-Path $win 'SystemApps') -Directory|Where-Object Name -match 'ShellExperienceHost|ShellHost|Client.CBS|StartMenuExperience|Windows.UI|NetworkUX|ControlCenter|Bluetooth|QuickSettings'|Select-Object Name
    }
    Probe '03_WSL/07_Appx.txt' {
        $params=@{}
        if($admin){$params.AllUsers=$true}
        Get-AppxPackage @params -ErrorAction Stop|Where-Object Name -match 'WindowsSubsystemForLinux|Microsoft\.WSL|ShellExperienceHost|ShellHost|MicrosoftWindows\.Client\.CBS|ControlCenter|immersivecontrolpanel|NetworkUX|StartMenuExperience'|Sort-Object PackageFullName -Unique|Format-List Name,Version,Architecture,PackageFullName,Status,NonRemovable,IsFramework
    }
    Tool '03_WSL/08_Boot.txt' 'bcdedit.exe' '/enum {current}' 15
}

function Track-Start([string]$token,[string]$rel){
    $p=Join-Path $win $rel
    $out=Local-Temp ($token+'-live.log')
    $size=0L;$created=0L
    if([IO.File]::Exists($p)){
        $fi=[IO.FileInfo]::new($p)
        $size=$fi.Length
        $created=$fi.CreationTimeUtc.Ticks
    }
    $track=[pscustomobject]@{Name=$token;Path=$p;Out=$out;Offset=$size;Created=$created;Errors=0;Rollovers=0;Bytes=0L}
    Note ("Start tail $rel offset="+$size)
    return $track
}
function Track-New([object]$track){
    $fh=$null;$to=$null
    try{
        if(![IO.File]::Exists($track.Path)){return}
        $fi=[IO.FileInfo]::new($track.Path)
        if($fi.Attributes -band 1024){throw 'Skipped reparse point'}
        if($fi.Length -eq $track.Offset -and $track.Created -eq $fi.CreationTimeUtc.Ticks){return}
        $fh=[IO.FileStream]::new($track.Path,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
        if($track.Offset -gt $fh.Length -or $track.Created -ne $fi.CreationTimeUtc.Ticks){
            $track.Offset=0L
            $track.Created=$fi.CreationTimeUtc.Ticks
            $track.Rollovers++
            Note ('Log rotation  '+$track.Name)
        }
        $fh.Position=$track.Offset
        $limit=$fh.Length
        if($limit -le $track.Offset){return}
        $to=[IO.FileStream]::new($track.Out,[IO.FileMode]::Append,[IO.FileAccess]::Write,[IO.FileShare]::Read)
        $block=New-Object byte[] 131072
        while($fh.Position -lt $limit){
            $n=$fh.Read($block,0,[int][Math]::Min([long]$block.Length,($limit-$fh.Position)))
            if(!$n){break}
            $to.Write($block,0,$n)
            $track.Offset=$fh.Position
            $track.Bytes+=$n
        }
    }catch{
        $track.Errors++
        if($track.Errors -le 2){Warn ('Live log '+$track.Name+'  '+$_.Exception.Message)}
    }finally{if($fh){$fh.Dispose()};if($to){$to.Dispose()}}
}
function Read-Milestone([string]$position){
    Probe ('05_Live/'+$position+'-State.txt') {
        [DateTimeOffset]::Now.ToString('o')
        Read-Registry
        '--- Services ---'
        Snapshot-Services|Format-Table -AutoSize
        '--- Feature registration ---'
        Get-CimInstance -ClassName Win32_OptionalFeature -Filter "Name='Microsoft-Windows-Subsystem-Linux' OR Name='VirtualMachinePlatform' OR Name='Microsoft-Hyper-V' OR Name='Microsoft-Hyper-V-All' OR Name='HypervisorPlatform'" -OperationTimeoutSec 12|Format-List Name,InstallState,Status
    }
}
function Tail-Snapshot([string]$label,[string]$rel){
    $p=Join-Path $win $rel
    Add-Source $p ('05_Live/before/'+$label)
}

function Wifi-Sample {
    # Query the same WLAN interfaces and list as Arke. Never scan, connect or disconnect.
    $tracks=@((Track-Start 'CBS' 'Logs\CBS\CBS.log'),(Track-Start 'DISM' 'Logs\DISM\dism.log'))
    Tail-Snapshot 'CBS.log' 'Logs\CBS\CBS.log'
    Tail-Snapshot 'dism.log' 'Logs\DISM\dism.log'
    Tail-Snapshot 'Sessions.xml' 'servicing\Sessions\Sessions.xml'
    Read-Milestone 'Start'
    $src=@'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Sv09Wlan {
 [DllImport("wlanapi.dll")] static extern uint WlanOpenHandle(uint v,IntPtr p,out uint n,out IntPtr h);
 [DllImport("wlanapi.dll")] static extern uint WlanCloseHandle(IntPtr h, IntPtr p);
 [DllImport("wlanapi.dll")] static extern uint WlanEnumInterfaces(IntPtr h,IntPtr p,out IntPtr list);
 [DllImport("wlanapi.dll")] static extern uint WlanGetAvailableNetworkList(IntPtr h,ref Guid guid,uint flags,IntPtr p,out IntPtr result);
 [DllImport("wlanapi.dll")] static extern void WlanFreeMemory(IntPtr data);
 [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
 struct Iface { public Guid id; [MarshalAs(UnmanagedType.ByValTStr,SizeConst=256)]public string text; public int state; }
 public static string Sample(){
   uint version; IntPtr h; var s=new StringBuilder();
   uint e=WlanOpenHandle(2,IntPtr.Zero,out version,out h);
   s.Append("open_rc=").Append(e);
   if(e!=0)return s.ToString();
   try{
     IntPtr buf;
     e=WlanEnumInterfaces(h,IntPtr.Zero,out buf);
     s.Append(" enum_rc=").Append(e);
     if(e!=0||buf==IntPtr.Zero)return s.ToString();
     try {
       int n=Marshal.ReadInt32(buf);s.Append(" interfaces=").Append(n);
       int size=Marshal.SizeOf(typeof(Iface));
       for(int i=0;i<n&&i<128;i++){
         var adapter=(Iface)Marshal.PtrToStructure(IntPtr.Add(buf,8+i*size),typeof(Iface));
         s.Append("  [").Append(i).Append("] ").Append(adapter.text).Append(" state=").Append(adapter.state);
         IntPtr list;
         uint rc=WlanGetAvailableNetworkList(h,ref adapter.id,0,IntPtr.Zero,out list);
         s.Append(" list_rc=").Append(rc);
         if(rc==0&&list!=IntPtr.Zero){
           try{s.Append(" visible_networks=").Append(Marshal.ReadInt32(list));}
           finally{WlanFreeMemory(list);}
         }
       }
     } finally { WlanFreeMemory(buf); }
   } finally{WlanCloseHandle(h,IntPtr.Zero);}
   return s.ToString();
 }
}
'@
    $record=Local-Temp 'wifi-live.txt'
    [IO.File]::WriteAllText($record,('Read only. State 0=not ready, 1=connected, 2=ad hoc, 3=disconnecting, 4=disconnected, 5=associating, 6=discovering, 7=authenticating. rc=5 indicates access denied for this caller.'+$nl),$utf)
    $api=$true
    try{Add-Type -TypeDefinition $src -Language CSharp -ErrorAction Stop}
    catch{$api=$false;Warn ('WLAN API unavailable  '+$_.Exception.Message)}
    $start=[DateTimeOffset]::Now
    $ticks=0
    Step '正在记录。现在可复现 WSL 错误，保留错误界面几秒，再试网络图标。'
    Display '若当前依赖远程 Wi-Fi，请勿主动断网。复现完成后回到这里按 Q 或回车。'
    Display '点右上角 × 也会停止，随后后台打包。请等 .zip 出现后再关机。'
    do{
        $line=[DateTimeOffset]::Now.ToString('o')+'  '
        if($api){
            try{$line+=[Sv09Wlan]::Sample()}catch{$api=$false;Warn ('WLAN query  '+$_.Exception.Message)}
        }
        if(!$api){
            try{
                $ad=@([Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()|Where-Object NetworkInterfaceType -eq 'Wireless80211'|ForEach-Object{$_.Description+'='+$_.OperationalStatus})
                $line+='fallback '+($ad -join ', ')
            }catch{$line+='no fallback'}
        }
        foreach($t in $tracks){Track-New $t}
        $line+='  CBS_delta='+$tracks[0].Bytes+' DISM_delta='+$tracks[1].Bytes
        [IO.File]::AppendAllText($record,($line+$nl),$utf)
        $ticks++
        if($ticks%30 -eq 0){Display ('采集中，已记录 '+$ticks+' 次无线状态。按 Q 或回车结束。')}
        if(Stop-Requested){break}
        if($stopSignal -and $stopSignal.WaitOne(1000)){break}
    }while(!(Stop-Requested))
    $stop=[DateTimeOffset]::Now
    $reason=if($mode -eq 'quiet'){'single snapshot'}elseif($owner -and $owner.HasExited){'window closed'}else{'stop requested'}
    Note ('Capture ended '+$reason)
    foreach($t in $tracks){
        Track-New $t
        if($t.Bytes -gt 0){Add-Source $t.Out ('05_Live/'+$t.Name+'-live.log') $true}
        Note ($t.Name+' delta='+$t.Bytes+' errors='+$t.Errors+' rotations='+$t.Rollovers)
    }
    Add-Source $record '04_WiFi/WLAN-timeline.txt' $true
    Add-Text '05_Live/Interval.txt' (('Start '+$start.ToString('o')),('Stop '+$stop.ToString('o')),('Samples '+$ticks),('Stop reason '+$reason) -join $nl)
    Step '采样结束。正在保存最终状态及现有日志。'
    Read-Milestone 'Stop'
}
function Snapshot-Desktop {
    Probe '04_WiFi/Adapters.csv' {
        Get-CimInstance Win32_NetworkAdapter -OperationTimeoutSec 15|Where-Object {$_.PhysicalAdapter -or $_.Name -match 'Wireless|802\.11|Wi-Fi|Hyper-V|Virtual WiFi'}|Select-Object Name,Manufacturer,AdapterType,ServiceName,NetEnabled,NetConnectionStatus,PhysicalAdapter,ConfigManagerErrorCode|ConvertTo-Csv -NoTypeInformation
    }
    Probe '04_WiFi/Drivers.csv' {
        Get-CimInstance Win32_PnPSignedDriver -Filter "DeviceClass='NET' OR DeviceClass='BLUETOOTH' OR DeviceClass='MEDIA' OR DeviceClass='AUDIOENDPOINT'" -OperationTimeoutSec 20|Select-Object DeviceClass,DeviceName,Manufacturer,DriverProviderName,DriverVersion,DriverDate,InfName,IsSigned,Status|ConvertTo-Csv -NoTypeInformation
    }
    Probe '04_WiFi/PnP.csv' {
        Get-CimInstance Win32_PnPEntity -Filter "PNPClass='Net' OR PNPClass='Bluetooth' OR PNPClass='MEDIA' OR PNPClass='AudioEndpoint'" -OperationTimeoutSec 15|Select-Object PNPClass,Name,Service,Status,ConfigManagerErrorCode,Present|ConvertTo-Csv -NoTypeInformation
    }
    Probe '04_WiFi/Arke-and-shell.txt' {
        Get-Process -ErrorAction SilentlyContinue|Where-Object ProcessName -match '^(arke.*|s2c.*|explorer|shellexperiencehost|shellhost|startmenuexperiencehost|networkuxbroker|systemsettings|sihost|controlcenter|sndvol|audiodg|bluetooth.*|winrust.*|workspace-explorer.*|argus.*)$'|ForEach-Object{
            $p=$_
            $path=$null;$hash=$null;$ver=$null
            try{$path=$p.Path;$ver=$p.MainModule.FileVersionInfo.FileVersion;if($path -and $p.ProcessName -match 'arke|s2c|workspace-explorer|winrust'){$hash=Sha-File $path}}catch{}
            [pscustomobject]@{Name=$p.ProcessName;PID=$p.Id;Session=$p.SessionId;File=$path;Version=$ver;SHA256=$hash}
        }|Format-List
    }
    Probe '04_WiFi/Native-entrypoints.txt' {
        foreach($n in @('ms-settings','ms-availablenetworks','ms-settings-connectabledevices','ms-settings-bluetooth','ms-settings-sound','ms-settings-network-wifi','ms-actioncenter','ms-controlcenter')){
            $n+' handler registered = '+(Test-Path -LiteralPath ('Registry::HKEY_CLASSES_ROOT\'+$n))
        }
        foreach($n in @('bthprops.cpl','mmsys.cpl','ncpa.cpl','control.exe','sndvol.exe','WlanDlg.dll','wlanui.dll','NetworkUXBroker.exe','pnidui.dll','ShellExperienceHost.exe','twinui.pcshell.dll','BluetoothAPIs.dll','Windows.UI.QuickActions.dll','SystemSettingsBroker.exe')){
            $f=Join-Path $sys $n
            if([IO.File]::Exists($f)){$n+'  '+[Diagnostics.FileVersionInfo]::GetVersionInfo($f).FileVersion}else{$n+'  absent from System32'}
        }
    }
    $arke=Join-Path $env:LOCALAPPDATA 'Arke'
    foreach($base in @('arke.log','arke.old.log')){
        $ap=Join-Path $arke $base
        if([IO.File]::Exists($ap)){
            Probe ('04_WiFi/'+$base+'.filtered.txt') {
                $matched=Select-String -LiteralPath $ap -Pattern 's2c[-_ ]?(net|shell)|net_flyout|Wlan|Wi[- ]?Fi|802\.11|tray|flyout|bluetooth|audio|panic|disconnect|network' -Encoding UTF8 -ErrorAction Stop
                foreach($ln in $matched){if($ln.Line -notmatch '(?i)keymaterial|pass(word|phrase)|<WLANProfile|psk=|authorization:|token='){$ln.Line}}
            }
        }else{Note ('No current-user Arke file  '+$base)}
    }
    Tool '04_WiFi/Netsh-Drivers.txt' 'netsh.exe' 'wlan show drivers' 20 65001
    Tool '04_WiFi/Netsh-Settings.txt' 'netsh.exe' 'wlan show settings' 20 65001
}

function Capture-Events {
    try{
        $ev=[System.Diagnostics.Eventing.Reader.EventLogSession]::GlobalSession
        $sources=@($ev.GetLogNames())
    }catch{
        Warn ('Windows Event Log enumeration failed  '+$_.Exception.Message)
        return
    }
    $wanted='(?i)(Lxss|Subsystem[- ]?for[- ]?Linux|Windows-WSL|WslService|Host-Network-Service|Host-Compute-Service|Hyper-V-(Compute|Hypervisor|VMMS|Worker|VmSwitch)|WindowsUpdateClient|Windows-Servicing|Dism-(Host|Api|Cli)|Windows-OptionalFeatures|AppXDeploymentServer|AppxPackagingOM|Windows-Containers|WLAN-AutoConfig|WLAN-Driver|NetworkProfile|NetworkConnectivityStatusIndicator|Wcmsvc|RadioManagement|WLAN-MediaManager|NCSI|Shell-Core|TWinUI|Windows-Audio|Bluetooth-|DeviceSetupManager|Kernel-PnP|NDIS|Wired-AutoConfig)'
    $namesFound=@($sources|Where-Object {$_ -match $wanted -or $_ -in @('Setup','System','Application')}|Sort-Object)
    $index=[Collections.Generic.List[object]]::new()
    $timelog=[Collections.Generic.List[string]]::new()
    $capNow=[datetime]::Now
    foreach($expected in @('Setup','System','Application','Microsoft-Windows-WLAN-AutoConfig/Operational','Microsoft-Windows-WindowsUpdateClient/Operational')){
        if($sources -notcontains $expected){Warn ('Missing event channel  '+$expected)}
    }
    foreach($channel in $namesFound){
        $label=$channel -replace '[^a-zA-Z0-9._-]','_'
        $q='*';$status='';$cnt=$null;$enabled=$null
        $special=$channel -in @('System','Application','Setup')
        if(!$special -and $channel -notmatch '([-/](Admin|Operational|Configuration|Management|Connectivity|Diagnostic|Debug|Analytic))$'){
            Note ('Provider registered  '+$channel)
            continue
        }
        if($channel -eq 'System'){
            $q="*[System[(Level=1 or Level=2 or Level=3 or Provider[@Name='Service Control Manager'] or Provider[@Name='Microsoft-Windows-WLAN-AutoConfig'] or Provider[@Name='Microsoft-Windows-Hyper-V-Hypervisor'] or Provider[@Name='Microsoft-Windows-Kernel-Boot'] or Provider[@Name='Microsoft-Windows-WindowsUpdateClient'] or Provider[@Name='Microsoft-Windows-Servicing'] or Provider[@Name='Microsoft-Windows-NDIS']) and TimeCreated[timediff(@SystemTime) <= 604800000]]]"
        }elseif($channel -eq 'Application'){
            $q="*[System[(Level=1 or Level=2 or Level=3 or Provider[@Name='Windows Error Reporting'] or Provider[@Name='Application Error'] or Provider[@Name='Microsoft-Windows-Servicing']) and TimeCreated[timediff(@SystemTime) <= 604800000]]]"
        }elseif($channel -match 'Shell-Core|TWinUI|AppXDeploymentServer|AppxPackagingOM|NetworkProfile|WLAN-|NDIS|Wcmsvc|NCSI|NetworkConnectivityStatusIndicator|Bluetooth-|Windows-Audio|DeviceSetupManager|Kernel-PnP|RadioManagement|Wired-AutoConfig'){
            $q='*[System[TimeCreated[timediff(@SystemTime) <= 604800000]]]'
        }
        try{
            try{
                $cfg=[System.Diagnostics.Eventing.Reader.EventLogConfiguration]::new($channel)
                try{$enabled=$cfg.IsEnabled}finally{$cfg.Dispose()}
                $cnt=$ev.GetLogInformation($channel,[System.Diagnostics.Eventing.Reader.PathType]::LogName).RecordCount
            }catch{Note ('Event info  '+$channel+'  '+$_.Exception.Message)}
            if($null -ne $cnt -and $cnt -eq 0){$status='empty'}
            elseif($enabled -eq $false -and !$cnt){$status='disabled / no accessible records'}
            else{
                $raw=Local-Temp ($label+'.evtx')
                $ev.ExportLog($channel,[System.Diagnostics.Eventing.Reader.PathType]::LogName,$q,$raw)
                Add-Source $raw ('02_Events/'+$label+'.evtx') $true
                $status='exported'
                if($channel -match 'WLAN-AutoConfig/Operational|^Setup$|WindowsUpdateClient/Operational|Lxss|Subsystem[- ]?for[- ]?Linux|Hyper-V-Compute-(Admin|Operational)|WslService'){
                    try{
                        $selection=Get-WinEvent -Path $raw -MaxEvents 350 -ErrorAction Stop
                        foreach($event in $selection){
                            try{
                                $body=$event.Message
                                if(!$body){$body=$event.ToXml()}
                                $timelog.Add(('{0:yyyy-MM-dd HH:mm:ss.fff}  {1}  {2}  #{3}  {4}' -f $event.TimeCreated,$channel,$event.ProviderName,$event.Id,($body -replace '[\r\n]+',' ')))
                            }finally{$event.Dispose()}
                        }
                    }catch{Note ('Rendered text '+$channel+'  '+$_.Exception.Message)}
                }
            }
        }catch{
            $status='error  '+$_.Exception.Message
            if($enabled -eq $false){Note ($channel+'  '+$status)}else{Warn ($channel+'  '+$status)}
        }
        $index.Add([pscustomobject]@{Channel=$channel;Enabled=$enabled;RecordsInChannel=$cnt;Status=$status;Query=$q})
    }
    Add-Text '02_Events/Channels.csv' (($index|ConvertTo-Csv -NoTypeInformation) -join $nl)
    Add-Text '02_Events/Registered.txt' ($namesFound -join $nl)
    Add-Text '02_Events/Timeline.txt' (($timelog | Sort-Object -Descending) -join $nl)
}
function Snapshot-Logs {
    Add-Tree (Join-Path $win 'Logs\CBS') '01_Raw/CBS' $true
    Add-Tree (Join-Path $win 'Logs\DISM') '01_Raw/DISM' $true
    Add-Tree (Join-Path $win 'servicing\Sessions') '01_Raw/Sessions' $true
    if(!$names.Contains('01_Raw/CBS/CBS.log')){Warn '没有读到 CBS.log'}
    if(!$names.Contains('01_Raw/DISM/dism.log')){Warn '没有读到 dism.log'}
    foreach($sub in @('WindowsUpdate','MoSetup','DPX','WSL','Lxss','Servicing','OptionalFeatures','WinSxS')){
        Add-Tree (Join-Path $win ('Logs\'+$sub)) ('01_Raw/'+$sub)
    }
    foreach($leaf in @('WinSxS\pending.xml','WinSxS\pending.xml.bad','WinSxS\reboot.xml','WinSxS\poqexec.log','WinSxS\cleanup.xml','WinSxS\Temp\PendingRenames.txt','Logs\CBS.log','SoftwareDistribution\ReportingEvents.log','WindowsUpdate.log','servicing\Version\TrustedInstaller.log','System32\LogFiles\Srt\SrtTrail.txt')){
        Add-Source (Join-Path $win $leaf) ('01_Raw/Extra/'+$leaf.Replace('\','/'))
    }
}
function Find-Failures {
    $logpick=[Collections.Generic.List[string]]::new()
    foreach($rec in $catalog){
        if($rec.File -match '^01_Raw/(CBS|DISM)/[^/]+\.(log|bak)$'){
            $logpick.Add($rec.File)
        }
    }
    $res=[Collections.Generic.List[string]]::new()
    $hitCount=0
    $matcher='(?i)(800f0950|-2146498224|2148469072|Subsystem-Linux|Lxss|VirtualMachinePlatform|CBS_E_[A-Z_]+|CBS_E_INVALID_PACKAGE|0x800f081f|0x800f0906|0x800f0922|0x800F0831|0x80073701|0x80073712|0x80070422|0x8024[0-9a-f]{4}|Failed to resolve package|Failed to pin deployment)'
    foreach($n in $logpick){
        $fp=Join-Path $win ('Logs\'+$n.Substring(7).Replace('/','\'))
        try{
            $hits=@(Select-String -LiteralPath $fp -Pattern $matcher -Context 2,3 -Encoding UTF8 -ErrorAction Stop|Select-Object -Last 160)
            foreach($hit in $hits){
                if($hit.Line -match '(?i)(800f0950|-2146498224|2148469072)'){$hitCount++}
                $res.Add(('--- {0} line {1} ---' -f $n,$hit.LineNumber))
                $res.Add(($hit.Context.PreContext -join $nl))
                $res.Add($hit.Line)
                $res.Add(($hit.Context.PostContext -join $nl))
            }
        }catch{Note ('Error index  '+$n+'  '+$_.Exception.Message)}
    }
    $intro='仅供定位。每个可读文本日志保留最近 160 处匹配及上下文，完整原件和轮转 CAB 见 01_Raw。'+$nl+'本索引中的 0x800F0950 匹配数量  '+$hitCount+$nl
    Add-Text '00_WSL_error_index.txt' ($intro+($res -join $nl))
}

function Complete-Output {
    $summary=[Collections.Generic.List[string]]::new()
    $summary.Add('SV09 29716    WSL / WLAN / 蓝牙 / 声音')
    $summary.Add('开始时间  '+$began.ToString('o'))
    $summary.Add('结束时间  '+[DateTimeOffset]::Now.ToString('o'))
    $summary.Add('管理员  '+$admin)
    $summary.Add('模式  '+$mode)
    $summary.Add('采集脚本 SHA-256  '+(Sha-File $self))
    $summary.Add('此包仅在本机生成。原始日志可能包含账户、路径、设备和无线网络标识，请勿公开上传。')
    $summary.Add('')
    $summary.Add('01_Raw 包含查询 DISM 前的原始维护日志。活动文件按打开时长度读取，未清除或重置系统日志。')
    $summary.Add('02_Events 包含原生事件、频道清单和部分文本时间线。Setup 及专项维护频道取现有记录，通用和桌面频道按最近 7 天及清单内筛选条件导出。')
    $summary.Add('03_WSL 包含功能、组件包、策略、待重启和虚拟化状态。04_WiFi 包含无线接口返回码、设备、驱动、声音、蓝牙和外壳状态。')
    $summary.Add('WLAN 探针来自采集进程，不能直接代替 Arke 进程的权限或返回码。未导出 Wi-Fi 密钥或已保存的无线配置文件。')
    $summary.Add('05_Live 记录复现区间、起止快照、持续采样和新增的 CBS、DISM 内容。没有新增内容时不生成相应的增量文件。')
    $summary.Add('本次采集不会启用功能、修复系统、切换网络或修改策略。缺失、禁用、已轮转删除的历史记录无法补录。')
    $summary.Add('')
    foreach($key in @('01_Raw/CBS/CBS.log','01_Raw/DISM/dism.log','01_Raw/Sessions/Sessions.xml','02_Events/Setup.evtx','02_Events/Microsoft-Windows-WLAN-AutoConfig_Operational.evtx','03_WSL/DISM/Features.txt','04_WiFi/WLAN-timeline.txt')){
        $summary.Add(($key+'  '+$(if($names.Contains($key)){'已读取'}else{'未生成，查看采集记录'})))
    }
    $summary.Add('')
    $summary.Add('异常或需核对的项目  '+$problems.Count)
    foreach($m in $problems){$summary.Add($m)}
    Add-Text '00_README.txt' ($summary -join $nl)
    Add-Text '00_Collection.txt' ($trace -join $nl)
    $manifest=($catalog|ConvertTo-Csv -NoTypeInformation) -join $nl
    Add-Text '00_SHA256.csv' $manifest
    $zip.Dispose()
    $back.Flush($true)
    $back.Position=0
    $verify=[IO.Compression.ZipArchive]::new($back,[IO.Compression.ZipArchiveMode]::Read,$true,$utf)
    try{
        if($verify.Entries.Count -ne $catalog.Count){throw '压缩包条目数量不一致'}
        foreach($item in $catalog){
            $ent=$verify.GetEntry($item.File)
            if(!$ent -or $ent.Length -ne $item.Bytes){throw ('条目大小不一致  '+$item.File)}
            $inputStream=$ent.Open()
            $digest=[Security.Cryptography.SHA256]::Create()
            try{$value=[BitConverter]::ToString($digest.ComputeHash($inputStream)).Replace('-','')}
            finally{$digest.Dispose();$inputStream.Dispose()}
            if($value -ne $item.SHA256){throw ('校验不符  '+$item.File)}
        }
    }finally{$verify.Dispose()}
    $back.Dispose()
    if([IO.Path]::GetDirectoryName($partial) -cne [IO.Path]::GetDirectoryName($final) -or $partial -cne ($final+'.partial') -or [IO.Path]::GetFileName($final) -cne ($tag+'.zip')){throw 'Output path changed'}
    [IO.File]::Move($partial,$final)
    Write-Host ''
    Display ('已生成并校验 '+$catalog.Count+' 个文件。请只回传下面的 ZIP。')
    Display ('ZIP  '+$final)
    if($problems.Count){Display ('有 '+$problems.Count+' 个项目不可用或查询异常，详见包内 00_README.txt。请保留这个包。')}
}
try{
    Begin-Output
    Write-Host 'SV09 诊断日志    WSL 0x800F0950 / Wi-Fi / 蓝牙 / 声音' -ForegroundColor White
    Write-Host '只在本地保存。日志可能包含用户路径、设备和网络名称，请勿公开发布。'
    Display ('输出位置  '+$final)
    Note ('System time  '+$began.ToString('o'))
    Note ('Elevated  '+$admin)
    if(!$admin){Warn '当前没有管理员权限，部分系统日志和 DISM 功能状态将不可用。建议右键以管理员身份运行。'}
    Step '[1/6] 正在保存初始状态，请稍等。'
    try{Wifi-Sample}catch{Warn ('Wireless sample  '+$_.Exception.Message)}
    Step '[2/6] 保存原始 CBS、DISM、更新和安装会话日志'
    try{Snapshot-Logs}catch{Warn ('Servicing logs  '+$_.Exception.Message)}
    try{Find-Failures}catch{Warn ('Failure index  '+$_.Exception.Message)}
    Step '[3/6] 导出 Windows 功能、虚拟化、无线和系统事件'
    try{Capture-Events}catch{Warn ('Event export  '+$_.Exception.Message)}
    Step '[4/6] 核对驱动、服务、系统面板与组件包'
    try{Snapshot-Desktop}catch{Warn ('Desktop diagnostics  '+$_.Exception.Message)}
    try{Snapshot-Wsl}catch{Warn ('Feature diagnostics  '+$_.Exception.Message)}
    Step '[5/6] 读取 WSL 及所需功能状态，可能需要几分钟'
    if($admin){
        try{
            Dism-Read 'Edition' '/Get-CurrentEdition'
            $script:featureList=''
            Dism-Read 'Features' '/Get-Features /Format:Table'
            foreach($feat in @('Microsoft-Windows-Subsystem-Linux','VirtualMachinePlatform','HypervisorPlatform','Microsoft-Hyper-V','Microsoft-Hyper-V-All','Microsoft-Hyper-V-Hypervisor','Microsoft-Hyper-V-Services','Microsoft-Hyper-V-Management-Clients','WirelessNetworking','WLAN-Service')){
                if($feat -notin @('Microsoft-Windows-Subsystem-Linux','VirtualMachinePlatform') -and $featureList -notmatch ('(?im)^\s*'+[regex]::Escape($feat)+'\s*\|')){
                    Note ('Not listed in Get-Features  '+$feat)
                    continue
                }
                Dism-Read $feat ('/Get-FeatureInfo /FeatureName:'+$feat)
            }
            Dism-Read 'Packages' '/Get-Packages /Format:Table'
            Dism-Read 'Capabilities' '/Get-Capabilities /Format:Table'
            foreach($n in @('collector-dism.log','collector-dism.log.bak')){
                Add-Source (Join-Path $work $n) ('03_WSL/DISM/'+$n)
            }
        }catch{Warn ('DISM queries  '+$_.Exception.Message)}
    }
    Step '[6/6] 生成 ZIP 并逐项比对 SHA-256'
    Complete-Output
} catch {
    Display ('打包失败  '+$_.Exception.Message)
    Display $_.ScriptStackTrace
    if($partial -and [IO.File]::Exists($partial)){Display ('未完成文件  '+$partial)}
    exit 1
} finally {
    if($zip){try{$zip.Dispose()}catch{}}
    if($back){try{$back.Dispose()}catch{}}
    Clean-Temp
    if($stopSignal){$stopSignal.Dispose()}
    if($owner){try{if($owner.HasExited){Close-StatusFile}}finally{$owner.Dispose()}}
}
exit 0
