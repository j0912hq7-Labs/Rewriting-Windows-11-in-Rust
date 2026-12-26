<a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#desktop-os"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/alloy.png"><img width="100%" src="docs/readme/alloy.webp" alt="RustWindows11 — Windows 11 IoT Enterprise · 29716.1001 · Arke + Argus"></picture></a>

<p align="center">RustWindows11 turns a Windows Server preview into a Windows client system and rewrites the desktop and Task Manager in Rust. The kernel, drivers, Win32 and Settings still come from Windows.</p>

<p align="center">The showcase site features a real-time <b>Living Obsidian Liquid Metal · Non-Newtonian Fluid · Rare Metals</b> WebGL2 engine and a live <b><a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#desktop-os">Interactive RustWindows11 Web OS</a></b>.</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#desktop-os"><b>Launch Web OS</b></a> &nbsp;·&nbsp; <a href="#install"><b>Get the ISO</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/en.html">Website</a> &nbsp;·&nbsp; <a href="#build">Read the source</a> &nbsp;·&nbsp; <a href="CHANGES.en.md">What changed</a></p>

<p align="center"><a href="README.md">中文</a> · <b>English</b> · <a href="README.ko.md">한국어</a></p>

<a id="testing"></a>

**Testing status.** My own PC is the only physical machine I’ve used it on so far. It still needs extensive testing across more PC models and hardware. Please [share your results](#report).

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/how-en-dark.svg"><img width="846" src="docs/readme/how-en-light.svg" alt="How it is built"></picture></h3>

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/layers-en-dark.svg"><img width="100%" src="docs/readme/layers-en-light.svg" alt="System layers: a Rust desktop on top, Windows underneath"></picture></p>

<p align="center">The layer you touch every day is Rust now. Underneath, it is still Windows.</p>

- **Desktop, taskbar, Start menu, file manager**: Arke, in the place of explorer.exe.
- **Task Manager**: Argus, in the place of Taskmgr.exe.
- **Still Microsoft's**: the kernel, drivers, Win32, Settings and Control Panel. This repo contains no Microsoft source code.

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-en-dark.svg"><img width="846" src="docs/readme/shots-en-light.svg" alt="Real footage"></picture></h3>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/en.html"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/hero-still.webp"><img width="100%" src="docs/readme/hero.webp" alt="The RustWindows11 desktop showing the Start menu, taskbar and file windows written in Rust"></picture></a></p>

<p align="center"><img width="49%" src="docs/readme/demo-start.webp" alt="Tap Win to open Start, then just type"> <img width="49%" src="docs/readme/demo-switch.webp" alt="Switch windows with live previews"><br><sub>Tap Win to open Start, then just type &nbsp;·&nbsp; Switch windows with live previews</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-files.webp" alt="File windows"> <img width="49%" src="docs/readme/demo-tasks.webp" alt="Task Manager"><br><sub>File windows &nbsp;·&nbsp; Task Manager</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-recover.webp" alt="Kill the desktop and it is back in about a second"> <img width="49%" src="docs/readme/demo-firewall.webp" alt="Turn on the firewall with one command"><br><sub>Kill the desktop and it is back in about a second &nbsp;·&nbsp; Turn on the firewall with one command</sub></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#gallery"><b>Watch the full demo</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#desktop-os"><b>Try the Interactive Web OS</b></a></p>

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/better-en-dark.svg"><img width="846" src="docs/readme/better-en-light.svg" alt="What got better"></picture></h3>

- **It comes back on its own**\
  Kill the desktop process and the taskbar and icons are back in about a second. Your open windows stay open.
- **Keys and mouse do what you expect**\
  Tap Win to open Start and just type to search. Alt+Tab and Win+Tab show live previews, files drag to the desktop, and the volume keys work.
- **The connections are back**\
  Files copy both ways with a phone, the network, sound and Bluetooth panels open, and WSL can be turned on offline. Phone and Bluetooth were tested with virtual devices.
- **Quick to install**\
  In our test setup, a full install from a USB drive took 6 min 41 s, counted from the click on Next. The only question is which disk to use.
- **Upstream work merged in**\
  1,291 upstream commits merged into Arke, 302 into Argus.
- **Clean**\
  No Edge browser, no mail app, no automatic updates interrupting you. You decide what goes on it. WebView2 stays, because apps need it to show web content.

<p align="center"><a href="CHANGES.en.md"><b>The ten big problems and 26 fixes, one by one</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-en-dark.svg"><img width="846" src="docs/readme/install-en-light.svg" alt="Download and install"></picture></h3>

<p align="center">The latest is SV09. The system interface is in Simplified Chinese.</p>

1. **Download four files**\
   Three ISO parts and the joiner. Keep the filenames and put them in one NTFS or exFAT folder. Leave at least 5 GB free afterwards.
2. **Double-click Join-SV09.cmd**\
   It checks the parts, joins them and verifies the final SHA-256. Wait for Verified ISO. If you see ERROR, follow the message in the window. It needs no admin rights.
3. **Boot from the ISO and pick a disk**\
   Back up first, and unplug USB drives you do not need. **Go offline too**: unplug the network cable, stay off Wi-Fi, and disconnect the network adapter in a virtual machine, until the [four steps](#safe) are done. Two ways, your choice.
   - **Virtual machine**: create an x64 UEFI machine, mount the ISO and boot from the disc.
   - **PC**: format an 8 to 32 GB USB drive as FAT32, which erases it. Double-click the ISO to open it, select everything and copy it to the drive. Restart and choose that drive in the boot menu.

In our test setup, installing from USB took 6 min 41 s from the click on Next to the desktop.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Join-SV09.cmd"><b>Join-SV09.cmd</b></a></p>

The joined ISO is 4,939,122,688 bytes

```text
05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3
```

[Checksums](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SHA256SUMS-ISO.txt)

**Know before you install**

1. This preview expires on November 1, 2027, and that cannot be removed.
2. Activation depends on your own licence. The image contains no activation tool.
3. You choose the disk and partition yourself. Nothing is formatted silently. Dual boot has not been tried. If your SSD is not in the list, choose “Load driver” (“加载驱动程序”) and add Intel’s VMD driver, or turn VMD off in the BIOS.
4. For physical PC coverage, see the [testing status](#testing).
5. A PC that has revoked Microsoft’s 2011 boot certificate will refuse to start this disc. You would have to turn off Secure Boot in the firmware first, which lowers its protection.
6. Do not “repair” it with `DISM /RestoreHealth` or a repair install. They may bring back Microsoft’s own shell. `sfc /scannow` always reports files it cannot fix, so it cannot tell you whether the system is damaged. Installing system updates has not been tested.
7. Nine of the [ten big problems](NOTES.en.md#ten) passed testing. The expiry date is the one that cannot be removed. The blue screen was never reproduced; only its possible triggers were removed. No real Wi-Fi card has been tested.

[Other known limits](CHANGES.en.md#limits)

<br>

<a id="safe"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/safe-en-dark.svg"><img width="846" src="docs/readme/safe-en-light.svg" alt="Four steps before you go online"></picture></h3>

After setup it signs in to Administrator with a blank password. The firewall and UAC are off by default, and there is no built-in antivirus. The switches are yours: open a terminal as administrator and run these.

> [!IMPORTANT]
> There is no browser in the system. Open this page on your phone first, or save the commands to a USB drive.

1. **Set a password**. Press Enter, then type the new password twice. Nothing appears on the screen as you type. If the password is longer than 14 characters, it asks once more: press Y.

   ```bat
   net user Administrator *
   ```

2. **Turn off auto sign-in**

   ```bat
   reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoAdminLogon /t REG_SZ /d 0 /f
   ```

3. **Turn on the firewall**

   ```bat
   netsh advfirewall set allprofiles state on
   ```

4. **Turn on UAC**, then restart

   ```bat
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableLUA /t REG_DWORD /d 1 /f
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableVirtualization /t REG_DWORD /d 1 /f
   sc.exe config luafv start= auto
   ```

After the restart, programs that need admin rights ask first, even for the built-in Administrator.

Pick and install an antivirus of your own.

**Install your first browser**

Once you are online, run this in the terminal. In our test it installed Firefox 162.0.2. Microsoft Store works too: it installed Opera.

```bat
winget install Mozilla.Firefox -s winget
```

To check the installation, right-click [SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd) and run it as administrator. It only reads, and its output is in Chinese. If you run it after the four steps, two lines say “不对” (differs). That is the UAC you just turned on, not a fault.

<br>

<a id="build"></a>

<h2 align="center">You can rewrite the Windows desktop in Rust too</h2>

Start with the [Arke source](source/Arke/workspace-explorer) and the [Argus source](source/Argus/argus-26100). Arke handles the desktop, Start menu, taskbar and file manager. Argus handles Task Manager. The source, shared libraries and full patches against upstream correspond to the programs in the SV09 image.

Keep the source under a short local path. Use Rust and Cargo 1.100.0 (`x86_64-pc-windows-gnu` with its bundled `rust-lld.exe`) and MinGW-w64 (WinLibs, GCC 16.2.0, msvcrt, r3). Add `mingw64\bin` to PATH. The 32-bit forwarders also need the matching `i686-pc-windows-msvc` standard library. The first build downloads dependencies. Open PowerShell 7, go to the source directory that contains `tools` (`source` in this repository), and run the following commands.

```powershell
.\tools\Build-SV09.ps1 -Program Arke
.\tools\Build-SV09.ps1 -Program Argus
.\tools\Build-SV09.ps1 -Program Forwarders
```

The script builds the programs without installing them or replacing system files. Try them in a virtual machine first. To make your own installation image, supply your own Windows base image, client installation media and imaging tools. `source/Image` documents how SV09 was made and includes answer files and checksums. The source package does not include Microsoft’s installation files and does not provide a one-click build of the release ISO.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-Sources.zip"><b>Source ZIP, 39.3 MB</b></a> &nbsp;·&nbsp; <a href="source/BUILD.md#en">How to build</a> &nbsp;·&nbsp; <a href="source/Image/README.md#en">How the image was made</a> &nbsp;·&nbsp; <a href="source/UPSTREAM.md">Upstream commits</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-en-dark.svg"><img width="846" src="docs/readme/logs-en-light.svg" alt="When it fails, record it first"></picture></h3>

<p align="center">Turning on WSL fails, or Wi-Fi, Bluetooth or sound does nothing? Start recording, then make it fail once more.</p>

1. **Start recording**\
   Put the script in a local folder that no cloud drive syncs and double-click it. It asks for admin rights. If you decline, it still records part of it.
2. **Make it fail again**\
   Wait for the green line “正在记录” (recording). Reproduce the problem and leave the error on screen for a few seconds.
3. **Press Q to stop**\
   Wait until the ZIP is verified before you shut down or restart. The green ZIP line shows where it was saved.

> [!WARNING]
> **Keep the full ZIP to yourself.**\
> The logs can contain accounts, paths, devices and network identifiers. Do not post `SV09_Log_*.zip`, raw events or `.partial` files.

**[Download SV09-GetLogs.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [Read the script](SV09-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

<br>

<a id="report"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-en-dark.svg"><img width="846" src="docs/readme/report-en-light.svg" alt="Tell me what broke"></picture></h3>

Public reports use a smaller tool. Double-click `Collect-SV09.cmd` and press Y. `S2C-Logs-*.log` and a ZIP with the same name appear on the desktop. Read the `.log` first, then write down the time and the steps and drag the file into the attachment box. Anything you drop there is public. If you edited it, attach only the edited `.log`. Results from physical PCs are especially welcome.

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/issues/new?template=en.yml"><b>Write a report</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd">Collect-SV09.cmd</a> &nbsp;·&nbsp; <a href="NOTES.en.md">Technical notes and the ten big problems</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/en.html#contact">WeChat</a></p>

---

<sub>Thanks to <a href="https://github.com/Koimsurai/Arke">Koimsurai</a>, <a href="https://github.com/Ray-lea/Argus">Ray-lea</a>, the WinRust contributors (<a href="https://github.com/Lemxy/WinRust">Lemxy</a>, <a href="https://github.com/HuhDept/WinRust">HuhDept</a>) and <a href="https://github.com/gelenmedya/rustyfiles">gelenmedya</a>. Arke is AGPL-3.0-only, Argus is AGPL-3.0-or-later, and code taken from WinRust and rustyfiles stays under MIT. This is an independent community project. Microsoft and the upstream authors did not take part in it and do not endorse it. <a href="NOTICE.md">Copyright and licences</a></sub>
