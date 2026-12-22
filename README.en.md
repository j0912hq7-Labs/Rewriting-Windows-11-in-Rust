<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/title-en-dark.svg"><img width="846" src="docs/readme/title-en-light.svg" alt="The Windows desktop, rewritten in Rust"></picture></h3>

<p align="center">S2C puts two Rust programs, Arke and Argus, into a Windows Server preview and packs the result into a bootable ISO. Open a folder, press the Windows key, check a process: Rust answers.</p>

<p align="center"><a href="#install"><b>Get the ISO</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html">Website</a> &nbsp;·&nbsp; <a href="source">Read the source</a> &nbsp;·&nbsp; <a href="#getlogs">Logs</a></p>

<p align="center"><a href="README.md">中文</a> · <b>English</b> · <a href="README.ko.md">한국어</a></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/window-still.webp"><img width="100%" src="docs/readme/window.webp" alt="Liquid metal grows into a window frame. As it closes, the real S2C desktop lights up from the edges inward"></picture></a></p>

> [!CAUTION]
> **Offline, isolated virtual machines only.**\
> Administrator signs in automatically with a blank password. UAC is off. The Windows Defender payload has been removed. Anyone who reaches the desktop can get admin rights.\
> Keep personal files, real accounts and shared folders out of it. Attach one blank virtual disk and nothing else.\
> The WinPE lab scripts in the repo repartition and format disk 0. Never run them on a computer you use.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/parts-en-dark.svg"><img width="846" src="docs/readme/parts-en-light.svg" alt="What is Rust now"></picture></h3>

<p align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/parts-en-still.webp"><img width="100%" src="docs/readme/parts-en.webp" alt="File manager · Start menu · Taskbar · Task manager · Settings is still Microsoft’s"></picture></p>

- **File manager**: Arke sits where explorer.exe was and runs both the desktop and the file windows.
- **Start menu**: Frequent apps on the left, system shortcuts on the right, with live readings for CPU, memory, disk and network. Chinese search works.
- **Taskbar**: Also Arke, including the notification area and the Chinese or English input state.
- **Task manager**: Argus sits where Taskmgr.exe was, with processes, performance, services and startup apps.
- **Settings is still Microsoft’s**: So are the kernel, drivers, Win32 and Control Panel. This repo contains no Microsoft source code.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-en-dark.svg"><img width="846" src="docs/readme/shots-en-light.svg" alt="This is what you get"></picture></h3>

<p align="center">Twelve screenshots, all from an offline virtual machine running SV08. The system interface is Simplified Chinese.</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html#gallery"><img width="100%" src="docs/media/s04.webp" alt="Arke and Argus side by side"></a></p>

| <img src="docs/media/s05.webp" alt="Start and Windows Settings"> | <img src="docs/media/s02.webp" alt="File home and taskbar menu"> |
| :---: | :---: |
| Start and Windows Settings | File home and taskbar menu |

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html#gallery"><b>All 12 screenshots</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-en-dark.svg"><img width="846" src="docs/readme/install-en-light.svg" alt="Into a virtual machine, in three steps"></picture></h3>

1. **Download four files**\
   Three ISO parts and the joiner. Keep the filenames and put them in one NTFS or exFAT folder. Leave at least 5 GB free afterwards.
2. **Double-click Join-SV08.cmd**\
   It checks the parts, joins them and verifies the final SHA-256. Wait for Verified ISO. It needs neither Python nor admin rights.
3. **Boot from the disc**\
   Create an offline x64 UEFI virtual machine with one blank virtual disk and mount the joined ISO. Press a key if prompted, then confirm the blank disk. Eject the ISO when setup finishes and boot from the disk.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Join-SV08.cmd"><b>Join-SV08.cmd</b></a></p>

The joined ISO is 4,933,343,232 bytes

```text
8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07
```

[Checksums](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SHA256SUMS-ISO.txt) · [Installation record](source/Image/Evidence/Installed.json) · [Boot test](docs/boot-test.png)

Microsoft lists October 15, 2027 as this preview’s expiry date. Activation and licensing are up to you. Neither the standalone install.esd nor Sources.zip will boot a virtual machine.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/build-en-dark.svg"><img width="846" src="docs/readme/build-en-light.svg" alt="Build your own"></picture></h3>

The source includes Arke, Argus and the input adapter, plus the record of how a full image was rebuilt from a file manifest. The desktop module’s tests stand at 390 passed, 0 failed, 14 ignored. A complete image also needs matching system material and a toolchain. The source and a stock ISO are not enough on their own.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-Sources.zip"><b>Source ZIP, 39.61 MB</b></a> &nbsp;·&nbsp; <a href="source/DesktopBuild/BUILD-Arke.md">Build Arke</a> &nbsp;·&nbsp; <a href="source/DesktopBuild/README.md">Build Argus</a> &nbsp;·&nbsp; <a href="source/Image/BUILD.md">Image build notes</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-en-dark.svg"><img width="846" src="docs/readme/logs-en-light.svg" alt="When it breaks, record it first"></picture></h3>

<p align="center">Seeing 0x800F0950 when you enable WSL? Wi-Fi, Bluetooth or sound not responding? Start recording, then make it fail once more.</p>

1. **Start recording**\
   Put the script in a local folder without cloud sync and double-click it. It may ask for admin rights. If you decline, it still collects part of the picture.
2. **Make it fail again**\
   When the green “正在记录” (recording) line appears, reproduce the problem and leave the error on screen for a few seconds.
3. **Press Q to stop**\
   Wait for the ZIP check to finish before you restart or shut down. The last line shows where the file is.

> [!WARNING]
> **Keep the full ZIP to yourself.**\
> Logs can contain accounts, paths, devices and network identifiers. Never upload `SV08_Log_*.zip`, raw events or `.partial` files in public.

**[Get SV08-GetLogs.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)** · [Read the script](SV08-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-en-dark.svg"><img width="846" src="docs/readme/report-en-light.svg" alt="Tell me what went wrong"></picture></h3>

Public reports use a smaller tool. In the affected virtual machine, double-click `Collect-SV08.cmd` and press Y. `S2C-Logs-*.log` and a matching ZIP appear on the desktop. Read the `.log` first, write down the time and the steps, then drop the file into the form. It becomes public the moment you drop it. If you edited the log, attach only the edited `.log`.

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=en.yml"><b>Write a report</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd">Get Collect-SV08.cmd</a> &nbsp;·&nbsp; <a href="NOTES.en.md">Technical notes and known issues</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html#contact">WeChat</a></p>

---

<sub>Thanks to Koimsurai, Ray-lea, Lemxy and everyone who contributes to these projects. Arke is AGPL-3.0-only, Argus is AGPL-3.0-or-later, and the WinRust adapter keeps its MIT license. This is an independent community experiment, neither made nor endorsed by Microsoft or the upstream authors. <a href="NOTICE.md">Copyright and licenses</a></sub>
