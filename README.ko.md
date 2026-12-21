<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html"><img width="100%" src="docs/cover.svg" alt="Rust重写Win11 Rewriting-Windows-11-in-Rust"></a></p>

<p align="center"><a href="README.md">简体中文</a>　 · 　<a href="README.en.md">English</a>　 · 　<strong>한국어</strong></p>

<p align="center">Arke로 파일을 관리하고 Argus로 프로세스를 살펴보세요. S2C는 Windows Server 미리 보기 빌드에 두 Rust 앱을 통합한 데스크톱입니다.</p>

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso"><img src="docs/nav-ko-0.svg" width="148" alt="ISO 받기"></a>&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html"><img src="docs/nav-ko-1.svg" width="148" alt="웹사이트"></a>&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/tree/main/source"><img src="docs/nav-ko-2.svg" width="148" alt="소스 보기"></a>&nbsp; <a href="#getlogs"><img src="docs/nav-ko-logs.svg" width="148" alt="진단 도구"></a>&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=ko.yml"><img src="docs/nav-ko-3.svg" width="148" alt="문제 제보"></a></p>

> [!CAUTION]
> 격리된 오프라인 가상 머신 전용입니다. 암호 없이 Administrator로 자동 로그인되며 UAC가 꺼져 있고 Defender 기능 파일이 제거되어 있습니다.

## 가상 머신 설치　·　SV08

**가상 머신은 완성된 ISO로 부팅하세요. Sources.zip은 소스 및 빌드 기록이고 install.esd는 설치용 이미지입니다. 두 파일 모두 부팅 디스크로 쓸 수 없습니다.**

[ISO 001](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.001)　 · 　[ISO 002](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.002)　 · 　[ISO 003](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.003)　 · 　**[Join-SV08.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Join-SV08.cmd)**

1. ISO 분할 파일 3개와 병합 도구를 모두 받아 이름 그대로 같은 NTFS 또는 exFAT 폴더에 저장하세요. 다운로드 후 여유 공간이 5 GB 이상 필요합니다.
2. Windows에서 Join-SV08.cmd를 두 번 클릭하세요. 분할 파일을 검증하고 병합한 뒤 전체 SHA-256을 다시 확인합니다. Verified ISO가 표시될 때까지 기다리세요. Python이나 관리자 권한은 필요하지 않습니다.
3. 오프라인 x64 UEFI 가상 머신을 만들고 공유 폴더를 끈 뒤 빈 가상 디스크 하나만 연결하세요. 완성된 ISO를 가상 DVD에 넣고 부팅하세요. 키를 누르라는 안내가 나오면 아무 키나 누른 다음 빈 디스크를 선택하세요. 설치 후에는 ISO를 꺼내고 가상 디스크에서 부팅하세요.

<details>
<summary>체크섬과 설치 기록　·　SHA-256</summary>

`S2C_29716.1001_x64_zh-CN.iso`　 · 　4,933,343,232 B

```text
8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07
```

[부팅 테스트 화면](docs/boot-test.png)　오프라인 QEMU UEFI 가상 머신에서 이 ISO로 부팅해 Windows 11 설치 디스크 선택 화면을 확인했습니다. 이번에는 디스크를 연결하지 않아 목록이 비어 있으며 설치는 진행하지 않았습니다. 이전 설치 완료 기록은 별도로 제공합니다.

[SHA256SUMS-ISO.txt](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SHA256SUMS-ISO.txt)　 · 　[설치 기록](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/Image/Evidence/Installed.json)　 · 　[ESD ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08)

</details>

## 직접 빌드하기

이 소스로 비슷한 Windows 시스템을 직접 만들 수 있습니다. Arke, Argus와 입력기 연동 코드를 빌드한 뒤 제작 기록에 따라 사용 권한이 있는 Windows 이미지에 통합하세요. 같은 빌드의 Server 파일, v3 변환 중간 파일, 앱 패키지, 도구 모음과 의존성 캐시가 별도로 필요합니다. 소스 ZIP과 원본 ISO만으로는 동일한 SV08 이미지를 바로 재현할 수 없습니다.

**[소스 ZIP · 39.61 MB](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-Sources.zip)**　 · 　[Arke](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/DesktopBuild/BUILD-Arke.md)　 · 　[Argus](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/DesktopBuild/README.md)　 · 　[이미지 제작 기록](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/Image/BUILD.md)

