<a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#desktop-os"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/alloy.png"><img width="100%" src="docs/readme/alloy.webp" alt="RustWindows11 — Windows 11 IoT Enterprise · 29716.1001 · Arke + Argus"></picture></a>

<p align="center">RustWindows11은 Windows Server 미리 보기 버전을 클라이언트 시스템으로 바꾸고, 데스크톱과 작업 관리자를 Rust로 다시 썼습니다. 커널, 드라이버, Win32, 시스템 설정은 기존 Windows 구성 요소를 그대로 사용합니다.</p>

<p align="center">공식 웹사이트는 실시간 <b>살아있는 흑요석 액체 금속 · 비뉴턴 유체 · 희소 금속</b> WebGL2 엔진과 브라우저에서 바로 조작 가능한 <b><a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#desktop-os">RustWindows11 웹 데스크톱</a></b>을 제공합니다.</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#desktop-os"><b>웹 데스크톱 체험</b></a> &nbsp;·&nbsp; <a href="#install"><b>ISO 다운로드</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html">웹사이트</a> &nbsp;·&nbsp; <a href="#build">소스 보기</a> &nbsp;·&nbsp; <a href="CHANGES.ko.md">변경 내용</a></p>

<p align="center"><a href="README.md">中文</a> · <a href="README.en.md">English</a> · <b>한국어</b></p>

<a id="testing"></a>

