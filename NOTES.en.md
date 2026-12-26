# RustWindows11 technical notes

Where RustWindows11 comes from, what Rust handles, how the image is made, how the ten big problems turned out, and what is still open. To install it, see the [README](README.en.md#install).

[中文](NOTES.md) · **English** · [한국어](NOTES.ko.md)

[Why I started with the desktop](#s2c-1) · [From Server to the desktop](#s2c-2) · [What Rust handles](#s2c-3) · [How the image is made](#s2c-4) · [Ten big problems](#ten) · [Known limits](#s2c-6) · [Maintaining RustWindows11 together](#s2c-7)

<a id="s2c-1"></a>

## Why I started with the desktop

I’m Chinese and live in South Korea. It’s an honor to share RustWindows11 with you. I’ve long believed it’s only a matter of time before more of Windows is rewritten in Rust. I wanted to contribute, so I started with a few things I do every day. I press the Windows key, look for a file, or open Task Manager to find out why my computer is slowing down. Those were the first tasks I wanted Rust to handle.

The developers of Arke, Argus, and WinRust have already laid much of the groundwork. I brought their projects together in one bootable Windows environment. I worked through how sign-in, app launchers, input methods, and system tools interact. I documented the build, tests, and remaining problems. I’d be glad to maintain these changes alongside the upstream developers. Questions, bug reports with steps to reproduce, and patches are welcome in Chinese, English, or Korean.

<a id="s2c-2"></a>

## From Server to the desktop

The project follows the **S2C** (Server to Client) approach. The starting point is the Simplified Chinese x64 edition of [Windows Server 2028 / vNext Preview 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034). It is converted to a desktop system and then given a desktop written in Rust.

The system reports itself as **Windows 11 IoT Enterprise · 29716.1001**. The kernel, drivers, Win32, Settings and Control Panel are still Windows. The documents come in Chinese, English and Korean. The system interface is Simplified Chinese.

This preview expires on **November 1, 2027**. Microsoft’s announcement says October 15, but the installed system reports November 1. The date comes from Microsoft’s signing certificate. We neither changed nor hid it. Activation depends on your own licence.

<a id="s2c-3"></a>

## What Rust handles

1. **Arke, desktop and files** [Koimsurai/Arke](https://github.com/Koimsurai/Arke) began as a file manager written with Rust and GPUI. It sits in the place of `Windows/explorer.exe`. S2C added the desktop, taskbar and Start menu. See the [shell code](source/Arke/workspace-explorer/crates/app/src/s2c_shell) and the [list of changes](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md) (in Chinese). The base is 0.14.1 plus 12 fixes from 0.14.2.
2. **Argus, Task Manager** [Ray-lea/Argus](https://github.com/Ray-lea/Argus) sits in the place of `Windows/System32/Taskmgr.exe`. The base is 0.9.2. The AI chat and MCP parts are removed. See the [list of changes](source/Argus/argus-26100/S2C-CHANGES.md) (in Chinese).
3. **WinRust and rustyfiles** Only single functions were taken and built into Arke. The WinRust code comes from [HuhDept/WinRust](https://github.com/HuhDept/WinRust). SV08 used [Lemxy/WinRust](https://github.com/Lemxy/WinRust). rustyfiles is by [gelenmedya](https://github.com/gelenmedya/rustyfiles).

If the desktop process is killed, Windows starts it again, and the taskbar and icons are back in about a second. The Win key alone is caught with a keyboard hook, because the kernel keeps that key and ordinary programs cannot register it.

<a id="s2c-4"></a>

## How the image is made

SV09 was made by changing the SV08 image offline and packing it again from scratch. What changed, what each answer file does and how everything was checked is in [How the image was made](source/Image/README.md#en). [BUILD.md](source/BUILD.md#en) explains how to build the programs.

1. The image has 125,751 paths. Compared with SV08, 1,586 differ, and each difference has a known reason.
2. `install.esd` is 4,006,529,776 bytes and fits on a FAT32 USB drive.
3. The whole ISO was read back, and all 981 files match their sources. The list is [SetupFiles.json](source/Image/SetupFiles.json).

This source and an original ISO are not enough to produce the same image.

<a id="ten"></a>

## Ten big problems

Nine passed testing. Number 1 is half done. The details are in [What changed](CHANGES.en.md#ten).

1. **The About page was hidden** The page is back. The expiry date, November 1, 2027, cannot be removed.
2. **“This PC → Properties” and Win+Pause** Passed. They open the classic System page.
3. **Answer files led to a blue screen or a broken setup** Five new virtual machines installed completely. The blue screen was never reproduced. We only removed its possible triggers.
4. **“Open with” for pictures went back to Paint** Passed, even after a cold start.
5. **Copying files to a phone** Passed in both directions, with a virtual phone. No real phone was connected.
6. **Turning on WSL failed with 0x800F0950** Passed. It can be turned on offline. No Linux distribution was installed.
7. **Bluetooth, Wi-Fi, network and volume panels** Passed. Bluetooth was tested with a virtual adapter. No real Wi-Fi card has been tested.
8. **The Win key alone opens Start** Passed, even after a cold start without touching the mouse.
9. **Red errors in the event log** Passed. luafv 7000 is gone. One SAM 12302 entry remains at first start, with no visible effect.
10. **Acceptance from scratch with the final ISO** All five new virtual machines passed.

<a id="s2c-6"></a>

## Known limits

The most important ones are here. The rest are in [What changed](CHANGES.en.md#limits).

1. After setup it signs in to Administrator with a blank password. The firewall and UAC are off, and there is no built-in antivirus. Do the [four steps before you go online](README.en.md#safe).
2. My own PC is the only physical machine I’ve used it on so far. It still needs extensive testing across more PC models and hardware. Dual boot and installing system updates have not been tried.
3. Do not “repair” it with `DISM /RestoreHealth` or a repair install, and do not judge its health by `sfc /scannow`.
4. A PC that has revoked Microsoft’s 2011 boot certificate will refuse to start this disc.

### Your first browser

There is no browser in the system. Once online, run `winget install Mozilla.Firefox -s winget` in a terminal as administrator. In our test it installed Firefox 162.0.2.

1. Without `-s winget`, it first asks you to accept the Microsoft Store terms.
2. Microsoft Store opens and installs apps. It installed Opera and Calculator. The Get button for Firefox was greyed out at the time, and we did not look into why.
3. WebView2, which apps use to show web content, is already there.

<a id="s2c-7"></a>

## Maintaining RustWindows11 together

<a id="getlogs"></a>

### The log tool

**[Download SV09-GetLogs.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [Read the script](SV09-GetLogs.cmd) · [Full steps](https://j0912hq7-labs.github.io/RustWindows11/en.html#getlogs)

Turning on WSL fails, or Wi-Fi, Bluetooth or sound does nothing? Start recording, then make it fail once more.

> [!WARNING]
> **Keep the full ZIP to yourself.**\
> The logs can contain accounts, paths, devices and network identifiers. Do not post `SV09_Log_*.zip`, raw events or `.partial` files.

1. **Start recording** Put the script in a local folder that no cloud drive syncs and double-click it. It asks for admin rights. If you decline, it still records part of it.
2. **Make it fail again** Wait for the green line “正在记录” (recording). Reproduce the problem and leave the error on screen for a few seconds. If you are connected remotely over Wi-Fi, stay connected.
3. **Stop** Go back to the window and press <kbd>Q</kbd> or <kbd>Enter</kbd>. Wait until the ZIP is verified before you shut down or restart. The green ZIP line shows where it was saved.

<details>
<summary>What it records, where it is saved, checksum</summary>

It records CBS, DISM, setup sessions, Windows events, WSL and virtualization status, drivers and changes of the wireless interface. It uploads nothing and repairs nothing.

It saves to the folder of the script first, then tries Desktop, `%LOCALAPPDATA%` and `%TEMP%`. Start with `00_README.txt` in the ZIP. For `0x800F0950`, see `00_WSL_error_index.txt`.

Windows PowerShell 5.1 · 51.46 KiB · SHA-256

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

</details>

### The summary for public reports

[Collect-SV09.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd) · [Write a report](https://github.com/j0912hq7-Labs/RustWindows11/issues/new?template=en.yml) · [Full steps](https://j0912hq7-labs.github.io/RustWindows11/en.html#report)

1. After reproducing the problem, double-click `Collect-SV09.cmd` and press Y. `S2C-Logs-*.log` and a ZIP with the same name appear on the desktop.
2. Read the `.log` first. Then write down the time and the steps and drag the ZIP into the attachment box. Anything you drop there is public. If you edited it, attach only the edited `.log`.

<details>
<summary>What it collects, and what to do if you never reach the desktop</summary>

It reads the build number and, for the last 24 hours, the 50 latest critical, error or warning events of the System, Application and Setup logs: time, level, ID, some sources and exception codes. In the Arke and Argus logs it only counts keywords. It uses no network and exports no raw messages, user paths or dumps.

If you never reach the desktop, write down the step where it stopped, the full error code and the hardware. Before Setup writes to the disk, its logs are in X:\Windows\Panther. After that they are in Windows\Panther on the target disk. Share only the relevant error code or a screenshot with private details covered.

</details>

### Check your installation

Right-click [SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd) and run it as administrator. It only reads and uses no network. Its output is in Chinese. Settings you changed are listed as “不对” (differs), which is not a fault. After the four steps you will see two such lines.

In a report, please give **the version (SV09), the hardware or virtual machine, the steps, and what you expected and saw**. Results from physical PCs are especially welcome. If you changed code, say whether it was in Arke, Argus or elsewhere, and how you tested it. Fixes that upstream could use are best split into small patches.

### Thanks

Thanks to Koimsurai, Ray-lea, Lemxy, HuhDept, gelenmedya and everyone who contributes to these projects. The interface also relies on [Zed GPUI](https://github.com/zed-industries/zed), [GPUI Component](https://github.com/longbridge/gpui-kit) and [AccessKit](https://github.com/AccessKit/accesskit). See [NOTICE](NOTICE.md) for licences and [UPSTREAM](source/UPSTREAM.md#en) for the upstream commits.
