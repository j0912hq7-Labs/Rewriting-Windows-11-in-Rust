# S2C · 29716.1001 / SV08

**Rust重写Win11 Rewriting-Windows-11-in-Rust · Rust로 Windows 11 다시 쓰기**

Independent integration by [j0912hq7-a11y](https://github.com/j0912hq7-a11y). This is a modified Windows desktop experiment. Microsoft and the upstream maintainers have neither been listed as co-maintainers nor asked to endorse this build.

> [!CAUTION]
> 仅限断网的隔离虚拟机。Administrator 空密码自动登录，UAC 已关闭，Defender 功能负载已移除。WinPE 实验脚本会重新分区并格式化磁盘。  
> Use an offline, disposable VM. Administrator signs in automatically with a blank password. UAC is off and the Defender feature payload is removed. The WinPE lab scripts repartition and format disks.  
> 외부와 격리된 오프라인 가상 머신에서만 사용하세요. 암호 없이 Administrator로 자동 로그인합니다. UAC가 꺼져 있고 Defender 기능 파일이 제거되어 있습니다. WinPE 실험 스크립트는 디스크를 다시 분할하고 포맷합니다.

## Changes and credits · 修改与署名 · 변경 사항과 출처

| Component | Origin and terms | S2C changes in the 2026-12-21 snapshot |
|---|---|---|
| Arke 0.12.3 | © 2026 [Koimsurai](https://github.com/Koimsurai/Arke) · AGPL-3.0-only | Modified starting 2026-12-19. Desktop and session orchestration, Start, taskbar, notification area, IME state, native tool routing and Explorer integration. Preserve the Arke NOTICE, LICENSE, S2C_29716_MODIFICATIONS.md and THIRD_PARTY_NOTICES.md. |
| Argus 0.8.0 | [Ray-lea and Argus contributors](https://github.com/Ray-lea/Argus) · AGPL-3.0-or-later | Modified by S2C. Taskmgr entry points, launch compatibility, 32-bit forwarding and extension hosting. The 2026-12-20 changes remove AI and MCP integration and associated connection controls. Historical material can show upstream UI. |
| WinRust 0.8.3 | © 2026 [Lemxy](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) · MIT | Foreground input status handling adapted from `plugins/topbar/src/lang.rs` into Arke. The launcher is outside this integration. |
| PawnIO.Modules 0.2.11 | [namazso](https://github.com/namazso/PawnIO.Modules) · LGPL-2.1-or-later | Six modules with corresponding source and license in Argus. No PawnIO driver installer in the source archive. |
| GPUI and components | [Zed](https://github.com/zed-industries/zed) · [GPUI Component](https://github.com/longbridge/gpui-kit) · Apache-2.0 | Vendored UI code and local patches. See the respective manifests and notices for revisions. |
| Accessibility | [AccessKit](https://github.com/AccessKit/accesskit) · MIT OR Apache-2.0 | Patched Windows adapter included with Arke. |

Arke and Argus versions identify upstream reference points. Their exact starting Git commits are not established by the build archive. Preserve the individual notices, source and licenses with redistributed components. The source archive includes additional dependencies and test fixtures covered by their own terms. No single license is asserted for this entire collection.

Windows, Windows Server and Microsoft product names belong to Microsoft. Windows binaries, branding and other third-party material remain subject to their own terms. This project conveys no Windows activation, license key or extension of preview validity. Verify the terms applicable to your own use. The image is an independent conversion from a Server preview. It contains no Microsoft Windows source code.

Windows 及第三方材料各自适用原有许可。本项目不提供 Windows 授权、激活密钥或预览延期。请保留各组件随附的版权声明与许可。  
Windows 및 타사 자료에는 각각의 이용 조건이 적용됩니다. 이 프로젝트는 Windows 라이선스, 정품 인증 키 또는 미리 보기 기간 연장을 제공하지 않습니다. 구성 요소별 저작권 고지와 라이선스를 유지해 주세요.
