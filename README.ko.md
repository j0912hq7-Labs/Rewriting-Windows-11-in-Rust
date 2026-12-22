<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/title-ko-dark.svg"><img width="846" src="docs/readme/title-ko-light.svg" alt="Windows 데스크톱을 Rust로 다시 썼습니다"></picture></h3>

<p align="center">S2C는 Rust 프로그램 Arke와 Argus를 Windows Server 미리 보기 빌드에 넣어 부팅 가능한 ISO로 만들었습니다. 폴더를 열고, Windows 키를 누르고, 프로세스를 확인할 때 Rust가 응답합니다.</p>

<p align="center"><a href="#install"><b>ISO 받기</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html">웹사이트</a> &nbsp;·&nbsp; <a href="source">소스 보기</a> &nbsp;·&nbsp; <a href="#getlogs">로그</a></p>

<p align="center"><a href="README.md">中文</a> · <a href="README.en.md">English</a> · <b>한국어</b></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/window-still.webp"><img width="100%" src="docs/readme/window.webp" alt="액체 금속이 창틀로 자라나고, 닫히는 순간 실제 S2C 데스크톱이 가장자리부터 켜집니다"></picture></a></p>

> [!CAUTION]
> **네트워크를 끊은 격리된 가상 머신에서만 사용하세요.**\
> 암호 없이 Administrator로 자동 로그인됩니다. UAC가 꺼져 있고 Windows Defender 기능 파일이 제거되어 있습니다. 바탕 화면에 들어온 사람은 누구나 관리자 권한을 얻을 수 있습니다.\
> 개인 파일을 넣거나 실제 계정으로 로그인하거나 폴더를 공유하지 마세요. 빈 가상 디스크 하나만 연결하세요.\
> 저장소의 WinPE 실험 스크립트는 디스크 0을 다시 분할하고 포맷합니다. 평소 쓰는 컴퓨터에서는 실행하지 마세요.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/parts-ko-dark.svg"><img width="846" src="docs/readme/parts-ko-light.svg" alt="Rust로 바뀐 부분"></picture></h3>

<p align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/parts-ko-still.webp"><img width="100%" src="docs/readme/parts-ko.webp" alt="파일 관리자 · 시작 메뉴 · 작업 표시줄 · 작업 관리자 · 설정은 그대로 Microsoft"></picture></p>

- **파일 관리자**: Arke가 explorer.exe 자리를 맡아 바탕 화면과 파일 창을 모두 담당합니다.
- **시작 메뉴**: 왼쪽에는 자주 쓰는 앱, 오른쪽에는 시스템 메뉴와 CPU, 메모리, 디스크, 네트워크 실시간 수치가 있습니다. 중국어 검색을 지원합니다.
- **작업 표시줄**: 이것도 Arke입니다. 알림 영역과 중국어·영어 입력 상태까지 표시합니다.
- **작업 관리자**: Argus가 Taskmgr.exe 자리를 맡습니다. 프로세스, 성능, 서비스, 시작 프로그램을 볼 수 있습니다.
- **설정은 그대로 Microsoft**: 커널, 드라이버, Win32, 제어판도 Windows 그대로입니다. 이 저장소에는 Microsoft 소스 코드가 없습니다.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-ko-dark.svg"><img width="846" src="docs/readme/shots-ko-light.svg" alt="설치하면 이런 화면입니다"></picture></h3>

<p align="center">스크린샷 12장 모두 SV08을 설치한 오프라인 가상 머신에서 찍었습니다. 시스템 화면은 중국어 간체입니다.</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#gallery"><img width="100%" src="docs/media/s04.webp" alt="Arke와 Argus를 함께 실행한 화면"></a></p>

| <img src="docs/media/s05.webp" alt="시작 메뉴와 Windows 설정"> | <img src="docs/media/s02.webp" alt="파일 홈과 작업 표시줄 메뉴"> |
| :---: | :---: |
| 시작 메뉴와 Windows 설정 | 파일 홈과 작업 표시줄 메뉴 |

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#gallery"><b>스크린샷 12장 모두 보기</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-ko-dark.svg"><img width="846" src="docs/readme/install-ko-light.svg" alt="가상 머신에 설치하는 세 단계"></picture></h3>

1. **파일 네 개 받기**\
   ISO 분할 파일 세 개와 병합 도구입니다. 파일 이름을 바꾸지 말고 같은 NTFS 또는 exFAT 폴더에 넣으세요. 받은 뒤에도 여유 공간이 5 GB 이상 필요합니다.
2. **Join-SV08.cmd 두 번 클릭**\
   분할 파일을 확인하고 합친 뒤 SHA-256을 다시 확인합니다. Verified ISO가 보이면 끝입니다. Python도 관리자 권한도 필요 없습니다.
