# 镜像怎样做出来 · How the image was made · 이미지를 만든 과정

[中文](#zh) · [English](#en) · [한국어](#ko)

<a id="zh"></a>

## 中文

### 原料

1. 系统来自简体中文 x64 的 Windows Server 2028 / vNext 预览版 29716.1001，SV08 把它转成了 IoT 企业版的桌面系统。SV09 是在 SV08 的映像上离线修改，再从头封装。
2. 安装程序来自客户端 29716.1001 的安装介质。979 个文件里，976 个与那份介质逐字节相同，2 个（`bootmgr.efi`、`setupplatform.dll`）是同版本、微软签名有效的另一份，1 个是 `boot.wim`，由 UUP 转换工具把安装程序装进微软原版 PE 而成。
3. 三个程序用这份源码编成，见 [BUILD.md](../BUILD.md)。

微软的文件和映像本身不在这份源码里。

### SV09 在映像里改了什么

1. 换上 `explorer.exe`、`rex-ext-host.exe`、`Taskmgr.exe`。SysWOW64 里的两个转发器沿用 SV08。
2. “系统信息”页恢复：从隐藏列表里去掉 about，把三个设置搜索索引里被删的 18 条记录按微软原文放回，另加一条让“版本号”能搜到。重新显示的移动设备等页面也放回 11 条记录。
3. 用系统的服务栈卸载缺了子包的 HostGuardian（受保护主机），去掉只含 XPS 的本地源策略和那个文件夹。启用 WSL 因此不再报 0x800F0950。
4. 恢复映像 `winre.wim` 补上启动标记，恢复环境能启动了。
5. 组件存储里去掉 24 个会被 `sfc /scannow` 换回来的原件。
6. 服务：`luafv` 禁用，配套的 `EnableVirtualization` 设为 0。`ShellHWDetection`、`CDPSvc`、`CDPUserSvc` 恢复自动启动。`FrameServer`、`FrameServerMonitor`、`P9RdrService` 恢复为手动。
7. 策略：去掉禁用摄像头和跨设备功能的几条。定位授权预置为允许，外壳和任务管理器加进系统自己的免询问名单。
8. 去掉首次登录时闪黑窗口的一次性项目，也去掉指向不存在文件的 Edge 首次登录项。
9. 补上本版本的中文许可条款。`C:\Program Files\S2C` 里加上 AGPL-3.0、WinRust、rustyfiles 的许可证正文和声明。
10. 清掉制作电脑留下的账户编号、网卡地址、电脑名和文件夹路径。对这些标识搜索整个映像，结果是 0 处。

访问权限的规则没有改，微软文件的签名没有动，评估到期日期没有改也没有隐藏。

### 两份应答文件

1. [autounattend.xml](autounattend.xml) 在光盘根目录，只管安装界面：语言、许可协议、选第 1 个映像、不联网更新。磁盘和分区仍由你自己选。
2. [unattend.xml](unattend.xml) 在映像的 `C:\Windows\System32\Sysprep`，只管首次登录：时区、跳过设置页、内置 Administrator 空密码自动登录。只写入 `install.esd` 时也用得上。
3. 两份都没有命令，也没有 `ProtectYourPC`。这一项等于 3 会关掉整台电脑的定位，Wi-Fi 列表可能因此看不到网络。**不要把 SV08 的应答文件拿来配 SV09。**

### 封装和核对

1. 捕获成只有一个索引的 WIM，共 125,751 条路径。和 SV08 的映像逐路径比对，1,586 处不同，每一处都有原因。
2. 导出成固实压缩的 ESD：LZMS 级别 100，64 MB 一块，带完整性表。`install.esd` 是 4,006,529,776 字节，FAT32 的 U 盘放得下。
3. ESD 用两个版本的 wimlib 各校验一次，再用 DISM 校验并写入一块空盘。写出来的系统又查了一遍，改动都在。
4. 做成 UDF 1.02 的 ISO，BIOS 和 UEFI 都能启动，卷标 `S2C_29716`。整盘读出来，981 个文件与源文件夹逐个相同。
5. 用这张 ISO 装了五台新虚拟机，都直接到桌面，没有报错或蓝屏。结果见 [CHANGES.md](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/CHANGES.md)。

[Release.json](Release.json) 是 ISO、ESD、程序和应答文件的大小与 SHA-256。[SetupFiles.json](SetupFiles.json) 是光盘里全部 981 个文件的 SHA-256。

SV08 的制作脚本和记录留在 [SV08 的 Sources.zip](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso) 里，不适用于这一版。

<a id="en"></a>

## English

### Material

1. The system comes from Windows Server 2028 / vNext Preview 29716.1001, Simplified Chinese, x64. SV08 turned it into a desktop system of the IoT Enterprise edition. SV09 changes the SV08 image offline and packs it again from the start.
2. Setup comes from client media of build 29716.1001. Of its 979 files, 976 are identical to that media. Two (`bootmgr.efi`, `setupplatform.dll`) are other copies of the same version with valid Microsoft signatures. `boot.wim` was made by the UUP converter, which puts Setup into Microsoft's original PE.
3. The three programs are built from this source, see [BUILD.md](../BUILD.md).

Microsoft's files and images are not part of this source.

### What SV09 changes in the image

1. New `explorer.exe`, `rex-ext-host.exe` and `Taskmgr.exe`. The two forwarders in SysWOW64 stay as in SV08.
2. The About page is back. It is off the hidden list, and the 18 records removed from three Settings search indexes are restored word for word. One added record makes the Chinese word for "version number" find it. Another 11 records return for the pages shown again, such as mobile devices.
3. HostGuardian, which lacked a sub-package, is uninstalled through the Windows servicing stack. The local source policy and its folder, which held only XPS, are gone. Turning on WSL no longer gives 0x800F0950.
4. The recovery image `winre.wim` has its boot mark again, so the recovery environment starts.
5. 24 originals that `sfc /scannow` would have put back are removed from the component store.
6. Services: `luafv` is disabled and `EnableVirtualization` is 0. `ShellHWDetection`, `CDPSvc` and `CDPUserSvc` start automatically again. `FrameServer`, `FrameServerMonitor` and `P9RdrService` are back to manual.
7. Policies: those that blocked the camera and cross-device features are gone. Location consent is preset to allow, and the shell and Task Manager are on the system's own list of programs that are not asked.
8. The one-time item that flashed a black window at first sign-in is gone, and so is an Edge item that pointed to a missing file.
9. The Chinese licence terms for this edition are added. `C:\Program Files\S2C` holds the AGPL-3.0, WinRust and rustyfiles licence texts and the notice.
10. Account numbers, network addresses, computer names and folder paths of the build computers are removed. A search of the whole image for these known marks finds none.

No access rule was changed, no signature of a Microsoft file was touched, and the expiry date was neither changed nor hidden.

### Two answer files

1. [autounattend.xml](autounattend.xml) is in the root of the disc and only serves Setup: language, licence page, image 1, no online update. You still choose the disk and partition.
2. [unattend.xml](unattend.xml) is in `C:\Windows\System32\Sysprep` in the image and only serves the first sign-in: time zone, no setup pages, automatic sign-in to the built-in Administrator with a blank password. It also works when you apply `install.esd` alone.
3. Neither contains commands or `ProtectYourPC`. A value of 3 there turns location off for the whole PC, and the Wi-Fi list may then stay empty. **Do not use the SV08 answer file with SV09.**

### Packing and checks

1. Captured as a WIM with one index and 125,751 paths. Compared path by path with SV08, 1,586 differ, each for a known reason.
2. Exported as a solid ESD: LZMS level 100, 64 MB chunks, with an integrity table. `install.esd` has 4,006,529,776 bytes and fits on a FAT32 drive.
3. The ESD was verified with two versions of wimlib, then verified and applied to an empty disk with DISM. The applied system was checked again and holds every change.
4. Written as a UDF 1.02 ISO that boots with BIOS and UEFI, volume label `S2C_29716`. All 981 files read back from the disc match the source folder.
5. Five new virtual machines were installed from this ISO. All reached the desktop with no error message or blue screen. See [CHANGES.en.md](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/CHANGES.en.md).

[Release.json](Release.json) lists size and SHA-256 of the ISO, ESD, programs and answer files. [SetupFiles.json](SetupFiles.json) lists the SHA-256 of all 981 files on the disc.

The SV08 build scripts and records remain in the [SV08 Sources.zip](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso). They do not apply to this version.

<a id="ko"></a>

## 한국어

### 재료

1. 시스템은 중국어 간체 x64 Windows Server 2028 / vNext 미리 보기 29716.1001에서 왔습니다. SV08이 이를 IoT Enterprise 데스크톱 시스템으로 바꿨고, SV09는 SV08 이미지를 오프라인으로 수정해 처음부터 다시 묶었습니다.
2. 설치 프로그램은 클라이언트 29716.1001 설치 미디어에서 왔습니다. 파일 979개 중 976개는 그 미디어와 바이트까지 같습니다. 2개(`bootmgr.efi`, `setupplatform.dll`)는 같은 버전이고 Microsoft 서명이 유효한 다른 사본입니다. 나머지 하나인 `boot.wim`은 UUP 변환 도구가 설치 프로그램을 Microsoft 원본 PE에 넣어 만들었습니다.
3. 프로그램 세 개는 이 소스로 빌드했습니다. [BUILD.md](../BUILD.md)를 보세요.

Microsoft의 파일과 이미지는 이 소스에 들어 있지 않습니다.

### SV09가 이미지에서 바꾼 것

1. `explorer.exe`, `rex-ext-host.exe`, `Taskmgr.exe`를 새것으로 바꿨습니다. SysWOW64의 전달 프로그램 두 개는 SV08 그대로입니다.
2. 시스템 정보 페이지를 되살렸습니다. 숨김 목록에서 about을 빼고, 설정 검색 색인 세 개에서 지워졌던 18개 항목을 Microsoft 원문대로 되돌렸습니다. 중국어로 ‘버전 번호’를 검색해도 나오도록 항목 하나를 더했습니다. 모바일 장치처럼 다시 표시하는 페이지의 항목 11개도 되돌렸습니다.
3. 하위 패키지가 빠져 있던 HostGuardian을 Windows 서비스 스택으로 제거하고, XPS만 들어 있던 로컬 원본 정책과 폴더도 없앴습니다. WSL을 켤 때 더 이상 0x800F0950이 나오지 않습니다.
4. 복구 이미지 `winre.wim`에 부팅 표시를 채워 복구 환경이 시작됩니다.
5. `sfc /scannow`가 되돌려 놓을 원본 24개를 구성 요소 저장소에서 뺐습니다.
6. 서비스: `luafv`를 끄고 `EnableVirtualization`을 0으로 했습니다. `ShellHWDetection`, `CDPSvc`, `CDPUserSvc`는 다시 자동으로 시작합니다. `FrameServer`, `FrameServerMonitor`, `P9RdrService`는 수동으로 되돌렸습니다.
7. 정책: 카메라와 장치 간 기능을 막던 항목을 없앴습니다. 위치 사용은 허용으로 미리 설정하고, 셸과 작업 관리자를 시스템의 확인 예외 목록에 넣었습니다.
8. 첫 로그인 때 검은 창이 번쩍이던 일회성 항목과, 없는 파일을 가리키던 Edge 항목을 없앴습니다.
9. 이 에디션의 중국어 사용 조건을 채웠습니다. `C:\Program Files\S2C`에 AGPL-3.0, WinRust, rustyfiles 라이선스 전문과 고지를 넣었습니다.
10. 제작 컴퓨터의 계정 번호, 네트워크 주소, 컴퓨터 이름, 폴더 경로를 지웠습니다. 이 표시들로 이미지 전체를 검색한 결과는 0건입니다.

접근 규칙은 바꾸지 않았고 Microsoft 파일의 서명도 건드리지 않았습니다. 만료일은 바꾸지도 숨기지도 않았습니다.

### 응답 파일 두 개

1. [autounattend.xml](autounattend.xml)은 디스크 루트에 있으며 설치 화면만 맡습니다. 언어, 사용 조건, 1번 이미지, 온라인 업데이트 안 함. 디스크와 파티션은 직접 고릅니다.
2. [unattend.xml](unattend.xml)은 이미지의 `C:\Windows\System32\Sysprep`에 있으며 첫 로그인만 맡습니다. 시간대, 설정 페이지 건너뛰기, 빈 암호의 기본 Administrator 자동 로그인. `install.esd`만 적용할 때도 쓰입니다.
3. 두 파일 모두 명령이 없고 `ProtectYourPC`도 없습니다. 이 값이 3이면 컴퓨터 전체의 위치 기능이 꺼져 Wi-Fi 목록이 비어 보일 수 있습니다. **SV08의 응답 파일을 SV09에 쓰지 마세요.**

### 묶기와 확인

1. 색인이 하나인 WIM으로 캡처했습니다. 경로는 125,751개입니다. SV08 이미지와 경로별로 비교해 1,586곳이 달랐고, 모두 이유가 확인되었습니다.
2. 솔리드 압축 ESD로 내보냈습니다. LZMS 수준 100, 64 MB 청크, 무결성 표 포함. `install.esd`는 4,006,529,776바이트로 FAT32 USB에도 들어갑니다.
3. ESD를 두 버전의 wimlib로 각각 검증하고, DISM으로 검증하며 빈 디스크에 적용했습니다. 적용한 시스템도 다시 확인했고 변경이 모두 들어 있었습니다.
4. BIOS와 UEFI에서 모두 부팅되는 UDF 1.02 ISO로 만들었습니다. 볼륨 이름은 `S2C_29716`입니다. 디스크에서 다시 읽은 파일 981개가 원본 폴더와 모두 같습니다.
5. 이 ISO로 새 가상 머신 다섯 대를 설치했고, 모두 오류나 블루 스크린 없이 바탕 화면까지 갔습니다. [CHANGES.ko.md](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/CHANGES.ko.md)를 보세요.

[Release.json](Release.json)에는 ISO, ESD, 프로그램, 응답 파일의 크기와 SHA-256이 있습니다. [SetupFiles.json](SetupFiles.json)에는 디스크에 든 파일 981개의 SHA-256이 있습니다.

SV08의 제작 스크립트와 기록은 [SV08의 Sources.zip](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso)에 남아 있으며 이 버전에는 맞지 않습니다.
