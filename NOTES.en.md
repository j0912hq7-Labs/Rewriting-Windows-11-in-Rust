# Technical notes

Where S2C comes from, what Rust handles, how the image is put together, what was tested and what is still wrong. To install it, see the [README](README.en.md#install).

[中文](NOTES.md) · **English** · [한국어](NOTES.ko.md)

[Why I started with the desktop](#s2c-1) · [From Server to the desktop](#s2c-2) · [What Rust handles](#s2c-3) · [Image design and build process](#s2c-4) · [What the tests establish](#s2c-5) · [Known issues and risks](#s2c-6) · [Maintaining S2C together](#s2c-7)

<a id="s2c-1"></a>

## Why I started with the desktop

I’m Chinese and live in South Korea. It’s an honor to share S2C with you. I’ve long believed it’s only a matter of time before more of Windows is rewritten in Rust. I wanted to contribute, so I started with a few things I do every day. I press the Windows key, look for a file, or open Task Manager to find out why my computer is slowing down. Those were the first tasks I wanted Rust to handle.

The developers of Arke, Argus, and WinRust have already laid much of the groundwork. I brought their projects together in one bootable Windows environment. I worked through how sign-in, app launchers, input methods, and system tools interact. I documented the build, tests, and remaining problems. I’d be glad to maintain these changes alongside the upstream developers. Questions, bug reports with steps to reproduce, and patches are welcome in Chinese, English, or Korean.

<a id="s2c-2"></a>

## From Server to the desktop

**S2C** stands for Server to Client. The starting point was the Simplified Chinese x64 Datacenter OEMRET edition of [Windows Server 2028 / vNext Preview 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034), using [index 1 of the original install.wim](source/Image/workspace/S2C_R4/qa/schemeb/postuser/n8/sxs6/hv08/source.json). S2C combines that baseline with materials from the earlier v3 conversion, the B1 server role list, and app resources from the same build. It then adds the Rust desktop. N8 identifies this integration cycle. SV08 is the snapshot released here.

DISM identifies the image as **Windows 11 IoT Enterprise · Client · 10.0.29716.1001**. This is a community conversion of a Simplified Chinese preview build. Rust powers the desktop shell, file manager, Start menu, taskbar, and Task Manager. The kernel, driver model, Win32, Settings, Control Panel, and component servicing still rely on Windows. The project documentation is available in Chinese, English, and Korean. The system interface is primarily in Simplified Chinese.

Microsoft’s announcement lists **October 15, 2027** as the preview expiration date. The conversion preserves the original expiration date and activation requirements. You are responsible for meeting the applicable licensing terms. This repository contains the S2C integration code, the associated open-source components, and the build records. The archive excludes Microsoft’s Windows source code.

<a id="s2c-3"></a>

## What Rust handles

### Arke · Desktop and files

[Koimsurai / Arke 0.12.3](https://github.com/Koimsurai/Arke) started as a file manager built with Rust and GPUI. S2C integrates it at `Windows/explorer.exe` so one shell coordinates the desktop, two-column Start menu, taskbar, notification area, and file windows. The [shell code](source/Arke/workspace-explorer/crates/app/src/s2c_shell) and [modification notes](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md) document the implementation.

Chinese search recognizes additional names for system tools and groups entries that open the same program. Disk and network sampling run off the menu thread. Icons and directories refresh in the background, and the shell cancels stale focus requests. A separate process, `rex-ext-host.exe`, loads context menu extensions asynchronously. Commands that arrive late appear under “Show more options.” The goal is to reduce delays and prevent unexpected focus changes. We have no comparative benchmarks on identical hardware yet.

### Argus · Task management

S2C integrates [Ray-lea / Argus 0.8.0](https://github.com/Ray-lea/Argus) at `Windows/System32/Taskmgr.exe`. You can see Arke and Argus together on the Processes page and switch tabs to inspect performance, services, and startup apps. The [compatibility code](source/Argus/argus-26100/src-gpui/src/s2c_shim.rs) handles launch arguments, policies, and the fallback window. Two launchers in SysWOW64 forward file manager and Task Manager requests from 32-bit applications.

This build removes Argus’s AI, MCP, and related connection options and restricts access to its built-in updater. Network statistics and sensor readings depend on permissions, hardware, and drivers. The source directory retains the earlier name `argus-26100`. The release build is 29716.1001.

### WinRust · Input mode

The top bar in [Lemxy / WinRust 0.8.3](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) provided the reference implementation. S2C builds the [input mode adapter](source/WinRust/adapted/winrust_input.rs) into Arke to show whether the foreground window is accepting Chinese or English input. The integration is limited to mode detection. It leaves out the rest of the launcher.

<a id="s2c-4"></a>

## Image design and build process

### Keeping native tools accessible

Start and Win+X open the native `OptionalFeatures.exe` directly. Control Panel and Settings retain their own links to it. The feature table lists wireless networking, WOW64, .NET 4, PowerShell, Print to PDF, and XPS Viewer as enabled. Hyper-V and its management tools are off by default, with the components needed to enable them on demand. The table records configuration. Each feature still needs testing on physical hardware.

### Reassembling files from manifests

The [build notes](source/Image/BUILD.md) describe how the image was assembled from 64,283 regular file records. Of these, 61,740 came from the rebuilt Server baseline and 2,543 from verified desktop conversion materials. Packaging checks covered 162 WinSxS paths, file permissions, and 30,205 groups of hard links. Folder properties can count shared files more than once, so the size shown for WinSxS can overstate the space you could reclaim.

The final WIM contains 103,381 files and 22,473 directories. The single-index ESD uses solid LZMS compression with 64 MiB chunks and totals 4,000,746,470 bytes. The build process read back 18 key files after packaging. The [release manifest](source/Image/Release.json) lists separate hashes for the WIM, ESD, and ISO. Compressed size tells you little about installed disk usage or runtime performance.

### Building locally

Download the original ZIP with **Sources** in its name from the release page. Extract it to a dedicated directory with a short path. From the root of that directory, run these read-only checks using Python 3.12 and PowerShell 7. Use the original ZIP for verification because Git may change line endings during checkout.

```powershell
python -I -B -X utf8 check.py
python -I -B -X utf8 DesktopBuild/verify.py Arke
.\DesktopBuild\Build-Arke29716.ps1 -Mode Check
```

The [Arke build guide](source/DesktopBuild/BUILD-Arke.md) and [Argus and companion tools guide](source/DesktopBuild/README.md) cover Rust 1.100.1, the x64 GNU and x86 MSVC targets, MinGW, LLD, and offline dependencies. The full image also requires Windows materials you have permission to use, inputs from earlier conversions, application packages, and the build toolchain. An original ISO and this repository alone are insufficient to reproduce the same image in one step. Build in a separate copy to avoid overwriting files on your running system.

<a id="s2c-5"></a>

## What the tests establish

| Scope | Recorded result | Limits |
| --- | --- | --- |
| [Final ISO](source/Image/Evidence/Installed.json) | After manual confirmation of a blank virtual disk on a UEFI VM, setup reached a 1280 × 800 desktop without further input. The VM was then shut down from Start. | Covers installation from the ISO containing this ESD. |
| [Hyper-V](source/Image/Validation.md) | Two isolated VMs deployed from the final WIM used additional data collection settings. Enabling Hyper-V with DISM changed 8 feature states. Hyper-V Manager responded, and a Generation 2 guest with Secure Boot reached WinPE twice. | The Windows Features dialog was checked for accessibility and cancellation. DISM performed the actual changes. |
| [Restart after disabling Hyper-V](source/Image/Evidence/AfterRestart.json) | All 151 feature states on the second VM returned to baseline, with 43 enabled, 107 disabled, and 1 disabled with its payload removed. | This verifies state restoration. It does not establish that all 151 features work. |
| [Arke desktop module](source/DesktopBuild/BUILD-Arke.md) | The build record shows 390 tests passed, 0 failed, and 14 ignored. | These tests cover only the desktop module. |

<a id="s2c-6"></a>

## Known issues and risks

- **Accounts and protection**  
  The built-in Administrator signs in automatically with a blank password. UAC is off and the Windows Defender feature payload has been removed. Anyone with access to the desktop can obtain administrator privileges. Use only a disposable VM with networking disabled and no shared folders. Keep personal files off the VM and never sign in with real accounts.
- **Disk operations**  
  The WinPE lab scripts include commands that partition and format disk 0. Never run them on your everyday computer. Attach only a blank virtual disk for testing and keep a snapshot.
- **Settings and maintenance**  
  Policies hide some links to updates, recovery, troubleshooting, security, and recommendations. Opening About takes you back to the System page. Use Win+Pause or This PC → Properties to check the version. Future cumulative updates, in-place upgrades, and repairs may replace or break the shell.
- **Remaining server entries**  
  The native Windows Features dialog still lists some Server components. NFS Server lacks the required server-side dependencies. Leave Server-Shell and Server-Core enabled. Hyper-V may appear grayed out if the virtual CPU does not expose the necessary extensions.
- **Further testing**  
  We need more reports on standalone ESD deployment, online Store downloads, graphics and wireless drivers on physical hardware, laptop power management, and scaling across displays. Please also report focus changes involving the Windows key, Ctrl+Esc, or windows running at different privilege levels. CPU and memory readings in a screenshot capture a single moment and cannot establish long-term performance.

<a id="s2c-7"></a>

## Maintaining S2C together

<a id="getlogs"></a>

### The log tool

**[Download SV08-GetLogs.cmd ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)** · [View source](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/SV08-GetLogs.cmd) · [Full instructions ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html#getlogs)

Seeing 0x800F0950 when enabling WSL? Wi-Fi, Bluetooth or sound panel unresponsive? Start recording before you reproduce the issue.

> [!WARNING]
> **Keep the full ZIP private**  
> Raw logs can reveal accounts, paths, devices and network identifiers. Never attach `SV08_Log_*.zip`, raw events or `.partial` files to a public issue. Share only reviewed error codes and steps to reproduce.

1. **Start recording** Double-click the script in a local folder with cloud sync off. It may request admin rights. If you decline, it still collects a partial report.
2. **Reproduce once** Wait for the green “`正在记录`” message. Reproduce the issue and leave the error visible for a few seconds. Keep Wi-Fi connected if you rely on it for remote access.
3. **Stop and verify** Press <kbd>Q</kbd> or <kbd>Enter</kbd> in the console. Wait for ZIP verification to finish before restarting or shutting down. The console shows the final file path.

<details>
<summary>Contents, file location and checksum</summary>

The script captures CBS, DISM, setup sessions, Windows events, WSL and virtualization status, drivers and wireless interface changes. It does not upload files or repair Windows.

It tries the script folder first, then Desktop, `%LOCALAPPDATA%` and `%TEMP%`. Leave enough disk space. Start with `00_README.txt`. For `0x800F0950`, check `00_WSL_error_index.txt`.

Windows PowerShell 5.1 · 51.46 KiB · SHA-256

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

</details>

### The summary for public reports

[Collect-SV08.cmd ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd) · [Report a bug ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=en.yml) · [Full instructions](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/en.html#report)

1. Reproduce the problem in the offline VM. Double-click Collect-SV08.cmd there and press Y. Look on the desktop for S2C-Logs-*.log and a matching ZIP.
2. Read the .log first. Use a dedicated transfer disk to move the file to a trusted device. Describe when it happened and how to reproduce it. Dropping the ZIP into the form uploads it publicly right away. If you edited the log, attach only the edited .log.

<details>
<summary>What the tool collects and what to do if Setup stops</summary>

Windows PowerShell records the build number and summarizes up to 50 recent critical events, errors or warnings per channel from System, Application and Setup over the past 24 hours. The report lists UTC times, levels, event IDs and selected sources and exception codes. It counts keywords in up to 500 trailing lines per Arke and Argus log. It works offline and omits raw messages, user paths and dumps. Use the .log if compression fails.

If the desktop never opens, include the step that failed, the full error code and the VM configuration. Check X:\Windows\Panther before Setup can access the disk and Windows\Panther on the target volume afterward. Share only the relevant error code or a redacted screenshot. Keep full folders and memory dumps private.

</details>

When filing a report in [Issues](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues), include **SV08, your VM or hardware model, steps to reproduce, the expected result, and what actually happened**. Attach screenshots with identifying details removed. For desktop changes, tell us whether you modified Arke, Argus, or the input mode adapter, and explain how you tested the change. If a fix could also benefit an upstream project, please split it into a small patch so we can discuss it together.

### Thanks

Thank you to Koimsurai, Ray-lea, Lemxy, and everyone who contributes to these projects.

The interface also relies on [Zed GPUI](https://github.com/zed-industries/zed), [GPUI Component](https://github.com/longbridge/gpui-kit), and [AccessKit](https://github.com/AccessKit/accesskit). Argus includes the corresponding source code for [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules). Arke uses AGPL-3.0-only, Argus uses AGPL-3.0-or-later, and the WinRust adapter retains its MIT license. The upstream versions serve as reference points. We have yet to confirm the exact starting commits for Arke and Argus. See [copyright, modification dates, and licenses](NOTICE.md) for details.