3. **디스크로 부팅하기**\
   오프라인 x64 UEFI 가상 머신을 만들고 빈 가상 디스크 하나만 연결한 뒤 합친 ISO를 넣으세요. 안내가 나오면 아무 키나 누르고 빈 디스크가 맞는지 확인하세요. 설치가 끝나면 ISO를 꺼내고 디스크로 부팅하세요.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Join-SV08.cmd"><b>Join-SV08.cmd</b></a></p>

합친 ISO는 4,933,343,232바이트입니다

```text
8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07
```

[체크섬 목록](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SHA256SUMS-ISO.txt) · [설치 기록](source/Image/Evidence/Installed.json) · [부팅 테스트](docs/boot-test.png)

Microsoft가 공지한 이 미리 보기의 만료일은 2027년 10월 15일입니다. 정품 인증과 라이선스 조건은 직접 갖춰야 합니다. install.esd나 Sources.zip만으로는 가상 머신을 부팅할 수 없습니다.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/build-ko-dark.svg"><img width="846" src="docs/readme/build-ko-light.svg" alt="직접 빌드하기"></picture></h3>

소스에는 Arke, Argus, 입력기 연동 코드와 함께 파일 목록에서 전체 이미지를 다시 만든 기록이 들어 있습니다. 데스크톱 모듈 테스트는 통과 390건, 실패 0건, 제외 14건입니다. 완전한 이미지를 만들려면 같은 버전의 시스템 자료와 도구 모음도 필요합니다. 소스와 원본 ISO만으로는 부족합니다.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-Sources.zip"><b>소스 ZIP, 39.61 MB</b></a> &nbsp;·&nbsp; <a href="source/DesktopBuild/BUILD-Arke.md">Arke 빌드</a> &nbsp;·&nbsp; <a href="source/DesktopBuild/README.md">Argus 빌드</a> &nbsp;·&nbsp; <a href="source/Image/BUILD.md">이미지 제작 기록</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-ko-dark.svg"><img width="846" src="docs/readme/logs-ko-light.svg" alt="오류가 나면 먼저 기록하세요"></picture></h3>

<p align="center">WSL을 켤 때 0x800F0950이 뜨거나 Wi-Fi, 블루투스, 소리가 반응하지 않나요? 기록을 시작한 뒤 한 번 더 재현하세요.</p>

1. **기록 시작**\
   클라우드와 동기화되지 않는 로컬 폴더에 스크립트를 넣고 두 번 클릭하세요. 관리자 권한을 요청할 수 있으며, 거부해도 일부는 기록됩니다.
2. **한 번 더 재현**\
   초록색 “正在记录”(기록 중) 문구가 보이면 문제를 재현하고 오류 화면을 몇 초간 그대로 두세요.
3. **Q를 눌러 종료**\
   ZIP 확인이 끝난 뒤 재부팅하거나 종료하세요. 마지막 줄에 저장 위치가 나옵니다.

> [!WARNING]
> **전체 ZIP은 혼자만 보관하세요.**\
> 로그에는 계정, 경로, 장치, 네트워크 식별자가 들어 있을 수 있습니다. `SV08_Log_*.zip`, 원본 이벤트, `.partial` 파일을 공개적으로 올리지 마세요.

**[SV08-GetLogs.cmd 받기](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)** · [스크립트 보기](SV08-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-ko-dark.svg"><img width="846" src="docs/readme/report-ko-light.svg" alt="무엇이 잘못됐는지 알려 주세요"></picture></h3>

공개 제보에는 더 작은 도구를 씁니다. 문제가 생긴 가상 머신에서 `Collect-SV08.cmd`를 두 번 클릭하고 Y를 누르면 바탕 화면에 `S2C-Logs-*.log`와 같은 이름의 ZIP이 생깁니다. 먼저 `.log`를 읽어 보고, 시각과 재현 절차를 적은 다음 파일을 첨부란에 끌어 놓으세요. 놓는 순간 공개됩니다. 내용을 고쳤다면 고친 `.log`만 올리세요.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=ko.yml"><b>제보 작성하기</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd">Collect-SV08.cmd 받기</a> &nbsp;·&nbsp; <a href="NOTES.ko.md">기술 기록과 알려진 문제</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/ko.html#contact">WeChat</a></p>

---

<sub>Koimsurai, Ray-lea, Lemxy 그리고 각 프로젝트에 기여한 모든 분께 감사드립니다. Arke는 AGPL-3.0-only, Argus는 AGPL-3.0-or-later, WinRust 연동 코드는 MIT 라이선스를 따릅니다. 독립적인 커뮤니티 실험이며 Microsoft나 원작자가 만들거나 보증한 것이 아닙니다. <a href="NOTICE.md">저작권과 라이선스</a></sub>
