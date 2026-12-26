<a href="https://j0912hq7-labs.github.io/RustWindows11/#desktop-os"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/alloy.png"><img width="100%" src="docs/readme/alloy.webp" alt="RustWindows11 — Windows 11 IoT Enterprise · 29716.1001 · Arke + Argus"></picture></a>

<p align="center">RustWindows11 把 Windows Server 预览版转成客户端系统，再用 Rust 重写了桌面和任务管理器。内核、驱动、Win32 和系统设置仍是 Windows 的。</p>

<p align="center">官网已升级为 <b>活体黑曜液态金属 · 非牛顿流体 · 稀有金属</b> 实时渲染展示，并内置 <b><a href="https://j0912hq7-labs.github.io/RustWindows11/#desktop-os">可交互 RustWindows11 网页系统</a></b>。</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/#desktop-os"><b>体验交互系统</b></a> &nbsp;·&nbsp; <a href="#install"><b>下载 ISO</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/">项目官网</a> &nbsp;·&nbsp; <a href="#build">看源码</a> &nbsp;·&nbsp; <a href="CHANGES.md">更新说明</a></p>

<p align="center"><b>中文</b> · <a href="README.en.md">English</a> · <a href="README.ko.md">한국어</a></p>

<a id="testing"></a>

**测试状态**　真机上目前只在我自己的电脑上用过，还需要在更多机型和硬件上做大量测试。欢迎[分享使用结果](#report)。

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/how-zh-dark.svg"><img width="846" src="docs/readme/how-zh-light.svg" alt="怎么做到的"></picture></h3>

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/layers-zh-dark.svg"><img width="100%" src="docs/readme/layers-zh-light.svg" alt="系统分层：上面是 Rust 写的桌面，下面仍是 Windows"></picture></p>

<p align="center">你每天碰到的那一层，换成了 Rust。底下仍是 Windows。</p>

- **桌面、任务栏、开始菜单、文件管理器**：Arke，接在 explorer.exe 的位置。
- **任务管理器**：Argus，接在 Taskmgr.exe 的位置。
- **仍是微软的**：内核、驱动、Win32、设置和控制面板。这个仓库里没有微软的源码。

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-zh-dark.svg"><img width="846" src="docs/readme/shots-zh-light.svg" alt="实拍"></picture></h3>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/hero-still.webp"><img width="100%" src="docs/readme/hero.webp" alt="RustWindows11 的实际桌面，展示用 Rust 写的开始菜单、任务栏和文件窗口"></picture></a></p>

<p align="center"><img width="49%" src="docs/readme/demo-start.webp" alt="单按 Win 键就开，直接打字就搜"> <img width="49%" src="docs/readme/demo-switch.webp" alt="切换窗口，看得到实时画面"><br><sub>单按 Win 键就开，直接打字就搜 &nbsp;·&nbsp; 切换窗口，看得到实时画面</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-files.webp" alt="文件窗口"> <img width="49%" src="docs/readme/demo-tasks.webp" alt="任务管理器"><br><sub>文件窗口 &nbsp;·&nbsp; 任务管理器</sub></p>

<p align="center"><img width="49%" src="docs/readme/demo-recover.webp" alt="桌面被强行结束，约一秒后自己回来"> <img width="49%" src="docs/readme/demo-firewall.webp" alt="一条命令打开防火墙"><br><sub>桌面被强行结束，约一秒后自己回来 &nbsp;·&nbsp; 一条命令打开防火墙</sub></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/RustWindows11/#gallery"><b>看完整实拍演示</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/#desktop-os"><b>在网页端直接体验交互系统</b></a></p>

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/better-zh-dark.svg"><img width="846" src="docs/readme/better-zh-light.svg" alt="好在哪里"></picture></h3>

- **自己回来**\
  桌面程序被强行结束，约一秒后任务栏和图标自己回来，开着的窗口还在。
- **键盘鼠标都顺手**\
  单按 Win 键就开菜单，直接打字就搜。Alt+Tab 和 Win+Tab 有实时缩略图，文件能拖到桌面，音量键也管用。
- **该通的都通了**\
  手机能双向复制文件，网络、声音、蓝牙的面板都能打开，WSL 不联网也能启用。手机和蓝牙是用虚拟设备测的。
- **装得快**\
  在测试环境里，从 U 盘完整安装用了 6 分 41 秒，从点“下一步”算起。中间只要你选一次磁盘。
- **并入了上游更新**\
  Arke 并入 1291 个上游提交，Argus 并入 302 个。
- **干净**\
  没有 Edge 浏览器，没有邮件程序，也没有自动更新来打断你。装什么由你决定。应用显示网页要用的 WebView2 保留着。

<p align="center"><a href="CHANGES.md"><b>十大问题和 26 类修复，逐条看</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-zh-dark.svg"><img width="846" src="docs/readme/install-zh-light.svg" alt="下载和安装"></picture></h3>

<p align="center">最新的是 SV09。</p>

1. **下载四个文件**\
   三个 ISO 分卷，加一个合并工具。别改文件名，放进同一个 NTFS 或 exFAT 文件夹。下载完再留出至少 5 GB。
2. **双击 Join-SV09.cmd**\
   它会核对分卷、合成 ISO，再核对一次 SHA-256。看到 Verified ISO 就好了；出现 ERROR，就照窗口里的提示做。不需要管理员权限。
3. **从 ISO 启动，选一次磁盘**\
   装之前先备份，拔掉无关的 U 盘。**也先断网**：拔掉网线，别连 Wi-Fi，虚拟机断开网卡，做完[联网前四步](#safe)再连。两条路，任选一条。
   - **虚拟机**：新建一台 x64 UEFI 虚拟机，挂上 ISO，从光盘启动。
   - **电脑**：把一个 8 到 32 GB 的 U 盘格式化成 FAT32，里面的东西会清空。双击打开 ISO，全选复制到 U 盘。重启，从启动菜单选这个 U 盘。

在测试环境里，从点“下一步”算起，U 盘安装 6 分 41 秒到桌面。

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Join-SV09.cmd"><b>Join-SV09.cmd</b></a></p>

合并后的 ISO：4,939,122,688 字节

```text
05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3
```

[校验清单](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SHA256SUMS-ISO.txt)

**装之前要知道**

1. 这个预览版 2027 年 11 月 1 日到期，去不掉。
2. 激活取决于你自己的许可，镜像里没有激活工具。
3. 磁盘和分区由你自己选，不会静默格盘。没有试过双系统。看不到固态硬盘时，点“加载驱动程序”装英特尔 VMD 驱动，或在 BIOS 里关掉 VMD。
4. 真机使用范围见[测试状态](#testing)。
5. 停用了微软 2011 年启动证书的电脑，会拒绝启动这张盘。要先在固件里关掉安全启动，防护会因此弱一些。
6. 不要用 `DISM /RestoreHealth` 或修复安装去“修好”它，那可能把微软原版的外壳换回来。`sfc /scannow` 会一直报有文件无法修复，不能用它判断系统有没有坏。没有测过安装系统更新。
7. [十大问题](NOTES.md#ten)里九项验证通过，剩下的到期日去不掉。蓝屏没有复现出来，只去掉了可能的诱因。真 Wi-Fi 网卡没有测过。

[其余的已知情况](CHANGES.md#limits)

<br>

<a id="safe"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/safe-zh-dark.svg"><img width="846" src="docs/readme/safe-zh-light.svg" alt="联网前，先做四步"></picture></h3>

装好后会用空密码的 Administrator 自动登录，防火墙和 UAC 默认关着，也没有自带杀毒软件。开关都在你手里，用管理员身份打开命令行，照着做就行。

> [!IMPORTANT]
> 系统里没有浏览器。先用手机打开这一页，或把命令存进 U 盘。

1. **设密码**。回车后输入两次新密码，屏幕上不会显示。密码超过 14 位时，它会再问一次，按 Y 继续。

   ```bat
   net user Administrator *
   ```

2. **关自动登录**

   ```bat
   reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoAdminLogon /t REG_SZ /d 0 /f
   ```

3. **开防火墙**

   ```bat
   netsh advfirewall set allprofiles state on
   ```

4. **开 UAC**，然后重启

   ```bat
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableLUA /t REG_DWORD /d 1 /f
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableVirtualization /t REG_DWORD /d 1 /f
   sc.exe config luafv start= auto
   ```

重启后，需要管理员权限的程序会先弹确认框，内置的 Administrator 也一样。

杀毒软件请自己选一个装。

**装第一个浏览器**

联网以后，在命令行里输入下面这条。实测装上了 Firefox 162.0.2。微软商店也能用，实测装上了 Opera。

```bat
winget install Mozilla.Firefox -s winget
```

想看装得对不对，右键 [SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd)，以管理员身份运行。它只读取，不改东西。做完四步以后再跑，会有两行“不对”，那是你刚打开的 UAC，不算故障。

<br>

<a id="build"></a>

<h2 align="center">你也可以用 Rust 重写 Windows 桌面</h2>

可以从 [Arke 源码](source/Arke/workspace-explorer)和 [Argus 源码](source/Argus/argus-26100)开始改。Arke 负责桌面、开始菜单、任务栏和文件管理器，Argus 负责任务管理器。两者的源码、共用库和相对上游的完整补丁，都对应 SV09 镜像里的程序。

把源码放在较短的本地路径下。准备 Rust 和 Cargo 1.100.0（`x86_64-pc-windows-gnu`，用自带的 `rust-lld.exe`）、MinGW-w64（WinLibs，GCC 16.2.0，msvcrt，r3），把 `mingw64\bin` 加到 PATH。编译 32 位转发器还需要同版本的 `i686-pc-windows-msvc` 标准库。首次编译需要下载依赖。在 PowerShell 7 中进入包含 `tools` 的源码目录（仓库里的 `source`），再运行下面的命令。

```powershell
.\tools\Build-SV09.ps1 -Program Arke
.\tools\Build-SV09.ps1 -Program Argus
.\tools\Build-SV09.ps1 -Program Forwarders
```

脚本只编译程序，不会安装或替换系统文件。先在虚拟机里试。要做自己的安装镜像，还需要自备 Windows 基础镜像、客户端安装介质和制作工具。`source/Image` 记录了 SV09 的制作过程，提供应答文件和校验数据。源码包不含微软安装文件，也不能一键生成发布的 ISO。

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/S2C-29716.1001-SV09-Sources.zip"><b>源码 ZIP，39.3 MB</b></a> &nbsp;·&nbsp; <a href="source/BUILD.md#zh">怎样编译</a> &nbsp;·&nbsp; <a href="source/Image/README.md#zh">镜像怎样做的</a> &nbsp;·&nbsp; <a href="source/UPSTREAM.md">并入了哪些上游提交</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-zh-dark.svg"><img width="846" src="docs/readme/logs-zh-light.svg" alt="出错时，先录下来"></picture></h3>

<p align="center">启用 WSL 出错，或者 Wi-Fi、蓝牙、声音没反应？先开始记录，再让它错一次。</p>

1. **开始记录**\
   把脚本放进不同步云盘的本地文件夹，双击。它会要管理员权限，拒绝也能录到一部分。
2. **再错一次**\
   看到绿色的“正在记录”后，重现一次问题，让错误画面多停几秒。
3. **按 Q 停下**\
   等 ZIP 校验完再关机或重启。绿色的 ZIP 那一行就是保存位置。

> [!WARNING]
> **完整的 ZIP 只留在自己手里。**\
> 日志里可能有账号、路径、设备和网络标识。不要公开上传 `SV09_Log_*.zip`、原始事件或 `.partial` 文件。

**[下载 SV09-GetLogs.cmd](https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [看脚本](SV09-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

<br>

<a id="report"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-zh-dark.svg"><img width="846" src="docs/readme/report-zh-light.svg" alt="把问题告诉我"></picture></h3>

公开反馈用另一个小工具。双击 `Collect-SV09.cmd`，按 Y，桌面会出现 `S2C-Logs-*.log` 和同名 ZIP。先打开 `.log` 读一遍，再写下时间和步骤，把文件拖进附件框。拖进去就是公开的；改过内容的话，只传改过的 `.log`。真机结果尤其欢迎。

<p align="center"><a href="https://github.com/j0912hq7-Labs/RustWindows11/issues/new?template=zh.yml"><b>写一份报告</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/RustWindows11/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd">Collect-SV09.cmd</a> &nbsp;·&nbsp; <a href="NOTES.md">技术细节和十大问题</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/RustWindows11/#contact">WeChat</a></p>

---

<sub>感谢 <a href="https://github.com/Koimsurai/Arke">Koimsurai</a>、<a href="https://github.com/Ray-lea/Argus">Ray-lea</a>、WinRust 的贡献者（<a href="https://github.com/Lemxy/WinRust">Lemxy</a>、<a href="https://github.com/HuhDept/WinRust">HuhDept</a>）和 <a href="https://github.com/gelenmedya/rustyfiles">gelenmedya</a>。Arke 用 AGPL-3.0-only，Argus 用 AGPL-3.0-or-later，取自 WinRust 和 rustyfiles 的代码保留 MIT。这是独立的社区项目，微软和上游作者没有参与，也没有为它背书。 <a href="NOTICE.md">版权与许可</a></sub>
