<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/title-zh-dark.svg"><img width="846" src="docs/readme/title-zh-light.svg" alt="Windows 桌面，用 Rust 重写"></picture></h3>

<p align="center">S2C 把 Arke 和 Argus 这两款 Rust 程序接进 Windows Server 预览版，做成一张能启动的 ISO。打开文件夹、按下 Windows 键、查看进程，接手的都是 Rust。</p>

<p align="center"><a href="#install"><b>下载 ISO</b></a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/">项目网站</a> &nbsp;·&nbsp; <a href="source">看源码</a> &nbsp;·&nbsp; <a href="#getlogs">日志</a></p>

<p align="center"><b>中文</b> · <a href="README.en.md">English</a> · <a href="README.ko.md">한국어</a></p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/window-still.webp"><img width="100%" src="docs/readme/window.webp" alt="液态金属从水面长成一扇窗，合拢后，S2C 的真实桌面从边缘向里亮起"></picture></a></p>

> [!CAUTION]
> **只能装在断网、隔离的虚拟机里。**\
> Administrator 会用空密码自动登录，UAC 关着，Windows Defender 的功能文件已经移除。能走到桌面的人，就能拿到管理员权限。\
> 不要放私人文件，不要登录真实账户，不要共享文件夹。只给虚拟机接一块空白虚拟硬盘。\
> 仓库里的 WinPE 实验脚本会给磁盘 0 重新分区并格式化。别在日常用的电脑上运行。

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/parts-zh-dark.svg"><img width="846" src="docs/readme/parts-zh-light.svg" alt="哪些换成了 Rust"></picture></h3>

<p align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/parts-zh-still.webp"><img width="100%" src="docs/readme/parts-zh.webp" alt="文件管理器 · 开始菜单 · 任务栏 · 任务管理器 · 设置，仍是微软的"></picture></p>

- **文件管理器**：Arke 接在 explorer.exe 的位置，桌面和文件窗口都归它管。
- **开始菜单**：左边是常用程序，右边是系统入口，还有处理器、内存、磁盘和网络的实时读数。能用中文搜索。
- **任务栏**：同样由 Arke 接手，包括通知区域和中英文输入状态。
- **任务管理器**：Argus 接在 Taskmgr.exe 的位置。进程、性能、服务和启动项都在里面。
- **设置，仍是微软的**：内核、驱动、Win32 和控制面板也还是 Windows 自己的。这个仓库里没有微软的源码。

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/shots-zh-dark.svg"><img width="846" src="docs/readme/shots-zh-light.svg" alt="装好以后的样子"></picture></h3>

<p align="center">12 张截图，都来自装好 SV08 的离线虚拟机。</p>

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/#gallery"><img width="100%" src="docs/media/s04.webp" alt="Arke 和 Argus 同时开着"></a></p>

| <img src="docs/media/s05.webp" alt="开始菜单和 Windows 设置"> | <img src="docs/media/s02.webp" alt="文件主页和任务栏菜单"> |
| :---: | :---: |
| 开始菜单和 Windows 设置 | 文件主页和任务栏菜单 |

<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/#gallery"><b>全部 12 张截图</b></a></p>

<br>

<a id="install"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/install-zh-dark.svg"><img width="846" src="docs/readme/install-zh-light.svg" alt="装进虚拟机，三步"></picture></h3>

1. **下载四个文件**\
   三个 ISO 分卷，加一个合并工具。别改文件名，放进同一个 NTFS 或 exFAT 文件夹。下载完再留出至少 5 GB。
2. **双击 Join-SV08.cmd**\
   它会核对分卷、合成 ISO，再核对一次 SHA-256。看到 Verified ISO 就好了。不需要 Python，也不需要管理员权限。
3. **从光盘启动**\
   新建一台断网的 x64 UEFI 虚拟机，只接一块空白虚拟硬盘，挂上合好的 ISO。提示按键时按任意键，确认目标盘是空白的那块。装完弹出 ISO，从硬盘启动。

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.001"><b>ISO 001</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.002"><b>ISO 002</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.003"><b>ISO 003</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Join-SV08.cmd"><b>Join-SV08.cmd</b></a></p>

合并后的 ISO：4,933,343,232 字节

```text
8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07
```

[校验清单](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SHA256SUMS-ISO.txt) · [安装记录](source/Image/Evidence/Installed.json) · [启动实测](docs/boot-test.png)

微软公告里这个预览版的到期日是 2027 年 10 月 15 日，激活和授权需要你自己满足。单独的 install.esd 和 Sources.zip 都不能用来启动虚拟机。

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/build-zh-dark.svg"><img width="846" src="docs/readme/build-zh-light.svg" alt="自己编一份"></picture></h3>

源码里有 Arke、Argus、输入法适配，也有从一份文件清单拼出整个镜像的记录。桌面模块的测试是 390 项通过、0 项失败、14 项忽略。要做出完整镜像，还得自备同版系统素材和工具链，只有源码和一张原版 ISO 是不够的。

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-Sources.zip"><b>源码 ZIP，39.61 MB</b></a> &nbsp;·&nbsp; <a href="source/DesktopBuild/BUILD-Arke.md">编译 Arke</a> &nbsp;·&nbsp; <a href="source/DesktopBuild/README.md">编译 Argus</a> &nbsp;·&nbsp; <a href="source/Image/BUILD.md">镜像构建记录</a></p>

<br>

<a id="getlogs"></a>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/logs-zh-dark.svg"><img width="846" src="docs/readme/logs-zh-light.svg" alt="出错时，先录下来"></picture></h3>

<p align="center">打开 WSL 报 0x800F0950，或者 Wi-Fi、蓝牙、声音没反应？先开始记录，再让它错一次。</p>

1. **开始记录**\
   把脚本放进不同步云盘的本地文件夹，双击。它可能会要管理员权限，拒绝也能录到一部分。
2. **再错一次**\
   看到绿色的“正在记录”后，重现一次问题，让错误画面多停几秒。
3. **按 Q 停下**\
   等 ZIP 校验完再关机或重启。窗口最后一行是保存位置。

> [!WARNING]
> **完整的 ZIP 只留在自己手里。**\
> 日志里可能有账号、路径、设备和网络标识。不要公开上传 `SV08_Log_*.zip`、原始事件或 `.partial` 文件。

**[下载 SV08-GetLogs.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)** · [看脚本](SV08-GetLogs.cmd) · Windows PowerShell 5.1 · 51.46 KiB

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

<br>

<h3 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/report-zh-dark.svg"><img width="846" src="docs/readme/report-zh-light.svg" alt="把问题告诉我"></picture></h3>

公开反馈用另一个小工具。在出问题的虚拟机里双击 `Collect-SV08.cmd`，按 Y，桌面会出现 `S2C-Logs-*.log` 和同名 ZIP。先打开 `.log` 读一遍，再写下时间和步骤，把文件拖进附件框。拖进去就是公开的；改过内容的话，只传改过的 `.log`。

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=zh.yml"><b>写一份报告</b></a> &nbsp;·&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd">下载 Collect-SV08.cmd</a> &nbsp;·&nbsp; <a href="NOTES.md">技术细节和已知问题</a> &nbsp;·&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/#contact">WeChat</a></p>

---

<sub>感谢 Koimsurai、Ray-lea、Lemxy 和各项目的贡献者。Arke 用 AGPL-3.0-only，Argus 用 AGPL-3.0-or-later，WinRust 适配保留 MIT。这是独立的社区实验，微软和上游作者没有参与，也没有为它背书。 <a href="NOTICE.md">版权与许可</a></sub>
