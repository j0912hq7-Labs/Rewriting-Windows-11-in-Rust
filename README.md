<p align="center"><a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html"><img width="100%" src="docs/cover.svg" alt="Rust重写Win11 Rewriting-Windows-11-in-Rust"></a></p>

<p align="center"><strong>简体中文</strong>　 · 　<a href="README.en.md">English</a>　 · 　<a href="README.ko.md">한국어</a></p>

<p align="center">用 Arke 管理文件，用 Argus 查看进程。S2C 把这两款 Rust 应用接入 Windows Server 预览版，做成了一个可安装的 Windows 桌面。</p>

<p align="center"><a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso"><img src="docs/nav-zh-0.svg" width="148" alt="下载 ISO"></a>&nbsp; <a href="https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html"><img src="docs/nav-zh-1.svg" width="148" alt="项目网站"></a>&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/tree/main/source"><img src="docs/nav-zh-2.svg" width="148" alt="浏览源码"></a>&nbsp; <a href="#getlogs"><img src="docs/nav-zh-logs.svg" width="148" alt="诊断工具"></a>&nbsp; <a href="https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=zh.yml"><img src="docs/nav-zh-3.svg" width="148" alt="报告问题"></a></p>

> [!CAUTION]
> 仅限断网隔离虚拟机。Administrator 空密码自动登录，UAC 关闭，Defender 功能负载已移除。

## 虚拟机安装　·　SV08

**虚拟机安装请用完整 ISO。Sources.zip 只含源代码和构建记录。单独的 install.esd 是安装映像，两者都不能当作启动光盘。**

[ISO 001](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.001)　 · 　[ISO 002](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.002)　 · 　[ISO 003](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-x64-zh-CN.iso.003)　 · 　**[Join-SV08.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Join-SV08.cmd)**

1. 下载全部三个 ISO 分卷和合并工具。保留原文件名，放在同一 NTFS 或 exFAT 文件夹。下载完后另留至少 5 GB 空间。
2. 在 Windows 中双击 Join-SV08.cmd。它会检查三卷、合并并再次核对 SHA-256。看到 Verified ISO 后就可以使用。不需要 Python 或管理员权限。
3. 新建断网的 x64 UEFI 虚拟机，关闭共享文件夹，只接入一块空白虚拟硬盘。把合并得到的 ISO 挂到虚拟光驱，从光驱启动，出现按键提示时按任意键，再确认空白目标盘。安装完成后弹出 ISO，从虚拟硬盘启动。

<details>
<summary>校验值与安装记录　·　SHA-256</summary>

`S2C_29716.1001_x64_zh-CN.iso`　 · 　4,933,343,232 B

```text
8ec647cf8bad7eaab47913bdc5e32cd133f4fa5d1f90fbc039598a4aff85fe07
```

[启动实测截图](docs/boot-test.png)　实测用 QEMU UEFI 从该 ISO 启动，进入了 Windows 11 安装选盘界面。本次未接硬盘，列表为空，未执行安装。此前从同一 ISO 完成安装的记录另列。

[SHA256SUMS-ISO.txt](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SHA256SUMS-ISO.txt)　 · 　[阅读安装记录](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/Image/Evidence/Installed.json)　 · 　[ESD ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08)

</details>

## 构建同类系统

你可以用这份源码构建自己的同类 Windows 系统。先编译 Arke、Argus 和输入法适配，再按构建记录，把它们集成到有权使用的 Windows 镜像中。还需另备同版 Server 素材、v3 转制中间文件、应用包、工具链与依赖缓存。仅凭源码 ZIP 和一张原版 ISO，无法一键复刻相同的 SV08 成品。

**[下载源码 ZIP · 39.61 MB](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/S2C-29716.1001-SV08-Sources.zip)**　 · 　[Arke](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/DesktopBuild/BUILD-Arke.md)　 · 　[Argus](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/DesktopBuild/README.md)　 · 　[镜像构建记录](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/source/Image/BUILD.md)