[![Arke와 Argus 동시 실행](docs/media/04.png)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#gallery)

| [![시작 메뉴와 Windows 설정](docs/media/05.png)](docs/media/05.png) | [![파일 홈과 작업 표시줄 메뉴](docs/media/02.png)](docs/media/02.png) |
| :--- | :--- |
| **01**　시작 메뉴와 Windows 설정 | **02**　파일 홈과 작업 표시줄 메뉴 |

*네트워크가 차단된 가상 머신에서 촬영한 중국어 간체 데스크톱입니다.*　[스크린샷 12장 모두 보기 ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#gallery)

---

[동기](#s2c-1)　·　[기반](#s2c-2)　·　[구현](#s2c-3)　·　[빌드](#s2c-4)　·　[검증](#s2c-5)　·　[위험](#s2c-6)　·　[참여](#s2c-7)

<a id="s2c-1"></a>

## `01`　데스크톱부터 시작한 이유

저는 한국에 사는 중국인입니다. 이곳에서 여러분께 S2C를 소개하게 되어 영광입니다. 언젠가는 Windows의 더 많은 부분이 Rust로 다시 쓰일 거라고 늘 생각해 왔습니다. 저도 그 과정에 힘을 보태고 싶어 매일 반복하는 일부터 시작했습니다. Windows 키를 누르고, 파일을 찾고, 컴퓨터가 왜 느려졌는지 알아보려고 작업 관리자를 엽니다. 제가 Rust에 가장 먼저 맡겨 보고 싶었던 일들입니다.

Arke, Argus, WinRust 개발자들이 이미 탄탄한 토대를 마련해 주셨습니다. 저는 이 세 프로젝트를 하나의 부팅 가능한 Windows 환경에 통합하고, 로그인부터 프로그램 실행, 입력기, 시스템 도구까지 서로 잘 맞물려 작동하도록 조정했습니다. 빌드 방법과 테스트 범위, 아직 문제가 생길 수 있는 부분도 함께 공개합니다. 앞으로도 원 프로젝트 개발자들과 함께 이 변경 사항을 유지·보수하고 싶습니다. 중국어, 영어, 한국어로 질문을 남겨 주시거나 문제를 재현하고 패치를 보내 주시면 감사하겠습니다.

<a id="s2c-2"></a>

## `02`　서버에서 데스크톱으로

이 프로젝트에서 **S2C**는 Server to Client를 뜻합니다. [Windows Server 2028 / vNext Preview 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034)과 같은 빌드의 중국어 간체 x64 Datacenter OEMRET 에디션에서 [원본 install.wim의 인덱스 1](source/Image/workspace/S2C_R4/qa/schemeb/postuser/n8/sxs6/hv08/source.json)을 사용했습니다. 여기에 기존 v3 변환 작업에서 확보한 파일, B1 서버 역할 목록, 같은 빌드의 앱 리소스를 조합하고 Rust 데스크톱을 통합했습니다. N8은 이번 통합 작업을, SV08은 이번에 공개하는 시점의 스냅샷을 가리킵니다.

DISM은 완성된 이미지를 **Windows 11 IoT Enterprise · Client · 10.0.29716.1001**로 인식합니다. 커뮤니티에서 데스크톱용으로 변환한 중국어 간체 프리뷰 빌드입니다. 데스크톱 셸, 파일 관리, 시작 메뉴, 작업 표시줄, 작업 관리자는 Rust로 구현했습니다. 커널, 드라이버 모델, Win32, 설정, 제어판, 구성 요소 유지 관리는 여전히 Windows에 의존합니다. 프로젝트 문서는 중국어, 영어, 한국어로 제공하며 시스템 인터페이스는 주로 중국어 간체로 표시됩니다.

Microsoft가 원본 빌드 공지에 명시한 프리뷰 만료일은 **2027년 10월 15일**입니다. 변환 후에도 기존 유효 기간과 정품 인증 요건은 그대로 적용되며, 사용자는 해당 라이선스 조건을 충족해야 합니다. 이 저장소에는 S2C 통합 코드, 관련 오픈 소스 구성 요소, 빌드 기록을 공개합니다. Microsoft의 Windows 소스 코드는 포함되어 있지 않습니다.

<a id="s2c-3"></a>

## `03`　Rust가 맡은 부분

![Arke · Argus · WinRust / Windows Server 29716](docs/stack.svg)

### Arke · 데스크톱과 파일 관리

[Koimsurai / Arke 0.12.3](https://github.com/Koimsurai/Arke)는 원래 Rust와 GPUI로 만든 파일 관리자입니다. S2C에서는 Arke를 `Windows/explorer.exe`에 연결해 하나의 셸이 데스크톱, 두 열로 구성된 시작 메뉴, 작업 표시줄, 알림 영역, 파일 탐색기 창을 함께 관리하도록 했습니다. 구체적인 구현은 [셸 코드](source/Arke/workspace-explorer/crates/app/src/s2c_shell)와 [변경 사항](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md)에서 확인할 수 있습니다.

중국어 검색에 시스템 항목의 별칭을 추가하고 같은 프로그램을 가리키는 항목은 하나로 합쳤습니다. 디스크와 네트워크 사용량 수집은 메뉴를 처리하는 스레드에서 분리했습니다. 아이콘과 디렉터리 목록은 백그라운드에서 갱신하고, 유효하지 않은 포커스 요청은 취소합니다. 마우스 오른쪽 버튼 메뉴의 확장 명령은 별도 프로세스인 `rex-ext-host.exe`에서 비동기로 읽어 옵니다. 늦게 도착하는 명령은 ‘더 많은 옵션 표시’에서 볼 수 있습니다. 대기 시간을 줄이고 창이 뜻하지 않게 포커스를 가져가는 일을 막기 위한 설계입니다. 동일한 하드웨어에서 비교한 벤치마크 결과는 아직 없습니다.

### Argus · 작업 관리

[Ray-lea / Argus 0.8.0](https://github.com/Ray-lea/Argus)을 `Windows/System32/Taskmgr.exe`에 연결했습니다. 프로세스 탭에서는 Arke와 Argus를 함께 볼 수 있고, 다른 탭에서는 성능, 서비스, 시작 앱을 확인할 수 있습니다. [호환성 코드](source/Argus/argus-26100/src-gpui/src/s2c_shim.rs)는 실행 인수와 정책을 처리하고 필요할 때 대체 창을 띄웁니다. SysWOW64 아래의 두 프로그램은 32비트 앱에서 보낸 파일 관리 요청과 작업 관리 요청을 각각 해당 프로그램에 전달합니다.

이번 버전에서는 Argus의 AI 및 MCP 기능과 관련 연결 메뉴를 제거하고 내장 업데이트 메뉴에 대한 접근을 제한했습니다. 네트워크 통계와 센서 측정값은 권한, 장치, 드라이버에 따라 달라집니다. 소스 트리의 `argus-26100`은 이전부터 사용하던 디렉터리 이름이며, 이번 배포 버전은 29716.1001입니다.

### WinRust · 입력기 상태

[Lemxy / WinRust 0.8.3](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e)의 상단 표시줄 코드를 참고했습니다. S2C에서는 [입력 상태 감지 코드](source/WinRust/adapted/winrust_input.rs)를 Arke에 포함해 빌드했습니다. 활성 창이 바뀔 때마다 현재 중국어 입력 모드인지 영어 입력 모드인지 표시합니다. 입력 상태를 감지하는 부분만 가져왔으며 WinRust 런처 전체는 포함하지 않았습니다.

<a id="s2c-4"></a>

## `04`　이미지 구성과 빌드

### 기존 시스템 도구 유지

시작 메뉴와 Win+X 메뉴에서 Windows 기본 프로그램인 `OptionalFeatures.exe`를 바로 열 수 있습니다. 제어판과 설정에도 해당 메뉴가 남아 있습니다. 기능 목록에는 무선 네트워크, WOW64, .NET 4, PowerShell, PDF로 인쇄, XPS 뷰어 등이 활성화된 것으로 기록되어 있습니다. Hyper-V와 관리 도구는 기본적으로 꺼져 있으며, 필요할 때 켤 수 있도록 관련 구성 요소를 남겨 두었습니다. 기능 목록은 설정 상태를 보여 줍니다. 각 기능이 실제 하드웨어에서 제대로 작동하는지는 별도로 테스트해야 합니다.

### 파일 목록을 바탕으로 이미지 재구성

[빌드 기록](source/Image/BUILD.md)에는 일반 파일 항목 64,283개를 바탕으로 대상 이미지를 재구성한 과정이 담겨 있습니다. 이 중 61,740개는 새로 만든 Server 기준 이미지에서, 2,543개는 검증을 마친 데스크톱 변환용 파일에서 가져왔습니다. 패키징 과정에서 WinSxS 경로 162곳, 파일 권한, 하드 링크 30,205개 그룹을 확인했습니다. 폴더 속성에서는 공유 파일의 크기가 중복 집계되므로 WinSxS에 표시된 크기만큼 디스크 공간을 확보할 수 있다고 보기는 어렵습니다.

최종 WIM에는 파일 103,381개와 디렉터리 22,473개가 들어 있습니다. 단일 인덱스 ESD에는 64 MiB 단위의 LZMS 솔리드 압축을 적용했으며 최종 크기는 4,000,746,470바이트입니다. 패키징을 마친 뒤 주요 파일 18개를 다시 읽어 확인했습니다. [릴리스 매니페스트](source/Image/Release.json)에서 WIM, ESD, ISO 각각의 해시값을 대조할 수 있습니다. 압축 파일 크기만으로는 설치 후 디스크 사용량이나 실행 속도를 판단할 수 없습니다.

### 로컬 빌드 준비

릴리스 페이지에서 파일 이름에 **Sources**가 들어간 원본 ZIP을 내려받아 경로가 짧은 별도 디렉터리에 압축을 풉니다. 압축을 푼 최상위 디렉터리에서 Python 3.12와 PowerShell 7로 아래의 읽기 전용 검사를 실행하세요. Git으로 체크아웃하면 줄바꿈 문자가 바뀔 수 있으므로 검증할 때는 원본 ZIP을 기준으로 삼으세요.

```powershell
python -I -B -X utf8 check.py
python -I -B -X utf8 DesktopBuild/verify.py Arke
.\DesktopBuild\Build-Arke29716.ps1 -Mode Check
```

[Arke 빌드 가이드](source/DesktopBuild/BUILD-Arke.md)와 [Argus 및 관련 프로그램 빌드 가이드](source/DesktopBuild/README.md)에 Rust 1.100.1, x64 GNU 및 x86 MSVC 타깃, MinGW, LLD, 오프라인 빌드에 필요한 의존성이 정리되어 있습니다. 전체 이미지를 만들려면 사용 권한이 있는 시스템 원본, 이전 변환 단계의 산출물, 앱 패키지, 도구 모음도 필요합니다. 원본 ISO 한 장과 이 저장소만으로는 같은 이미지를 한 번에 재현할 수 없습니다. 현재 실행 중인 시스템 파일을 덮어쓰지 않도록 별도 사본에서 컴파일하세요.

<a id="s2c-5"></a>

## `05`　기록으로 확인할 수 있는 결과

| 범위 | 이번 버전의 기록 | 검증 범위와 한계 |
| --- | --- | --- |
| [최종 ISO](source/Image/Evidence/Installed.json) | UEFI 가상 머신에서 빈 가상 디스크를 설치 대상으로 직접 확인한 뒤 추가 입력 없이 1280 × 800 데스크톱에 진입하고 시작 메뉴에서 시스템을 종료했습니다. | 해당 ESD를 포함한 ISO의 설치 과정을 확인했습니다. |
| [Hyper-V](source/Image/Validation.md) | 최종 WIM으로 배포한 격리된 테스트 머신 두 대에 데이터 수집용 설정을 추가했습니다. DISM으로 기능을 켜자 8개 항목의 상태가 바뀌었고 Hyper-V 관리자가 정상적으로 응답했습니다. 보안 부팅을 켠 2세대 가상 머신 한 대가 두 차례 WinPE에 진입했습니다. | Windows 기능 창에서는 열기와 취소를 확인했습니다. 실제로 기능을 켜고 끌 때는 DISM을 사용했습니다. |
| [기능 해제 후 다시 시작](source/Image/Evidence/AfterRestart.json) | 다른 가상 머신에서 151개 항목의 상태가 모두 원래대로 돌아왔습니다. 43개는 활성화, 107개는 비활성화, 1개는 기능 파일이 제거된 상태였습니다. | 이 수치는 상태 복원 여부를 나타냅니다. 151개 기능이 모두 동작 테스트를 통과했다고 볼 수는 없습니다. |
| [Arke 데스크톱 모듈](source/DesktopBuild/BUILD-Arke.md) | 빌드 기록상 테스트 390건 통과, 0건 실패, 14건 제외입니다. | 이 결과는 해당 모듈에 한정됩니다. |

<a id="s2c-6"></a>

## `06`　알려진 문제와 위험

- **계정과 보안**　기본 제공 Administrator 계정에 암호 없이 자동으로 로그인합니다. UAC는 꺼져 있고 Windows Defender 기능 파일은 제거된 상태입니다. 데스크톱에 접근할 수 있는 사람은 누구나 관리자 권한을 얻을 수 있습니다. 네트워크를 차단하고 공유 폴더를 연결하지 않은 일회용 가상 머신에서만 사용하세요. 개인 자료를 넣거나 실제 계정으로 로그인하지 마세요.
- **디스크 작업**　WinPE 실험용 스크립트에는 디스크 0의 파티션을 나누고 포맷하는 명령이 들어 있습니다. 평소 사용하는 컴퓨터에서는 실행하지 마세요. 테스트할 때는 빈 가상 디스크만 연결하고 스냅샷을 보관하세요.
- **설정과 유지 관리**　정책에 따라 업데이트, 복구, 문제 해결, 보안 및 추천 관련 메뉴 일부가 숨겨져 있습니다. ‘정보’를 열면 시스템 페이지로 돌아갑니다. 버전은 Win+Pause 또는 ‘내 PC → 속성’에서 확인할 수 있습니다. 향후 누적 업데이트, 인플레이스 업그레이드 또는 복구 작업 후에도 셸이 유지될지는 보장할 수 없습니다.
- **남아 있는 서버 항목**　Windows 기본 기능 창에는 일부 Server 항목이 계속 표시됩니다. NFS 서버에는 서버 측 의존 구성 요소가 빠져 있습니다. Server-Shell과 Server-Core를 끄지 마세요. 가상 CPU가 필요한 확장 기능을 제공하지 않으면 Hyper-V 항목이 회색으로 표시될 수 있습니다.
- **추가 검증이 필요한 부분**　ESD 단독 배포, Microsoft Store의 온라인 다운로드, 실제 하드웨어의 그래픽 카드와 무선 네트워크 드라이버, 노트북 전원 관리, 다중 모니터 배율 설정은 추가 테스트가 필요합니다. Windows 키와 Ctrl+Esc의 동작, 권한 수준이 다른 창 사이의 포커스 전환에 대해서도 재현 기록이 더 필요합니다. 스크린샷의 메모리와 CPU 사용량은 한 시점의 수치여서 장기 성능을 판단하는 근거로 삼기 어렵습니다.

<a id="s2c-7"></a>

## `07`　함께 유지·보수하기

<a id="getlogs"></a>

[![로컬 진단 도구 · SV08-GetLogs.cmd · WSL, Wi-Fi, Bluetooth, Audio](docs/getlogs.svg)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#getlogs)

**[SV08-GetLogs.cmd 받기 ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)**　 · 　[코드 보기](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/SV08-GetLogs.cmd)　 · 　[자세한 안내 ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#getlogs)

WSL을 켤 때 0x800F0950 오류가 발생하거나 Wi-Fi, 블루투스, 소리 패널이 반응하지 않는다면 문제를 재현하기 전에 기록을 시작하세요.

> [!WARNING]
> **원본 ZIP은 로컬 진단용입니다**  
> 원본 로그에는 계정, 경로, 장치 및 무선 네트워크 식별자가 포함될 수 있습니다. 공개 이슈에 `SV08_Log_*.zip`, 원본 이벤트 또는 `.partial` 파일을 올리지 마세요. 확인한 오류 코드와 재현 절차만 공유하세요.

1. **기록 시작**　클라우드와 동기화되지 않는 로컬 폴더에서 스크립트를 두 번 클릭하세요. 관리자 권한을 요청할 수 있습니다. 거부해도 일부 정보는 수집됩니다.
2. **오류 재현**　녹색 “`正在记录`” 문구가 뜨면 오류를 한 번 재현하고 오류 화면을 몇 초간 유지하세요. Wi-Fi로 원격 접속 중이라면 연결을 유지하세요.
3. **종료 및 검증**　콘솔로 돌아가 <kbd>Q</kbd> 또는 <kbd>Enter</kbd>를 누르세요. ZIP 검증이 끝난 뒤 재부팅하거나 종료하세요. 최종 저장 경로는 콘솔에 표시됩니다.

<details>
<summary>수집 항목, 저장 위치 및 체크섬</summary>

CBS, DISM, 설치 세션, Windows 이벤트, WSL과 가상화 상태, 드라이버 및 무선 인터페이스 변화를 기록합니다. 파일을 자동으로 전송하거나 시스템을 복구하지 않습니다.

스크립트 폴더, 바탕 화면, `%LOCALAPPDATA%`, `%TEMP%` 순으로 저장할 위치를 찾습니다. 디스크 여유 공간을 확보하세요. 먼저 `00_README.txt`를 열고, `0x800F0950` 오류가 났다면 `00_WSL_error_index.txt`를 확인하세요.

Windows PowerShell 5.1　 · 　51.46 KiB　 · 　SHA-256

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

</details>

---

**공개 제보용 요약**　 · 　[Collect-SV08.cmd ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd)　 · 　[한국어로 제보 ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=ko.yml)　 · 　[자세한 안내](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#report)

1. 문제가 생긴 오프라인 가상 머신에서 오류를 재현하세요. Collect-SV08.cmd를 두 번 클릭하고 Y를 누르면 바탕 화면에 S2C-Logs-*.log와 같은 이름의 ZIP 파일이 생깁니다.
2. 먼저 .log를 열어 내용을 확인하세요. 전용 전송 디스크로 파일을 신뢰할 수 있는 기기에 옮기고 발생 시각과 재현 절차를 적어 주세요. ZIP 파일을 첨부란에 끌어 놓는 즉시 공개 업로드됩니다. 내용을 수정했다면 수정한 .log만 첨부하세요.

<details>
<summary>수집 범위와 설치 실패 시 제보 방법</summary>

Windows PowerShell로 빌드 번호와 최근 24시간 동안 System, Application, Setup에서 발생한 위험, 오류, 경고 이벤트를 채널당 최대 50건씩 요약합니다. UTC 시각, 수준, 이벤트 ID, 일부 원본과 예외 코드를 기록합니다. Arke와 Argus 로그는 파일별 마지막 500줄 이내에서 키워드만 집계합니다. 인터넷에 연결하지 않으며 원문, 사용자 경로, 덤프는 제외합니다. 압축에 실패하면 .log를 사용하세요.

바탕 화면에 진입할 수 없다면 설치가 멈춘 단계와 오류 코드 전체, 가상 머신 설정을 적어 주세요. 설치 프로그램이 디스크에 접근하기 전에는 X:\Windows\Panther, 그 뒤에는 대상 볼륨의 Windows\Panther를 확인하세요. 관련 오류 코드나 개인 정보를 가린 화면만 공유하고 폴더 전체나 메모리 덤프는 올리지 마세요.

</details>

[Issues](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues)에 **버전(SV08), 가상 머신 사양 또는 하드웨어 모델, 재현 절차, 예상 결과, 실제 동작**을 적고 개인을 식별할 수 있는 정보를 가린 스크린샷을 첨부해 주세요. 데스크톱 기능을 변경했다면 Arke, Argus, 입력기 연동 코드 중 어느 부분을 수정했는지와 테스트 방법을 함께 알려 주세요. 원 프로젝트에도 독립적으로 기여할 수 있는 수정은 작은 패치로 나눠 함께 논의하면 좋겠습니다.

Koimsurai, Ray-lea, Lemxy 그리고 각 프로젝트에 기여해 주신 모든 분께 감사드립니다. 사용자 인터페이스에는 [Zed GPUI](https://github.com/zed-industries/zed), [GPUI Component](https://github.com/longbridge/gpui-kit), [AccessKit](https://github.com/AccessKit/accesskit)도 사용했습니다. Argus에는 [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules)에 대응하는 소스 코드가 포함되어 있습니다. Arke는 AGPL-3.0-only, Argus는 AGPL-3.0-or-later를 따르며, WinRust에서 가져와 수정한 코드는 MIT 라이선스를 유지합니다. 명시한 업스트림 버전은 비교를 위한 참고 자료입니다. Arke와 Argus의 수정 작업을 어느 커밋에서 시작했는지는 정확히 확인되지 않았습니다. 자세한 내용은 [저작권, 수정 날짜 및 라이선스](NOTICE.md)를 참고하세요.


---

[![S2C · Community](docs/community.svg)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#contact)

**[GitHub Issues ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=ko.yml)**　 · 　[WeChat ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#contact)　 · 　[SV08 ISO ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso)
