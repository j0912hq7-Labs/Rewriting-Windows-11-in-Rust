# S2C · 29716.1001 / SV09

**Rust重写Win11 Rewriting-Windows-11-in-Rust · Rust로 Windows 11 다시 쓰기**

Independent integration by [j0912hq7-Labs](https://github.com/j0912hq7-Labs). This is a modified Windows desktop. Microsoft and the upstream authors did not take part in it and do not endorse it.

> [!CAUTION]
> 装好后用空密码的 Administrator 自动登录，防火墙和 UAC 关着，没有自带杀毒软件。[联网前，先做四步](README.md#safe)。\
> After setup it signs in to Administrator with a blank password. The firewall and UAC are off, and there is no built-in antivirus. Do the [four steps before you go online](README.en.md#safe).\
> 설치 후 빈 암호의 Administrator로 자동 로그인합니다. 방화벽과 UAC가 꺼져 있고 기본 백신이 없습니다. [인터넷에 연결하기 전 네 단계](README.ko.md#safe)를 먼저 하세요.

## Components and credits · 组成与署名 · 구성 요소와 출처

1. **Arke** © 2026 [Koimsurai](https://github.com/Koimsurai/Arke) · AGPL-3.0-only\
   Modified by S2C since 2026-12-19. Base: commit `06c1ea9fddf591f1c44345c741b1f3002e8a59bf`, one commit after 0.14.1, plus 12 fixes from 0.14.2. Added: desktop, taskbar, Start menu, notification area and system integration. The licence, notices and change list are in [source/Arke/workspace-explorer](source/Arke/workspace-explorer).
2. **Argus** © [Ray-lea and Argus contributors](https://github.com/Ray-lea/Argus) · AGPL-3.0-or-later\
   Modified by S2C. Base: commit `2eb16c73b31b26226ff003939a502355c1d247c9`, the third commit after 0.9.2. Added: the Task Manager entry points and 32-bit forwarding. Removed: AI chat and MCP. The licence, notices and change list are in [source/Argus/argus-26100](source/Argus/argus-26100).
3. **WinRust** © its contributors · used here under MIT\
   Single functions built into Arke, taken from [HuhDept/WinRust](https://github.com/HuhDept/WinRust). SV08 used [Lemxy/WinRust](https://github.com/Lemxy/WinRust). Licence: [WinRust](source/Arke/workspace-explorer/LICENSE-WinRust-MIT.txt).
4. **rustyfiles** © [gelenmedya](https://github.com/gelenmedya/rustyfiles) · MIT\
   Single functions built into Arke. Licence: [rustyfiles](source/Arke/workspace-explorer/LICENSE-rustyfiles-MIT.txt).
5. **PawnIO.Modules** © [namazso](https://github.com/namazso/PawnIO.Modules) · LGPL-2.1-or-later\
   Modules with their source and licence inside Argus.
6. **GPUI and components** [Zed](https://github.com/zed-industries/zed) and [GPUI Component](https://github.com/longbridge/gpui-kit), Apache-2.0. **Accessibility** [AccessKit](https://github.com/AccessKit/accesskit), MIT or Apache-2.0.

All other third-party components are listed in the notices of [Arke](source/Arke/workspace-explorer/THIRD_PARTY_NOTICES.md) and [Argus](source/Argus/argus-26100/THIRD-PARTY-NOTICES.txt). The exact upstream commits, our patches and the functions taken are in [source/UPSTREAM.md](source/UPSTREAM.md). No single licence covers this whole collection. The website uses subsets of Geist and Noto Sans SC/KR under the SIL Open Font License; the licence is in [docs/fonts/OFL.txt](docs/fonts/OFL.txt).

## Source for the ISO · ISO 的对应源码 · ISO의 소스

The complete corresponding source for Arke, Argus and their shared libraries, as modified for this ISO, is in [source](source) and in `S2C-29716.1001-SV09-Sources.zip` on the [release page](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv09-iso). If you pass the ISO on, pass the source on with it, as the AGPL requires.

把 ISO 交给别人时，请按 AGPL 的要求一起给出源码。\
ISO를 다른 사람에게 줄 때는 AGPL에 따라 소스도 함께 제공하세요.

## Windows

Windows, Windows Server and Microsoft product names belong to Microsoft. Windows binaries and other third-party material stay under their own terms. This project gives no Windows licence, product key, activation tool or extension of the preview period, and contains no Microsoft Windows source code.

Windows 和第三方材料各自适用原有许可。本项目不提供 Windows 授权、密钥、激活工具或延期。\
Windows와 타사 자료에는 각각의 조건이 적용됩니다. 이 프로젝트는 Windows 라이선스, 제품 키, 인증 도구, 기간 연장을 제공하지 않습니다.
