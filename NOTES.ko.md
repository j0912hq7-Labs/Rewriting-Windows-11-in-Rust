# 기술 노트

S2C의 출발점, Rust가 맡은 부분, 이미지를 만드는 방법, 열 가지 큰 문제의 결과와 남은 문제를 정리했습니다. 설치 방법은 [README](README.ko.md#install)에 있습니다.

[中文](NOTES.md) · [English](NOTES.en.md) · **한국어**

[데스크톱부터 시작한 이유](#s2c-1) · [서버에서 데스크톱으로](#s2c-2) · [Rust가 맡은 부분](#s2c-3) · [이미지를 만드는 방법](#s2c-4) · [열 가지 큰 문제](#ten) · [알려진 제한](#s2c-6) · [함께 유지·보수하기](#s2c-7)

<a id="s2c-1"></a>

## 데스크톱부터 시작한 이유

저는 한국에 사는 중국인입니다. 이곳에서 여러분께 S2C를 소개하게 되어 영광입니다. 언젠가는 Windows의 더 많은 부분이 Rust로 다시 쓰일 거라고 늘 생각해 왔습니다. 저도 그 과정에 힘을 보태고 싶어 매일 반복하는 일부터 시작했습니다. Windows 키를 누르고, 파일을 찾고, 컴퓨터가 왜 느려졌는지 알아보려고 작업 관리자를 엽니다. 제가 Rust에 가장 먼저 맡겨 보고 싶었던 일들입니다.

Arke, Argus, WinRust 개발자들이 이미 탄탄한 토대를 마련해 주셨습니다. 저는 이 세 프로젝트를 하나의 부팅 가능한 Windows 환경에 통합하고, 로그인부터 프로그램 실행, 입력기, 시스템 도구까지 서로 잘 맞물려 작동하도록 조정했습니다. 빌드 방법과 테스트 범위, 아직 문제가 생길 수 있는 부분도 함께 공개합니다. 앞으로도 원 프로젝트 개발자들과 함께 이 변경 사항을 유지·보수하고 싶습니다. 중국어, 영어, 한국어로 질문을 남겨 주시거나 문제를 재현하고 패치를 보내 주시면 감사하겠습니다.

<a id="s2c-2"></a>

## 서버에서 데스크톱으로

이 프로젝트에서 **S2C**는 Server to Client를 뜻합니다. 중국어 간체 x64 [Windows Server 2028 / vNext Preview 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034)을 데스크톱 시스템으로 바꾸고, Rust로 만든 데스크톱을 얹었습니다.

시스템은 **Windows 11 IoT Enterprise · 29716.1001**로 표시됩니다. 커널, 드라이버, Win32, 설정, 제어판은 그대로 Windows의 것입니다. 문서는 중국어, 영어, 한국어로 제공하고 시스템 화면은 중국어 간체입니다.

이 미리 보기 빌드는 **2027년 11월 1일**에 만료됩니다. Microsoft 공지에는 10월 15일로 되어 있지만 설치한 시스템에서는 11월 1일로 나옵니다. 날짜는 Microsoft의 서명 인증서에서 오며, 바꾸지도 숨기지도 않았습니다. 정품 인증은 여러분의 라이선스에 달려 있습니다.

<a id="s2c-3"></a>

## Rust가 맡은 부분

1. **Arke, 데스크톱과 파일** [Koimsurai/Arke](https://github.com/Koimsurai/Arke)는 원래 Rust와 GPUI로 만든 파일 관리자이며 `Windows/explorer.exe` 자리를 맡습니다. 바탕 화면, 작업 표시줄, 시작 메뉴는 S2C가 더한 부분입니다. [셸 코드](source/Arke/workspace-explorer/crates/app/src/s2c_shell)와 [변경 사항](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md)(중국어)을 보세요. 0.14.1을 바탕으로 0.14.2의 수정 12개를 더했습니다.
2. **Argus, 작업 관리자** [Ray-lea/Argus](https://github.com/Ray-lea/Argus)가 `Windows/System32/Taskmgr.exe` 자리를 맡습니다. 바탕은 0.9.2입니다. AI 대화와 MCP는 뺐습니다. [변경 사항](source/Argus/argus-26100/S2C-CHANGES.md)(중국어)을 보세요.
3. **WinRust와 rustyfiles** 함수 몇 개만 가져와 Arke에 넣었습니다. WinRust 코드는 [HuhDept/WinRust](https://github.com/HuhDept/WinRust)에서 가져왔고, SV08은 [Lemxy/WinRust](https://github.com/Lemxy/WinRust)를 썼습니다. rustyfiles의 작성자는 [gelenmedya](https://github.com/gelenmedya/rustyfiles)입니다.

데스크톱 프로세스를 강제로 끝내면 Windows가 다시 시작해 약 1초 뒤 작업 표시줄과 아이콘이 돌아옵니다. Win 키는 시스템 커널이 쥐고 있어 일반 프로그램이 등록할 수 없으므로 키보드 후크로 받습니다.

<a id="s2c-4"></a>

## 이미지를 만드는 방법

SV09는 SV08 이미지를 오프라인에서 고친 뒤 처음부터 다시 묶었습니다. 무엇을 바꿨는지, 응답 파일 두 개가 각각 무엇을 맡는지, 어떻게 확인했는지는 [이미지를 만든 과정](source/Image/README.md#ko)에 있습니다. 프로그램 빌드 방법은 [BUILD.md](source/BUILD.md#ko)에 있습니다.

1. 이미지에는 경로가 125,751개 있습니다. SV08과 비교해 1,586곳이 다르며 모두 이유가 있습니다.
2. `install.esd`는 4,006,529,776바이트로 FAT32 USB에 들어갑니다.
3. ISO 전체를 다시 읽어 파일 981개가 원본과 같은지 확인했습니다. 목록은 [SetupFiles.json](source/Image/SetupFiles.json)입니다.

이 소스와 원본 ISO만으로는 같은 이미지를 만들 수 없습니다.

<a id="ten"></a>

## 열 가지 큰 문제

아홉 가지가 검증을 통과했습니다. 1번은 절반만 해결했습니다. 자세한 내용은 [변경 내용](CHANGES.ko.md#ten)에 있습니다.

1. **‘시스템 정보’ 페이지가 숨겨져 있던 문제** 페이지를 되살렸습니다. 2027년 11월 1일 만료일은 없앨 수 없습니다.
2. **‘내 PC → 속성’과 Win+Pause** 통과. 예전 시스템 페이지를 엽니다.
3. **무인 설치 파일로 인한 블루 스크린이나 설치 중단** 새 가상 머신 다섯 대에서 설치가 끝났습니다. 블루 스크린은 재현하지 못했고, 원인이 될 만한 것만 없앴습니다.
4. **그림의 ‘연결 프로그램’이 그림판으로 돌아가던 문제** 통과. 콜드 부팅 뒤에도 그대로였습니다.
5. **휴대폰으로 파일 복사** 양방향 모두 통과. 가상 휴대폰으로 시험했고 실제 휴대폰은 연결해 보지 않았습니다.
6. **WSL을 켤 때 나던 0x800F0950** 통과. 오프라인에서 켜집니다. Linux 배포판은 설치하지 않았습니다.
7. **블루투스, Wi-Fi, 네트워크, 볼륨 패널** 통과. 블루투스는 가상 어댑터로 시험했고, 실제 Wi-Fi 카드는 시험하지 못했습니다.
8. **Win 키만 눌러 시작 메뉴 열기** 통과. 콜드 부팅 후 마우스를 건드리지 않아도 됩니다.
9. **이벤트 로그의 빨간 오류** 통과. luafv 7000이 사라졌습니다. 첫 부팅에 SAM 12302가 한 건 남지만 영향은 보이지 않았습니다.
10. **최종 ISO로 처음부터 검증** 통과. 다섯 대 모두 가상 머신이며 실제 PC는 없었습니다.

<a id="s2c-6"></a>

## 알려진 제한

가장 중요한 것만 적었습니다. 나머지는 [변경 내용](CHANGES.ko.md#limits)에 있습니다.

1. 설치 후 빈 암호의 Administrator로 자동 로그인합니다. 방화벽과 UAC가 꺼져 있고 기본 백신이 없습니다. [인터넷에 연결하기 전 네 단계](README.ko.md#safe)를 먼저 하세요.
2. 실제 PC에 설치해 보지 않았습니다. 듀얼 부팅과 시스템 업데이트 설치도 시험하지 않았습니다.
3. `DISM /RestoreHealth`나 복구 설치로 “고치지” 말고, `sfc /scannow` 결과로 손상 여부를 판단하지 마세요.
4. Microsoft의 2011년 부팅 인증서를 해지한 PC에서는 이 디스크로 부팅이 거부됩니다.

### 첫 브라우저

시스템에 브라우저가 없습니다. 인터넷에 연결한 뒤 관리자 터미널에 `winget install Mozilla.Firefox -s winget`을 입력하세요. 시험에서 Firefox 162.0.2가 설치되었습니다.

1. `-s winget`을 빼면 먼저 Microsoft Store 약관에 동의할지 묻습니다.
2. Microsoft Store도 열리고 앱을 설치할 수 있습니다. Opera와 계산기를 설치했습니다. 당시 스토어의 Firefox는 ‘다운로드’ 단추가 회색이었고 원인은 조사하지 않았습니다.
3. 앱이 웹 내용을 표시할 때 쓰는 WebView2는 이미 들어 있습니다.

<a id="s2c-7"></a>

## 함께 유지·보수하기

<a id="getlogs"></a>

### 로그 도구

**[SV09-GetLogs.cmd 다운로드](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [스크립트 보기](SV09-GetLogs.cmd) · [전체 안내](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#getlogs)

WSL을 켤 때 오류가 나거나 Wi-Fi, 블루투스, 소리가 반응하지 않나요? 먼저 기록을 시작한 뒤 한 번 더 재현하세요.

> [!WARNING]
> **전체 ZIP은 본인만 보관하세요.**\
> 로그에 계정, 경로, 장치, 네트워크 식별 정보가 들어 있을 수 있습니다. `SV09_Log_*.zip`, 원본 이벤트, `.partial` 파일을 공개하지 마세요.

1. **기록 시작** 클라우드와 동기화되지 않는 로컬 폴더에 스크립트를 넣고 두 번 클릭하세요. 관리자 권한을 요청합니다. 거부해도 일부는 기록됩니다.
2. **한 번 더 재현** 녹색 “正在记录”(기록 중)이 보이면 문제를 재현하고 오류 화면을 몇 초간 그대로 두세요. Wi-Fi로 원격 접속 중이라면 연결을 끊지 마세요.
3. **중지** 창으로 돌아가 <kbd>Q</kbd> 또는 <kbd>Enter</kbd>를 누르세요. ZIP 검증이 끝난 뒤 종료하거나 다시 시작하세요. 초록색 ZIP 줄이 저장 위치입니다.

<details>
<summary>기록 내용, 저장 위치, 체크섬</summary>

CBS, DISM, 설치 세션, Windows 이벤트, WSL과 가상화 상태, 드라이버, 무선 인터페이스 변화를 기록합니다. 업로드하거나 시스템을 고치지 않습니다.

먼저 스크립트 폴더에 저장하고, 안 되면 바탕 화면, `%LOCALAPPDATA%`, `%TEMP%` 순으로 시도합니다. ZIP에서 `00_README.txt`를 먼저 보고, `0x800F0950`이라면 `00_WSL_error_index.txt`를 보세요.

Windows PowerShell 5.1 · 51.46 KiB · SHA-256

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

</details>

### 공개 제보용 요약

[Collect-SV09.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd) · [제보 작성](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=ko.yml) · [전체 안내](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#report)

1. 문제를 재현한 뒤 `Collect-SV09.cmd`를 두 번 클릭하고 Y를 누르세요. 바탕 화면에 `S2C-Logs-*.log`와 같은 이름의 ZIP이 생깁니다.
2. 먼저 `.log`를 읽어 본 뒤 시각과 순서를 적고 ZIP을 첨부란에 끌어 놓으세요. 끌어 놓는 순간 공개됩니다. 내용을 고쳤다면 고친 `.log`만 첨부하세요.

<details>
<summary>수집 내용, 바탕 화면에 들어가지 못할 때</summary>

빌드 번호와, 최근 24시간 동안 System, Application, Setup 채널마다 최근 위험, 오류, 경고 이벤트 50건의 시각, 수준, 번호, 일부 원본과 예외 코드를 읽습니다. Arke와 Argus 로그는 키워드 수만 셉니다. 인터넷을 쓰지 않으며 원문 메시지, 사용자 경로, 덤프는 내보내지 않습니다.

바탕 화면에 들어가지 못하면 멈춘 단계, 전체 오류 코드, 하드웨어를 적어 주세요. 설치 프로그램이 디스크에 쓰기 전에는 로그가 X:\Windows\Panther에, 그 뒤에는 대상 디스크의 Windows\Panther에 있습니다. 관련 오류 코드나 개인 정보를 가린 화면만 공유하세요.

</details>

### 설치 상태 확인

[SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd)를 마우스 오른쪽 단추로 눌러 관리자 권한으로 실행하세요. 읽기만 하며 인터넷을 쓰지 않습니다. 결과는 중국어로 나옵니다. 직접 바꾼 설정은 “不对”(다름)로 나오지만 고장이 아닙니다. 네 단계를 마친 뒤에는 이런 줄이 두 개 나옵니다.

제보에는 **버전(SV09), 하드웨어나 가상 머신, 순서, 예상한 결과와 실제 결과**를 적어 주세요. 실제 PC에서의 결과를 특히 환영합니다. 코드를 고쳤다면 Arke, Argus 또는 다른 곳 중 어디인지와 시험 방법을 적어 주세요. 업스트림에도 쓸모 있는 수정은 작은 패치로 나누어 함께 논의하면 좋겠습니다.

### 감사의 말

Koimsurai, Ray-lea, Lemxy, HuhDept, gelenmedya 그리고 각 프로젝트의 기여자께 감사드립니다. 화면은 [Zed GPUI](https://github.com/zed-industries/zed), [GPUI Component](https://github.com/longbridge/gpui-kit), [AccessKit](https://github.com/AccessKit/accesskit)도 사용합니다. 라이선스는 [NOTICE](NOTICE.md), 업스트림 커밋은 [UPSTREAM](source/UPSTREAM.md#ko)에 있습니다.