[![同屏运行的 Arke 与 Argus](docs/media/04.png)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#gallery)

| [![开始菜单与 Windows 设置](docs/media/05.png)](docs/media/05.png) | [![文件主页与任务栏菜单](docs/media/02.png)](docs/media/02.png) |
| :--- | :--- |
| **01**　开始菜单与 Windows 设置 | **02**　文件主页与任务栏菜单 |

*安装完成后的简体中文桌面。截图来自离线虚拟机。*　[查看全部 12 张截图 ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#gallery)

---

[缘起](#s2c-1)　·　[来源](#s2c-2)　·　[Rust 改动](#s2c-3)　·　[构建](#s2c-4)　·　[实测](#s2c-5)　·　[已知问题](#s2c-6)　·　[共建](#s2c-7)

<a id="s2c-1"></a>

## `01`　为什么从桌面开始

我是一名生活在韩国的中国人，很荣幸能在这里把 S2C 分享给大家。我一直觉得，用 Rust 重写 Windows 的更多部分是迟早的事。我也想出一份力，就从自己每天要做的几件事开始。按下 Windows 键，找一个文件，打开任务管理器看看电脑为什么变慢。这些动作，就是我想先用 Rust 接手的工作。

Arke、Argus 和 WinRust 的作者已经做了很多扎实的工作。我的贡献是把这些项目放进同一个可启动的 Windows 环境，解决登录、程序入口、输入法和系统工具之间的配合问题，再把怎么构建、测过什么、哪里还会出错一并公开。我愿意和上游开发者一起维护这些改动，也欢迎大家用中文、英文或韩文提出问题、复现故障和提交补丁。

<a id="s2c-2"></a>

## `02`　从 Server 到桌面

**S2C** 在这里指 Server to Client。原料是 [Windows Server 2028 / vNext Preview 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034) 同版简体中文 x64 Datacenter OEMRET，使用 [原始 install.wim 的索引 1](source/Image/workspace/S2C_R4/qa/schemeb/postuser/n8/sxs6/hv08/source.json)。项目将这一基线与既有的 v3 转制素材、B1 角色清单和同版应用资源组合，再接入 Rust 桌面。N8 是这一轮集成，SV08 是这次交付的快照。

DISM 将成品识别为 **Windows 11 IoT Enterprise · Client · 10.0.29716.1001**。这是社区转制的简体中文预览系统。Rust 覆盖桌面外壳、文件管理、开始菜单、任务栏和任务管理器。内核、驱动模型、Win32、设置、控制面板与组件维护仍依赖 Windows。中英韩三语覆盖项目文档，系统界面以简体中文为主。

微软在原版公告中列出的预览到期日为 **2027 年 10 月 15 日**。转制保留原有有效期和激活要求，使用者须自行满足对应的授权条件。这里公开的是 S2C 的集成代码、相关开源组件和构建记录，微软的 Windows 源码不在其中。

<a id="s2c-3"></a>

## `03`　Rust 接手了什么

![Arke · Argus · WinRust / Windows Server 29716](docs/stack.svg)

### Arke · 桌面与文件

[Koimsurai / Arke 0.12.3](https://github.com/Koimsurai/Arke) 原本是 Rust 与 GPUI 编写的文件管理器。S2C 把它接到 `Windows/explorer.exe`，由同一外壳协调桌面、双栏开始菜单、任务栏、通知区域和文件窗口。[外壳代码](source/Arke/workspace-explorer/crates/app/src/s2c_shell) 和 [修改说明](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md) 记录了具体实现。

中文搜索增加系统别名，合并指向同一程序的入口。磁盘和网络采样移出菜单线程，图标与目录在后台刷新，失效的焦点请求会取消。右键扩展通过独立的 `rex-ext-host.exe` 异步读取，较晚返回的命令进入“显示更多选项”。这些设计旨在减少等待和误抢焦点，尚无统一硬件上的对照跑分。

### Argus · 任务管理

[Ray-lea / Argus 0.8.0](https://github.com/Ray-lea/Argus) 接到 `Windows/System32/Taskmgr.exe`。在进程页可同时看到 Arke 和 Argus，切换标签还能查看性能、服务和启动项。[兼容代码](source/Argus/argus-26100/src-gpui/src/s2c_shim.rs) 处理启动参数、策略与回退窗口。SysWOW64 下的两个转发器分别接住 32 位程序发起的文件管理和任务管理请求。

这一版移除了 Argus 的 AI、MCP 和相关连接入口，限制内置更新入口。网络统计、传感器读数取决于权限、设备和驱动。源码目录里的 `argus-26100` 是沿用的目录名，交付版本为 29716.1001。

### WinRust · 输入法状态

[Lemxy / WinRust 0.8.3](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) 的顶栏代码提供了参考。S2C 把 [输入状态适配](source/WinRust/adapted/winrust_input.rs) 编进 Arke，跟随前台窗口显示中英文输入状态。集成范围仅限状态识别，未引入整套启动器。

<a id="s2c-4"></a>

## `04`　镜像取舍与构建

### 保留系统工具

开始菜单和 Win+X 直接打开原生 `OptionalFeatures.exe`。控制面板与设置仍提供对应入口。功能表记录了无线网络、WOW64、.NET 4、PowerShell、打印到 PDF 和 XPS 查看器等启用项。Hyper-V 与管理工具默认关闭，保留按需启用所需的组件。功能表反映配置状态，各项的实机表现仍须分别测试。

### 从清单重组文件

[构建记录](source/Image/BUILD.md) 说明了如何从 64,283 条普通文件记录重建目标。其中 61,740 条来自重新生成的 Server 基线，2,543 条来自核验过的桌面转制素材。打包时检查 162 处 WinSxS 路径、文件权限和 30,205 组硬链接。目录属性会重复统计共享文件，不能把 WinSxS 的显示大小直接算作可释放空间。

最终 WIM 含 103,381 个文件和 22,473 个目录。单索引 ESD 采用 64 MiB 分块的 LZMS 固实压缩，成品为 4,000,746,470 字节。封装后回读了 18 项关键文件。[发布清单](source/Image/Release.json) 可核对 WIM、ESD、ISO 的不同摘要。压缩包大小不代表安装后占用或运行速度。

### 本地构建入口

从发布页下载带有 **Sources** 字样的原始 ZIP，解压至较短的独立路径。在解压根目录使用 Python 3.12 和 PowerShell 7 执行以下只读检查。Git 检出时换行符可能发生变化，核验时以原始 ZIP 为准。

```powershell
python -I -B -X utf8 check.py
python -I -B -X utf8 DesktopBuild/verify.py Arke
.\DesktopBuild\Build-Arke29716.ps1 -Mode Check
```

[Arke 构建指南](source/DesktopBuild/BUILD-Arke.md) 和 [Argus 与配套程序](source/DesktopBuild/README.md) 列出了 Rust 1.100.1、x64 GNU 与 x86 MSVC 目标、MinGW、LLD 和离线依赖要求。完整镜像还依赖有使用权的系统材料、早期转制输入、应用包和工具链。仅凭一张原版 ISO 和本仓库无法一键重建相同镜像。请在独立副本里编译，避免覆盖正在运行的系统文件。

<a id="s2c-5"></a>

## `05`　哪些结果可以复核

| 范围 | 本版记录 | 结论边界 |
| --- | --- | --- |
| [成品 ISO](source/Image/Evidence/Installed.json) | 在 UEFI 空白虚拟盘上手动确认目标盘后，零额外输入进入 1280 × 800 桌面，再从开始菜单关机 | 覆盖含该 ESD 的 ISO 安装流程 |
| [Hyper-V](source/Image/Validation.md) | 两台由正式 WIM 部署的隔离机使用额外采集配置。DISM 启用后有 8 项状态改变，管理器响应，一台二代安全启动来宾两次进入 WinPE | 功能窗口验证了可访问和取消，开关实际由 DISM 执行 |
| [关闭后重启](source/Image/Evidence/AfterRestart.json) | 另一台虚拟机的 151 项状态全部回到基线，其中 43 项开启、107 项关闭、1 项负载移除 | 计数衡量状态复原，不能推断 151 项功能全部通过 |
| [Arke 桌面模块](source/DesktopBuild/BUILD-Arke.md) | 构建记录为 390 项通过，0 项失败，14 项忽略 | 测试范围限于该模块 |

<a id="s2c-6"></a>

## `06`　已知问题与风险

- **账户与防护**　内置 Administrator 空密码自动登录，UAC 关闭，Windows Defender 功能负载已移除。能够进入桌面的人可取得管理员权限。仅使用断网、无共享目录、可丢弃的虚拟机。切勿放入个人资料或登录真实账户。
- **磁盘操作**　WinPE 实验脚本包含对磁盘 0 的分区与格式化操作。不要在日常电脑上运行。准备测试时只挂载空白虚拟盘，并保留快照。
- **设置与维护**　部分更新、恢复、故障排除、安全及推荐入口按策略隐藏。“关于”会返回系统页，可用 Win+Pause 或“此电脑 → 属性”查询版本。未来累积更新、原位升级、修复后外壳保留情况均无保证。
- **服务器残留项**　原生功能窗口仍会列出部分 Server 名称。NFS 服务器缺少服务端依赖，不要关闭 Server-Shell 或 Server-Core。虚拟 CPU 未开放必要扩展时，Hyper-V 可能显示灰色。
- **待复测**　独立部署 ESD、商店联网下载、实体显卡与无线驱动、笔记本电源管理、多屏缩放，以及 Win 键、Ctrl+Esc 和跨权限窗口焦点切换仍需更多复现记录。图中某一时刻的内存和 CPU 读数不能代表长期性能。

<a id="s2c-7"></a>

## `07`　一起维护

<a id="getlogs"></a>

[![本地诊断工具 · SV08-GetLogs.cmd · WSL, Wi-Fi, Bluetooth, Audio](docs/getlogs.svg)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#getlogs)

**[下载 SV08-GetLogs.cmd ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/SV08-GetLogs.cmd)**　 · 　[查看脚本](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/blob/main/SV08-GetLogs.cmd)　 · 　[查看完整步骤 ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#getlogs)

启用 WSL 时遇到 0x800F0950，或 Wi-Fi、蓝牙、声音面板没有响应？先启动记录，再复现一次故障。

> [!WARNING]
> **完整 ZIP 仅供本地排查**  
> 日志可能含账号、路径、设备和网络标识。请勿公开上传 `SV08_Log_*.zip`、原始事件或 `.partial` 文件。公开反馈只写核对过的错误码与复现步骤。

1. **启动记录**　把脚本放在不参与云同步的本地文件夹，双击运行。可能会请求管理员权限，拒绝后仍会采集部分信息。
2. **复现一次**　等绿色“`正在记录`”出现，再复现一次问题，保留错误界面几秒。若正通过 Wi-Fi 远程操作，请保持连接。
3. **停止并校验**　回到脚本窗口按 <kbd>Q</kbd> 或 <kbd>回车</kbd>。待 ZIP 校验结束再关机或重启。保存路径以窗口最后的提示为准。

<details>
<summary>日志内容、保存位置与校验值</summary>

脚本记录 CBS、DISM、安装会话、Windows 事件、WSL 与虚拟化状态、驱动和无线接口变化。它不会自动上传，也不会修复系统。

优先保存到脚本所在目录，其次是桌面、`%LOCALAPPDATA%` 和 `%TEMP%`。请确保磁盘空间充足。完成后可先看 `00_README.txt`，若遇到 `0x800F0950`，再查 `00_WSL_error_index.txt`。

Windows PowerShell 5.1　 · 　51.46 KiB　 · 　SHA-256

```text
3d205d5015339e86ce60cf9388e586174a8f1c365984d7cfb65a22a4527ae7d2
```

</details>

---

**公开反馈用摘要**　 · 　[Collect-SV08.cmd ↓](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv08-iso/Collect-SV08.cmd)　 · 　[提交中文报告 ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=zh.yml)　 · 　[查看完整步骤](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#report)

1. 复现后，在出问题的离线虚拟机内双击 Collect-SV08.cmd，按 Y。桌面会生成 S2C-Logs-*.log 和同名 ZIP。
2. 先打开 .log 检查。用独立传输盘把选定文件带到可信设备，在报告中写出时间和操作步骤，再将 ZIP 拖进附件框。拖入就会公开上传。改过内容请只附修改后的 .log。

<details>
<summary>采集范围与安装失败处理</summary>

工具通过 Windows PowerShell 读取系统构建号，以及过去 24 小时内 System、Application、Setup 每个通道最近 50 条严重、错误或警告事件的摘要。保留 UTC 时间、级别、事件 ID、部分来源与异常码。Arke 和 Argus 的本地日志只统计各文件末尾最多 500 行中的关键词。工具不会联网或导出原始消息、用户路径和转储。ZIP 失败时可用 .log。

进不了桌面时，记录卡住的步骤、完整错误码和虚拟机配置。安装程序访问硬盘前可在 X:\Windows\Panther 查看日志，之后查看目标系统的 Windows\Panther。只摘录相关错误码或附已遮挡隐私的截图。不要提交整个目录或内存转储。

</details>

请在 [Issues](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues) 留下 **SV08、虚拟机或硬件型号、复现步骤、预期结果、实际表现**，并附上隐去身份信息的截图。改动桌面功能时，请写明修改的是 Arke、Argus 还是输入法适配，附上测试方法。能独立回馈上游的修复，欢迎拆成小补丁一起讨论。

感谢 Koimsurai、Ray-lea、Lemxy 和各项目贡献者。界面还依赖 [Zed GPUI](https://github.com/zed-industries/zed)、[GPUI Component](https://github.com/longbridge/gpui-kit) 和 [AccessKit](https://github.com/AccessKit/accesskit)。Argus 包含 [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 对应源码。Arke 采用 AGPL-3.0-only，Argus 采用 AGPL-3.0-or-later，WinRust 适配保留 MIT 许可。上游版本用于定位参考，Arke 和 Argus 的确切起始提交未获确认。详见 [版权、修改日期与许可](NOTICE.md)。


---

[![S2C · Community](docs/community.svg)](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#contact)

**[GitHub Issues ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=zh.yml)**　 · 　[WeChat ↗](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/index.html#contact)　 · 　[SV08 ISO ↗](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/tag/v29716.1001-sv08-iso)