**테스트 현황**　실제 PC에서는 아직 제 컴퓨터에서만 사용해 봤습니다. 더 다양한 PC와 하드웨어에서 많은 테스트가 필요합니다. [사용 결과를 알려 주세요](#report).

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/how-ko-dark.svg"><img width="846" src="docs/readme/how-ko-light.svg" alt="어떻게 만들었나"></picture></h3>

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/layers-ko-dark.svg"><img width="100%" src="docs/readme/layers-ko-light.svg" alt="시스템 계층: 위는 Rust 데스크톱, 아래는 Windows"></picture></p>

<p align="center">매일 손이 닿는 층은 이제 Rust입니다. 그 아래는 여전히 Windows입니다.</p>

- **바탕 화면, 작업 표시줄, 시작 메뉴, 파일 관리자**: Arke가 explorer.exe 자리를 맡습니다.
- **작업 관리자**: Argus가 Taskmgr.exe 자리를 맡습니다.
- **그대로 Microsoft의 것**: 커널, 드라이버, Win32, 설정, 제어판입니다. 이 저장소에는 Microsoft 소스 코드가 없습니다.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-ko-dark.svg"><img width="846" src="docs/readme/shots-ko-light.svg" alt="실제 화면"></picture></h3>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/hero-still.webp"><img width="100%" src="docs/readme/hero.webp" alt="Rust로 만든 시작 메뉴, 작업 표시줄, 파일 창이 보이는 RustWindows11 데스크톱"></picture></a></p>

<p align="center"><img width="49%" src="docs/readme/demo-start.webp" alt="Win 키로 열고, 바로 입력해 검색"> <img width="49%" src="docs/readme/demo-switch.webp" alt="실시간 미리 보기로 창 전환"><br><sub>Win 키로 열고, 바로 입력해 검색 &nbsp;·&nbsp; 실시간 미리 보기로 창 전환</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-files.webp" alt="파일 창"> <img width="49%" src="docs/readme/demo-tasks.webp" alt="작업 관리자"><br><sub>파일 창 &nbsp;·&nbsp; 작업 관리자</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-recover.webp" alt="강제로 끝내도 약 1초 뒤 돌아오는 데스크톱"> <img width="49%" src="docs/readme/demo-firewall.webp" alt="명령 하나로 켜는 방화벽"><br><sub>강제로 끝내도 약 1초 뒤 돌아오는 데스크톱 &nbsp;·&nbsp; 명령 하나로 켜는 방화벽</sub></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#gallery"><b>전체 데모 보기</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#desktop-os"><b>웹 데스크톱 바로 체험</b></a></p>

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/better-ko-dark.svg"><img width="846" src="docs/readme/better-ko-light.svg" alt="무엇이 좋아졌나"></picture></h3>

- **스스로 돌아옵니다**\
  데스크톱 프로세스를 강제로 끝내도 약 1초 뒤 작업 표시줄과 아이콘이 돌아옵니다. 열어 둔 창은 그대로입니다.
- **키보드와 마우스가 손에 익은 대로**\
  Win 키만 눌러 시작 메뉴를 열고 바로 입력해 검색합니다. Alt+Tab과 Win+Tab은 실시간 미리 보기를 보여 주고, 파일은 바탕 화면으로 끌어다 놓을 수 있으며, 볼륨 키도 작동합니다.
- **막혀 있던 연결이 열렸습니다**\
  휴대폰과 파일을 양방향으로 복사하고, 네트워크·소리·블루투스 패널이 열리며, WSL을 오프라인에서도 켤 수 있습니다. 휴대폰과 블루투스는 가상 장치로 시험했습니다.
- **설치가 빠릅니다**\
  테스트 환경에서 USB로 전체 설치하는 데, ‘다음’을 누른 때부터 6분 41초가 걸렸습니다. 고를 것은 디스크 하나뿐입니다.
- **업스트림 변경을 합쳤습니다**\
  업스트림 커밋을 Arke에 1,291개, Argus에 302개 병합했습니다.
- **깔끔합니다**\
  Edge 브라우저도, 메일 앱도, 작업을 끊는 자동 업데이트도 없습니다. 무엇을 설치할지는 여러분이 정합니다. 앱이 웹 내용을 표시하는 데 필요한 WebView2는 남겨 두었습니다.

<p align="center"><a href="CHANGES.ko.md"><b>열 가지 큰 문제와 26가지 수정, 하나씩 보기</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-ko-dark.svg"><img width="846" src="docs/readme/install-ko-light.svg" alt="다운로드와 설치"></picture></h3>

<p align="center">최신 버전은 SV09입니다. 시스템 화면은 중국어 간체입니다.</p>

1. **파일 네 개 다운로드**\
   ISO 분할 파일 세 개와 결합 도구입니다. 파일 이름을 바꾸지 말고 NTFS 또는 exFAT 폴더 하나에 넣으세요. 다운로드 후에도 5 GB 이상 비워 두세요.
2. **Join-SV09.cmd 두 번 클릭**\
   분할 파일을 확인하고 ISO로 합친 뒤 SHA-256을 다시 확인합니다. Verified ISO가 보이면 끝입니다. ERROR가 나오면 창에 나온 안내를 따르세요. 관리자 권한은 필요 없습니다.
3. **ISO로 부팅하고 디스크 선택**\
   먼저 백업하고, 필요 없는 USB 드라이브는 뽑아 두세요. **인터넷도 끊어 두세요.** [네 단계](#safe)를 마칠 때까지 랜선을 뽑고 Wi-Fi에 연결하지 말고, 가상 머신은 네트워크 어댑터 연결을 끊으세요. 두 가지 방법 중 하나를 고르세요.
   - **가상 머신**: x64 UEFI 가상 머신을 만들고 ISO를 가상 DVD로 연결해 부팅합니다.
   - **PC**: 8~32GB USB 드라이브를 FAT32로 포맷합니다(안의 내용은 지워집니다). ISO를 두 번 클릭해 연 뒤 전부 선택해 USB로 복사합니다. 다시 시작해 부팅 메뉴에서 그 USB를 고릅니다.

테스트 환경에서 USB 설치는 ‘다음’을 누른 때부터 바탕 화면까지 6분 41초가 걸렸습니다.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Join-SV09.cmd"><b>Join-SV09.cmd</b></a></p>

합친 ISO: 4,939,122,688바이트

```text
05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3
```

[체크섬 목록](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SHA256SUMS-ISO.txt)

**설치 전에 알아 둘 것**

1. 이 미리 보기 빌드는 2027년 11월 1일에 만료되며, 없앨 수 없습니다.
2. 정품 인증은 여러분의 라이선스에 달려 있습니다. 이미지에 인증 도구는 없습니다.
3. 디스크와 파티션은 직접 고릅니다. 묻지 않고 포맷하지 않습니다. 듀얼 부팅은 시험하지 않았습니다. SSD가 목록에 없으면 “加载驱动程序”(드라이버 로드)를 눌러 Intel VMD 드라이버를 넣거나 BIOS에서 VMD를 끄세요.
4. 실제 PC에서 확인한 범위는 [테스트 현황](#testing)을 참고하세요.
5. Microsoft의 2011년 부팅 인증서를 해지한 PC에서는 이 설치 미디어로 부팅되지 않습니다. 먼저 펌웨어에서 보안 부팅을 꺼야 하며, 그만큼 보호가 약해집니다.
6. `DISM /RestoreHealth`나 복구 설치로 “고치지” 마세요. Microsoft 원본 셸로 되돌아갈 수 있습니다. `sfc /scannow`는 늘 복구하지 못한 파일이 있다고 나오므로 손상 여부를 판단할 수 없습니다. 시스템 업데이트 설치는 시험하지 않았습니다.
7. [열 가지 큰 문제](NOTES.ko.md#ten) 중 아홉 가지가 검증을 통과했습니다. 남은 하나인 만료일은 없앨 수 없습니다. 블루 스크린은 재현하지 못했고, 원인이 될 만한 것만 없앴습니다. 실제 Wi-Fi 카드는 시험하지 못했습니다.

[그 밖의 알려진 제한](CHANGES.ko.md#limits)

<br>

<a id="safe"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/safe-ko-dark.svg"><img width="846" src="docs/readme/safe-ko-light.svg" alt="인터넷에 연결하기 전 네 단계"></picture></h3>

설치 후 빈 암호의 Administrator로 자동 로그인합니다. 방화벽과 UAC는 기본으로 꺼져 있고, 기본 백신도 없습니다. 스위치는 모두 여러분에게 있습니다. 관리자 권한으로 터미널을 열고 아래대로 실행하세요.

> [!IMPORTANT]
> 시스템에 브라우저가 없습니다. 먼저 휴대폰으로 이 페이지를 열거나, 명령을 USB에 저장해 두세요.

1. **암호 설정**. Enter를 누른 뒤 새 암호를 두 번 입력합니다. 화면에는 표시되지 않습니다. 암호가 14자를 넘으면 한 번 더 묻습니다. Y를 누르세요.

   ```bat
   net user Administrator *
   ```

2. **자동 로그인 끄기**

   ```bat
   reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoAdminLogon /t REG_SZ /d 0 /f
   ```

3. **방화벽 켜기**

   ```bat
   netsh advfirewall set allprofiles state on
   ```

4. **UAC 켜고** 다시 시작

   ```bat
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableLUA /t REG_DWORD /d 1 /f
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableVirtualization /t REG_DWORD /d 1 /f
   sc.exe config luafv start= auto
   ```

다시 시작한 뒤에는 관리자 권한이 필요한 프로그램이 먼저 확인 창을 띄웁니다. 기본 제공 Administrator도 마찬가지입니다.

백신은 직접 골라 설치하세요.

**첫 브라우저 설치**

인터넷에 연결한 뒤 터미널에 아래 명령을 입력하세요. 시험에서 Firefox 162.0.2가 설치되었습니다. Microsoft Store도 작동하며, Opera가 설치되었습니다.

```bat
winget install Mozilla.Firefox -s winget
```

설치 상태를 확인하려면 [SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd)를 마우스 오른쪽 단추로 눌러 관리자 권한으로 실행하세요. 읽기만 하며, 결과는 중국어로 나옵니다. 네 단계를 마친 뒤 실행하면 두 줄에 “不对”(다름)가 나옵니다. 방금 켠 UAC 때문이며 고장이 아닙니다.

<br>

<a id="build"></a>

<h2 align="center">여러분도 Rust로 Windows 데스크톱을 다시 쓸 수 있습니다</h2>

[Arke 소스](source/Arke/workspace-explorer)와 [Argus 소스](source/Argus/argus-26100)부터 고쳐 보세요. Arke는 바탕 화면, 시작 메뉴, 작업 표시줄, 파일 관리자를 맡고 Argus는 작업 관리자를 맡습니다. 두 프로그램의 소스, 공용 라이브러리, 업스트림에 대한 전체 패치는 SV09 이미지의 프로그램에 해당합니다.

소스는 짧은 로컬 경로에 두세요. Rust와 Cargo 1.100.0(`x86_64-pc-windows-gnu`, 내장 `rust-lld.exe` 사용), MinGW-w64(WinLibs, GCC 16.2.0, msvcrt, r3)를 준비하고 `mingw64\bin`을 PATH에 추가하세요. 32비트 전달 프로그램에는 같은 버전의 `i686-pc-windows-msvc` 표준 라이브러리도 필요합니다. 처음 빌드할 때는 의존성을 내려받습니다. PowerShell 7에서 `tools`가 있는 소스 폴더(이 저장소의 `source`)로 이동한 뒤 다음 명령을 실행하세요.

```powershell
.\tools\Build-SV09.ps1 -Program Arke
.\tools\Build-SV09.ps1 -Program Argus
.\tools\Build-SV09.ps1 -Program Forwarders
```

이 스크립트는 프로그램만 빌드하며 설치하거나 시스템 파일을 바꾸지 않습니다. 먼저 가상 머신에서 시험해 보세요. 직접 설치 이미지를 만들려면 기본 Windows 이미지, 클라이언트 설치 미디어, 이미지 제작 도구를 따로 준비해야 합니다. `source/Image`에는 SV09 제작 과정, 응답 파일과 체크섬이 있습니다. 소스 패키지에는 Microsoft 설치 파일이 없으며, 명령 한 번으로 릴리스 ISO를 만들 수는 없습니다.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-Sources.zip"><b>소스 ZIP, 39.3 MB</b></a> &nbsp;·&nbsp; <a href="source/BUILD.md#ko">빌드 방법</a> &nbsp;·&nbsp; <a href="source/Image/README.md#ko">이미지를 만든 과정</a> &nbsp;·&nbsp; <a href="source/UPSTREAM.md">병합한 업스트림 커밋</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-ko-dark.svg"><img width="846" src="docs/readme/logs-ko-light.svg" alt="오류가 나면 먼저 기록하세요"></picture></h3>

<p align="center">WSL을 켤 때 오류가 나거나 Wi-Fi, 블루투스, 소리가 반응하지 않나요? 먼저 기록을 시작한 뒤 한 번 더 재현하세요.</p>

1. **기록 시작**\
   클라우드와 동기화되지 않는 로컬 폴더에 스크립트를 넣고 두 번 클릭하세요. 관리자 권한을 요청합니다. 거부해도 일부는 기록됩니다.
2. **한 번 더 재현**\
   녹색 “正在记录”(기록 중)이 보이면 문제를 재현하고 오류 화면을 몇 초간 그대로 두세요.
3. **Q를 눌러 중지**\
   ZIP 검증이 끝난 뒤 종료하거나 다시 시작하세요. 초록색 ZIP 줄이 저장 위치입니다.

> [!WARNING]
> **전체 ZIP은 본인만 보관하세요.**\
> 로그에 계정, 경로, 장치, 네트워크 식별 정보가 들어 있을 수 있습니다. `SV09_Log_*.zip`, 원본 이벤트, `.partial` 파일을 공개하지 마세요.

**[SV09-GetLogs.cmd 다운로드](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [스크립트 보기](SV09-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

<br>

<a id="report"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-ko-dark.svg"><img width="846" src="docs/readme/report-ko-light.svg" alt="문제를 알려 주세요"></picture></h3>

공개 제보에는 더 작은 도구를 씁니다. `Collect-SV09.cmd`를 두 번 클릭하고 Y를 누르면 바탕 화면에 `S2C-Logs-*.log`와 같은 이름의 ZIP이 생깁니다. 먼저 `.log`를 읽어 본 뒤, 시각과 순서를 적고 파일을 첨부란에 끌어 놓으세요. 끌어 놓는 순간 공개됩니다. 내용을 고쳤다면 고친 `.log`만 첨부하세요. 실제 PC에서의 결과를 특히 환영합니다.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/issues/new?template=ko.yml"><b>제보 작성</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd">Collect-SV09.cmd</a> &nbsp;·&nbsp; <a href="NOTES.ko.md">기술 노트와 열 가지 큰 문제</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/ko.html#contact">WeChat</a></p>

---

<sub><a href="https://github.com/Koimsurai/Arke">Koimsurai</a>, <a href="https://github.com/Ray-lea/Argus">Ray-lea</a>, WinRust 기여자(<a href="https://github.com/Lemxy/WinRust">Lemxy</a>, <a href="https://github.com/HuhDept/WinRust">HuhDept</a>), <a href="https://github.com/gelenmedya/rustyfiles">gelenmedya</a>에게 감사드립니다. Arke는 AGPL-3.0-only, Argus는 AGPL-3.0-or-later이며, WinRust와 rustyfiles에서 가져온 코드는 MIT를 유지합니다. 독립적인 커뮤니티 프로젝트이며, Microsoft와 업스트림 작성자는 참여하거나 보증하지 않았습니다. <a href="NOTICE.md">저작권과 라이선스</a></sub>
