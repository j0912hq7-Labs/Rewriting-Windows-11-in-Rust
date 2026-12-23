@echo off
rem SV09 self check: read only. Run it in the installed system, right click - run as administrator.
setlocal
set "SELF=%~f0"
chcp 65001 >nul
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "[Console]::OutputEncoding=[Text.Encoding]::UTF8; iex (([IO.File]::ReadAllText($env:SELF,[Text.Encoding]::UTF8)) -split '#PS-BEGIN#\r?\n',2)[1]"
echo.
echo 按任意键关闭窗口。
pause >nul
exit /b
#PS-BEGIN#
$REG=@(@('HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender Security Center\Systray','HideSystray',4,'1',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Servicing','LocalSourcePath',2,$null,$null),
  @('HKLM:\SOFTWARE\Policies\Microsoft\Windows\System','EnableCdp',4,$null,$null),
  @('HKLM:\SOFTWARE\Policies\Microsoft\Windows\System','EnableMmx',4,$null,$null),
  @('HKLM:\SOFTWARE\Policies\Microsoft\Windows\System','AllowCrossDeviceResume',4,$null,$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location','Value',1,'Allow',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged','Value',1,'Allow',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AdvertisingInfo','Enabled',4,'0',$null),
  @('HKLM:\SOFTWARE\Microsoft\Input\TIPC','Enabled',4,'0',$null),
  @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\Input\TIPC','Enabled',4,'0',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection','AllowTelemetry',4,'1',$null),
  @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Policies\DataCollection','AllowTelemetry',4,'1',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Privacy','TailoredExperiencesWithDiagnosticDataEnabled',4,'0',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\humanPresence','Value',1,'Deny',$null),
  @('HKLM:\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy','LetAppsAccessCamera',4,$null,$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam','Value',1,'Allow',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\Capabilities\wlanLocationBypass\Executables\RequireWindowsCert','C:\Windows\Explorer.exe',4,'0',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\Capabilities\wlanLocationBypass\Executables\RequireWindowsCert','C:\Windows\System32\Taskmgr.exe',4,'0',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\SensorService\State\Oobe','AllowPresenceSensingOobe',4,'0',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes','InstallTheme',1,'X:\Windows\resources\Themes\dark.theme',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System','EnableVirtualization',4,'0',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\luafv','Start',4,'4',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\ShellHWDetection','Start',4,'2',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\WlanSvc','Start',4,'2',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\lfsvc','Start',4,'3',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\lfsvc\Service\Configuration','Status',4,'1',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\CDPSvc','Start',4,'2',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\CDPUserSvc','Start',4,'2',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\partmgr\Parameters','SanPolicy',4,'1',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\FrameServer','Start',4,'3',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\FrameServerMonitor','Start',4,'3',$null),
  @('HKLM:\SYSTEM\CurrentControlSet\Services\P9RdrService','Start',4,'3',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\ShellPrograms\ShellAppRuntime.exe','SuppressStartMenu',4,'1',$null),
  @('HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location','Value',1,'Allow',$null),
  @('HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged','Value',1,'Allow',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce','TzSyncRunOnce',2,$null,$null),
  @('HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce','S2C_HideSearchbox',1,$null,$null),
  @('HKLM:\SOFTWARE\Classes\CLSID\{0DF44EAA-FF21-4412-828E-260A8728E7F1}\Shell\Open\Command','',2,'%SystemRoot%\explorer.exe ms-settings:taskbar',$null),
  @('HKLM:\SOFTWARE\Classes\WOW6432Node\CLSID\{0DF44EAA-FF21-4412-828E-260A8728E7F1}\Shell\Open\Command','',2,'%SystemRoot%\explorer.exe ms-settings:taskbar',$null),
  @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA',4,'0',$null),
  @('HKCU:\Control Panel\Desktop','PaintDesktopVersion',4,'0',$null),
  @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Search','SearchboxTaskbarMode',4,'0',$null),
  @('HKCU:\Software\Microsoft\InputMethod\Settings\CHS','Enable Cloud Candidate',4,'0',$null),
  @('HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager','ContentDeliveryAllowed',4,'0','INFO'))
$SHOWN=@('about','crossdevice','mobile-devices','mobile-devices-addphone','mobile-devices-addphone-direct','system-resume')
$FILES=@{'C:\Program Files\S2C\LICENSE-AGPL-3.0.txt'='0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0'; 'C:\Program Files\S2C\LICENSE-WinRust-MIT.txt'='630c5cccefd2caa9ba80491e656994311e636fa7a9cabedcc904b56a2a80aef3'; 'C:\Program Files\S2C\LICENSE-rustyfiles-MIT.txt'='38d886dd688e01bb99f248997323abeac0643f801de267d841d019d1b9741179'; 'C:\Program Files\S2C\NOTICE.txt'='e7978816c10ee782a098c5809d60339ebef91496089036d308a5a329deadf4de'; 'C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{5D052938-DA98-4B1B-A76C-774B04A1E887}.xml'='55ac9679ce28de284249cb3ee1fea358d96b417f2b941477331e699071414914'; 'C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{D6E2A6C6-627C-44F2-8A5C-4959AC0C2B2D}.xml'='55569bf654546a8feda9669237abe352fb091341ce604dd7d31eb5c151546d6e'; 'C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{FDB289F3-FCFC-4702-8015-18926E996EC1}.xml'='db3fd63bdf10a10671848912ccd4a65b0eaef3bf756b5d80e16e742c4d2ba667'; 'C:\Windows\System32\Taskmgr.exe'='faca76364c3e9d38f6d87f2f171ea288b5e6b9b3e1300f0cc17947e708971790'; 'C:\Windows\System32\license.rtf'='d5323e9a0e7e9dc35ad1b9991af2a6c0eef7584e578753f9517baab4b65a4ed3'; 'C:\Windows\System32\rex-ext-host.exe'='6920961c17012e839f6c30817b91905f7fd9821ce9d83dc88db76f0df70b5c28'; 'C:\Windows\System32\zh-CN\Licenses\_Default\IoTEnterprise\license.rtf'='d5323e9a0e7e9dc35ad1b9991af2a6c0eef7584e578753f9517baab4b65a4ed3'; 'C:\Windows\explorer.exe'='fb6ce160bf1bb5b8bbe7ea000046808ed1ccb41ef6ce69ba206b8220f93e33cb'}
$NOKEY=@('HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\{9459C573-B17A-45AE-9F64-1857B5D58CEE}')
$GONE=@('C:\Windows\Setup\Scripts','C:\Program Files\S2C\Features')
$DROP=@(@('amd64_microsoft-windows-advancedtaskmanager_31bf3856ad364e35_10.0.29716.1001_none_df685aa51b52da84\Taskmgr.exe','Windows\System32\Taskmgr.exe'),
  @('amd64_microsoft-windows-b..se-server.resources_31bf3856ad364e35_10.0.29716.1001_zh-cn_28035ee571ff7d66\basebrd.dll.mui','Windows\Branding\Basebrd\zh-CN\basebrd.dll.mui'),
  @('amd64_microsoft-windows-branding-base-server_31bf3856ad364e35_10.0.29716.1001_none_c2696bbccefc202b\basebrd.dll','Windows\Branding\Basebrd\basebrd.dll'),
  @('amd64_microsoft-windows-branding-shell-server_31bf3856ad364e35_10.0.29716.1001_none_3cc7acdd613179e4\shellbrd.dll','Windows\Branding\shellbrd\shellbrd.dll'),
  @('amd64_microsoft-windows-explorer_31bf3856ad364e35_10.0.29716.1001_none_823626d7a98ff7fd\explorer.exe','Windows\explorer.exe'),
  @('amd64_microsoft-windows-i..policy-deviceregion_31bf3856ad364e35_10.0.29716.1001_none_fb4716c845b1fe74\IntegratedServicesRegionPolicySet.json','Windows\System32\IntegratedServicesRegionPolicySet.json'),
  @('amd64_microsoft-windows-s...appxmain.resources_31bf3856ad364e35_10.0.29716.1001_zh-cn_c76531b796c995fe\resources.zh-CN.pri','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\pris\resources.zh-CN.pri'),
  @('amd64_microsoft-windows-s..iencehost.appxsetup_31bf3856ad364e35_10.0.29716.1001_none_fcc42a7bda7f9f97\AppxBlockMap.xml','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\AppxBlockMap.xml'),
  @('amd64_microsoft-windows-s..iencehost.appxsetup_31bf3856ad364e35_10.0.29716.1001_none_fcc42a7bda7f9f97\AppxManifest.xml','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\AppxManifest.xml'),
  @('amd64_microsoft-windows-s..iencehost.appxsetup_31bf3856ad364e35_10.0.29716.1001_none_fcc42a7bda7f9f97\AppxSignature.p7x','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\AppxSignature.p7x'),
  @('amd64_microsoft-windows-s..lcommon.startdocked_31bf3856ad364e35_10.0.29716.1001_none_73ef50f8350905ac\StartDocked.dll','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartDocked.dll'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\Logo.scale-100.png','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\Assets\Logo.scale-100.png'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\SmallLogo.scale-100.png','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\Assets\SmallLogo.scale-100.png'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\SplashScreen.scale-100.png','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\Assets\SplashScreen.scale-100.png'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\StartMenuExperienceHost.exe','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\StoreLogo.scale-100.png','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\Assets\StoreLogo.scale-100.png'),
  @('amd64_microsoft-windows-s..riencehost.appxmain_31bf3856ad364e35_10.0.29716.1001_none_2bbd691ae235b085\resources.pri','Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\resources.pri'),
  @('amd64_microsoft-windows-s..settings-searchdata_31bf3856ad364e35_10.0.29716.1001_none_be2cd80bc6e7d19d\AllSystemSettings_{5D052938-DA98-4B1B-A76C-774B04A1E887}.xml','Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{5D052938-DA98-4B1B-A76C-774B04A1E887}.xml'),
  @('amd64_microsoft-windows-s..settings-searchdata_31bf3856ad364e35_10.0.29716.1001_none_be2cd80bc6e7d19d\AllSystemSettings_{D6E2A6C6-627C-44F2-8A5C-4959AC0C2B2D}.xml','Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{D6E2A6C6-627C-44F2-8A5C-4959AC0C2B2D}.xml'),
  @('amd64_microsoft-windows-s..settings-searchdata_31bf3856ad364e35_10.0.29716.1001_none_be2cd80bc6e7d19d\AllSystemSettings_{FDB289F3-FCFC-4702-8015-18926E996EC1}.xml','Windows\ImmersiveControlPanel\Settings\AllSystemSettings_{FDB289F3-FCFC-4702-8015-18926E996EC1}.xml'),
  @('amd64_userexperience-desktop_31bf3856ad364e35_10.0.29716.1001_none_5cd76c1d9a1db6d7\CBS\appxmanifest.xml','Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\appxmanifest.xml'),
  @('wow64_microsoft-windows-advancedtaskmanager_31bf3856ad364e35_10.0.29716.1001_none_e9bd04f74fb39c7f\Taskmgr.exe','Windows\SysWOW64\Taskmgr.exe'),
  @('wow64_microsoft-windows-explorer_31bf3856ad364e35_10.0.29716.1001_none_8c8ad129ddf0b9f8\explorer.exe','Windows\SysWOW64\explorer.exe'),
  @('wow64_microsoft-windows-i..policy-deviceregion_31bf3856ad364e35_10.0.29716.1001_none_059bc11a7a12c06f\IntegratedServicesRegionPolicySet.json','Windows\SysWOW64\IntegratedServicesRegionPolicySet.json'))
# ---- 下面是检查本身。只读：不改注册表、不改文件、不联网。上面的清单由制作镜像的脚本生成，和镜像用的是同一份。
$bad=0; $ErrorActionPreference='SilentlyContinue'
function Say($ok,$t){ if($ok -eq $null){ Write-Host "  说明  $t" -ForegroundColor Gray } elseif($ok){ Write-Host "  正常  $t" -ForegroundColor Green } else { $script:bad++; Write-Host "  不对  $t" -ForegroundColor Red } }
function Val($p,$n){ $k=Get-Item -LiteralPath $p; if(-not $k -or $k.GetValueNames() -notcontains $n){ return $null }; ,@([int]$k.GetValueKind($n),$k.GetValue($n,$null,'DoNotExpandEnvironmentNames')) }
function Svc($n){ $x=Get-CimInstance Win32_Service -Filter "Name='$n'"; if(-not $x){ $x=Get-CimInstance Win32_SystemDriver -Filter "Name='$n'" }; $x }
if(-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){ Write-Host '请右键选择“以管理员身份运行”，否则有几项查不到。' -ForegroundColor Yellow }
$os=Get-CimInstance Win32_OperatingSystem; $cv=Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'

Write-Host "`n一、系统和替换进去的文件"
Say ($cv.CurrentBuild -eq '29716' -and $cv.UBR -eq 1001 -and $cv.EditionID -eq 'IoTEnterprise') "版本 $($cv.CurrentBuild).$($cv.UBR)，$($cv.EditionID)，$($os.Caption)"
$w=@($FILES.Keys | sort | ? { -not (Test-Path -LiteralPath $_) -or (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash -ne $FILES[$_] })
Say (-not $w) "桌面外壳、任务管理器和随附文件，共 $($FILES.Count) 个，SHA-256 与发布时一致"; $w | % { Write-Host "        不一致或缺少：$_" }
$w=@($DROP | ? { Test-Path -LiteralPath (Join-Path 'C:\Windows\WinSxS' $_[0]) }); Say (-not $w) "会被 sfc 换回来的 $($DROP.Count) 个微软原件不在组件存储里$(if($w){"（还有 $($w.Count) 个）"})"
$w=@(); foreach($r in $REG){ if($r[4] -eq 'INFO' -or $r[1] -eq 'InstallTheme'){ continue }; $v=Val $r[0] $r[1]; $ok=$(if($r[3] -eq $null){ -not $v } else { $v -and "$($v[1])" -eq "$($r[3])" }); if(-not $ok){ $w+="$($r[0]) [$($r[1])] 现在是 $(if($v){"$($v[1])"}else{'没有'})，发布时是 $(if($r[3] -eq $null){'没有'}else{$r[3]})" } }
Say (-not $w) "$($REG.Count) 项注册表设置与发布时一致"; $w | % { Write-Host "        $_" }
if($w){ Write-Host '        （自己在“设置”里改过的项目也会列在这里，不算故障）' }

Write-Host "`n二、十项问题"
$vis=Val 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer' 'SettingsPageVisibility'; $hid=@(); if($vis){ $hid=$vis[1] -replace '^hide:','' -split ';' }
$n=@(Get-ChildItem 'C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings_*.xml' | % { ([regex]::Matches([IO.File]::ReadAllText($_.FullName),'SettingsPageAbout')).Count })
Say (($hid -notcontains 'about') -and $n.Count -eq 3 -and -not ($n | ? { $_ -lt 18 })) "1  `“系统信息`”页没有被隐藏，三份搜索索引里都有它的记录（$($n -join '、')）"
Say ((Test-Path C:\Windows\System32\systemcpl.dll) -and (Test-Path C:\Windows\System32\license.rtf)) '2  旧版系统页和许可文本都在（按 Win+Pause 应当打开旧版页）'
$co=(compact.exe /compactos:query | Out-String) -replace '\s+',''; $su=Get-ItemProperty 'HKLM:\SYSTEM\Setup'; $sp=Val 'HKLM:\SYSTEM\CurrentControlSet\Services\partmgr\Parameters' 'SanPolicy'
Say ($co -match '未处于|notintheCompact' -and -not $su.UnattendFile -and $sp -and $sp[1] -eq 1) '3  没有整系统压缩，没有残留的应答文件指针，磁盘策略正常'
$if='HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\OpenWith.exe'; $dbg=Val $if 'Debugger'
Say ((Test-Path C:\Windows\System32\OpenWith.exe) -and -not $dbg) '4  Windows 自己的“打开方式”程序在，没有被劫持'
foreach($e in '.jpg','.png','.bmp'){ $u=Val "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$e\UserChoice" 'ProgId'; Say $null "4  $e 现在用：$(if($u){$u[1]}else{'（没有选过）'})" }
$s=Svc ShellHWDetection; $d=@('drivers\WUDFRd.sys','drivers\winusb.sys','WUDFHost.exe' | ? { -not (Test-Path "C:\Windows\System32\$_") })
Say ($s.State -eq 'Running' -and $s.StartMode -eq 'Auto' -and -not $d -and (Get-ChildItem C:\Windows\System32\DriverStore\FileRepository -Filter 'wpdmtp.inf_*' -Directory)) "5  手机：ShellHWDetection $($s.State)，MTP 驱动齐全"
$g=@(Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages' | ? { $_.PSChildName -match 'Host-Guardian' }); $ls=Val 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Servicing' 'LocalSourcePath'
Say (-not $g -and -not $ls) '6  引起 0x800F0950 的 HostGuardian 包和错误的本地源都不在'
Get-WindowsOptionalFeature -Online | ? { $_.FeatureName -in 'Microsoft-Windows-Subsystem-Linux','VirtualMachinePlatform' } | % { Say $null "6  $($_.FeatureName)：$(if($_.State -eq 'Enabled'){'已启用'}elseif($_.State -eq 'Disabled'){'未启用（可在“启用或关闭 Windows 功能”里打开）'}else{$_.State})" }
$w=@(); foreach($x in @('WlanSvc','Auto'),@('lfsvc','Manual'),@('bthserv','Manual'),@('Audiosrv','Auto'),@('FrameServer','Manual'),@('CDPSvc','Auto')){ $s=Svc $x[0]; if(-not $s -or $s.StartMode -ne $x[1]){ $w+="$($x[0])=$($s.StartMode)" } }; $l=Val 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location' 'Value'
Say (-not $w -and $l -and $l[1] -eq 'Allow') "7  无线、蓝牙、声音、定位、摄像头的服务设置正常$(if($w){'：'+($w -join '，')})"
$p=@(Get-Process explorer,ShellAppRuntime | % ProcessName | sort -Unique); $log="$env:LOCALAPPDATA\Arke\arke.log"; $h=@(); if(Test-Path $log){ $h=@(Select-String -LiteralPath $log -Pattern 's2c-\w+:.*registered=false') }
Say ($p.Count -eq 2 -and -not $h) '8  桌面外壳在运行，日志里没有 Win 键注册失败的记录'
$s=Svc luafv; $sys=@(Get-WinEvent -FilterHashtable @{LogName='System';Level=1,2;StartTime=$os.LastBootUpTime}); $l7=@($sys | ? { $_.Id -eq 7000 -and "$($_.Message)" -match 'luafv' })
Say ($s.StartMode -eq 'Disabled' -and -not $l7) '9  luafv 已关，这次开机没有它的 7000 错误'
$re=(reagentc.exe /info | Out-String); Say ($re -match 'Enabled|已启用') '10 恢复环境已启用'

Write-Host "`n三、日志（安装以来）"
$app=@(Get-WinEvent -FilterHashtable @{LogName='Application';Id=1000,1002,1025,1026} | ? { $_.ProviderName -match 'Application Error|Application Hang|\.NET Runtime' })
Say $null "程序崩溃或停止响应：$($app.Count) 次"; $app | select -First 8 | % { Write-Host "        $($_.TimeCreated.ToString('MM-dd HH:mm')) $((($_.Message -split "`n")[0]).Trim())" }
$bug=@(Get-WinEvent -FilterHashtable @{LogName='System';Id=1001} | ? { $_.ProviderName -match 'BugCheck|WER-SystemErrorReporting' }); Say (-not $bug) "蓝屏记录：$($bug.Count) 次"
$sys=@($sys | ? { $_.Id -ne 12302 }); Say $null "这次开机以来系统日志的错误：$($sys.Count) 条"; $sys | group ProviderName,Id | sort Count -Desc | select -First 8 | % { Write-Host "        $($_.Count) 次  $($_.Name)：$((($_.Group[0].Message -split "`n")[0]).Trim())" }
Write-Host ''; if($bad){ Write-Host "有 $bad 处不对，见上面红色的行。" -ForegroundColor Red } else { Write-Host '全部正常。' -ForegroundColor Green }
