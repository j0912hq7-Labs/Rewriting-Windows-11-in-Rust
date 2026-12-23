# 技术笔记

S2C 怎么来的，Rust 接手了哪些部分，镜像怎么做，十大问题的结果，还有哪些没解决。安装步骤在 [README](README.md#install)。

**中文** · [English](NOTES.en.md) · [한국어](NOTES.ko.md)

[为什么从桌面开始](#s2c-1) · [从 Server 到桌面](#s2c-2) · [Rust 接手了什么](#s2c-3) · [镜像怎么做](#s2c-4) · [十大问题](#ten) · [已知情况](#s2c-6) · [一起维护](#s2c-7)

<a id="s2c-1"></a>

## 为什么从桌面开始

我是一名生活在韩国的中国人，很荣幸能在这里把 S2C 分享给大家。我一直觉得，用 Rust 重写 Windows 的更多部分是迟早的事。我也想出一份力，就从自己每天要做的几件事开始。按下 Windows 键，找一个文件，打开任务管理器看看电脑为什么变慢。这些动作，就是我想先用 Rust 接手的工作。

Arke、Argus 和 WinRust 的作者已经做了很多扎实的工作。我的贡献是把这些项目放进同一个可启动的 Windows 环境，解决登录、程序入口、输入法和系统工具之间的配合问题，再把怎么构建、测过什么、哪里还会出错一并公开。我愿意和上游开发者一起维护这些改动，也欢迎大家用中文、英文或韩文提出问题、复现故障和提交补丁。

<a id="s2c-2"></a>

## 从 Server 到桌面

**S2C** 在这里指 Server to Client。原料是简体中文 x64 的 [Windows Server 2028 / vNext 预览版 29716](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034)，转成桌面系统，再接上 Rust 写的桌面。

系统显示的版本是 **Windows 11 IoT 企业版 · 29716.1001**。内核、驱动、Win32、设置和控制面板仍是 Windows 自己的。文档有中英韩三种语言，系统界面是简体中文。

这个预览版 **2027 年 11 月 1 日** 到期。微软公告里写的是 10 月 15 日，在装好的系统里实测是 11 月 1 日。日期来自微软的签名证书，没有改，也没有藏。激活要靠你自己的许可。

<a id="s2c-3"></a>

## Rust 接手了什么

1. **Arke，桌面和文件** [Koimsurai/Arke](https://github.com/Koimsurai/Arke) 原本是用 Rust 和 GPUI 写的文件管理器，接在 `Windows/explorer.exe` 的位置。桌面、任务栏、开始菜单这一层是 S2C 加的，见 [外壳代码](source/Arke/workspace-explorer/crates/app/src/s2c_shell) 和 [修改说明](source/Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md)。底是 0.14.1，另取了 0.14.2 的 12 个修复。
2. **Argus，任务管理器** [Ray-lea/Argus](https://github.com/Ray-lea/Argus) 接在 `Windows/System32/Taskmgr.exe` 的位置，底是 0.9.2。去掉了 AI 对话和 MCP，见 [修改说明](source/Argus/argus-26100/S2C-CHANGES.md)。
3. **WinRust 和 rustyfiles** 只取单个函数，编进 Arke。WinRust 的代码来自 [HuhDept/WinRust](https://github.com/HuhDept/WinRust)，SV08 用的是 [Lemxy/WinRust](https://github.com/Lemxy/WinRust)。rustyfiles 的作者是 [gelenmedya](https://github.com/gelenmedya/rustyfiles)。

桌面程序被强行结束时，由 Windows 重新拉起来，约一秒后任务栏和图标回来。单按 Win 键用键盘钩子接住，因为这个键由系统内核占着，普通程序注册不了。

<a id="s2c-4"></a>

## 镜像怎么做

SV09 在 SV08 的映像上离线修改，再从头封装。改了哪些、两份应答文件各管什么、怎样核对，写在 [镜像怎样做出来的](source/Image/README.md)。怎样编译程序，写在 [BUILD.md](source/BUILD.md)。

1. 映像共 125,751 条路径，和 SV08 逐条比对，1,586 处不同，每一处都有原因。
2. `install.esd` 是 4,006,529,776 字节，FAT32 的 U 盘放得下。
3. ISO 整盘读出来，981 个文件与源文件逐个相同。清单是 [SetupFiles.json](source/Image/SetupFiles.json)。

只有这份源码和一张原版 ISO，做不出相同的镜像。

<a id="ten"></a>

## 十大问题

九项验证通过，第 1 项只做到一半。逐项细节在 [更新说明](CHANGES.md#ten)。

1. **“系统信息”页被隐藏** 页面已恢复。2027 年 11 月 1 日的到期日去不掉。
2. **“此电脑 → 属性”和 Win+Pause** 通过，打开旧版系统页。
3. **无人值守文件导致蓝屏或安装中断** 五台新虚拟机都装完了。蓝屏没有复现出来，只去掉了可能的诱因。
4. **图片的“打开方式”变回画图** 通过，冷启动以后也没有变回去。
5. **往手机复制文件** 通过，双向都行。用虚拟手机测的，没有接过真手机。
6. **启用 WSL 报 0x800F0950** 通过，断网能启用。没有装过 Linux 发行版。
7. **蓝牙、Wi-Fi、网络和音量的面板** 通过。蓝牙用虚拟适配器测的，真 Wi-Fi 网卡没有测过。
8. **单按 Win 键打开开始菜单** 通过，冷启动后不点鼠标也行。
9. **事件日志里的红色错误** 通过，luafv 7000 没有了。首次启动仍留下一条 SAM 12302，没有看到影响。
10. **用最终的 ISO 从头验收** 通过。五台都是虚拟机，没有真机。

<a id="s2c-6"></a>

## 已知情况

最要紧的几条在这里，其余在 [更新说明](CHANGES.md#limits)。

1. 装好后用空密码的 Administrator 自动登录，防火墙和 UAC 关着，没有自带杀毒软件。[联网前，先做四步](README.md#safe)。
2. 没有在真机上装过，没有试过双系统，也没有测过安装系统更新。
3. 不要用 `DISM /RestoreHealth` 或修复安装去“修好”它，也不要用 `sfc /scannow` 的结果判断系统有没有坏。
4. 停用了微软 2011 年启动证书的电脑，会拒绝启动这张盘。

### 第一个浏览器

系统里没有浏览器。联网后用管理员命令行输入 `winget install Mozilla.Firefox -s winget`，实测装上了 Firefox 162.0.2。

1. 不加 `-s winget` 时，它会先问你同不同意微软商店的条款。
2. 微软商店能打开，也能装软件，实测装上了 Opera 和计算器。商店里的 Firefox 当时“获取”按钮是灰的，原因没查。
3. 应用显示网页要用的 WebView2 已经在系统里。

<a id="s2c-7"></a>

## 一起维护

<a id="getlogs"></a>

### 日志工具

**[下载 SV09-GetLogs.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/SV09-GetLogs.cmd)** · [看脚本](SV09-GetLogs.cmd) · [完整步骤](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/#getlogs)

启用 WSL 出错，或者 Wi-Fi、蓝牙、声音没反应？先开始记录，再让它错一次。

> [!WARNING]
> **完整的 ZIP 只留在自己手里。**\
> 日志里可能有账号、路径、设备和网络标识。不要公开上传 `SV09_Log_*.zip`、原始事件或 `.partial` 文件。

1. **开始记录** 把脚本放进不同步云盘的本地文件夹，双击。它会要管理员权限，拒绝也能录到一部分。
2. **再错一次** 看到绿色的“正在记录”后，重现一次问题，让错误画面多停几秒。正通过 Wi-Fi 远程操作的话，别断网。
3. **停止** 回到窗口按 <kbd>Q</kbd> 或 <kbd>回车</kbd>。等 ZIP 校验完再关机或重启，绿色的 ZIP 那一行就是保存位置。

<details>
<summary>记录什么、存在哪里、校验值</summary>

它记录 CBS、DISM、安装会话、Windows 事件、WSL 与虚拟化状态、驱动和无线接口的变化。不上传，也不修复系统。

先存到脚本所在的文件夹，不行再换桌面、`%LOCALAPPDATA%` 和 `%TEMP%`。打开 ZIP 先看 `00_README.txt`，遇到 `0x800F0950` 再看 `00_WSL_error_index.txt`。

Windows PowerShell 5.1 · 51.46 KiB · SHA-256

```text
e7cc37b4a9e3090b70d7c01adc7515809218ac06bbb89d2d13fb5c6a7cc5f752
```

</details>

### 公开反馈用的摘要

[Collect-SV09.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/Collect-SV09.cmd) · [写一份报告](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/issues/new?template=zh.yml) · [完整步骤](https://j0912hq7-labs.github.io/Rewriting-Windows-11-in-Rust/#report)

1. 重现问题后，双击 `Collect-SV09.cmd`，按 Y。桌面会出现 `S2C-Logs-*.log` 和同名 ZIP。
2. 先打开 `.log` 读一遍，再写下时间和步骤，把 ZIP 拖进附件框。拖进去就是公开的。改过内容的话，只传改过的 `.log`。

<details>
<summary>收集什么，进不了桌面时怎么办</summary>

它读取系统版本号，以及过去 24 小时 System、Application、Setup 每个通道最近 50 条严重、错误或警告事件的时间、级别、编号、部分来源和异常码。Arke 和 Argus 的日志只数关键词。不联网，也不导出原始消息、用户路径和转储。

进不了桌面时，写下卡在哪一步、完整错误码和机器配置。安装程序写硬盘之前，日志在 X:\Windows\Panther，之后在目标盘的 Windows\Panther。只摘相关的错误码，或附遮住隐私的截图。

</details>

### 检查装得对不对

右键 [SV09-SelfCheck.cmd](https://github.com/j0912hq7-Labs/Rewriting-Windows-11-in-Rust/releases/download/v29716.1001-sv09-iso/SV09-SelfCheck.cmd)，以管理员身份运行。它只读取，不改东西，也不联网。你改过的设置会列成“不对”，那不算故障。做完联网前四步以后，会有两行“不对”。

反馈请写 **版本（SV09）、硬件或虚拟机型号、步骤、预期和实际结果**。真机结果尤其欢迎。改了代码的话，写明改的是 Arke、Argus 还是别处，怎样测的。上游也用得上的修复，欢迎拆成小补丁一起讨论。

### 感谢

感谢 Koimsurai、Ray-lea、Lemxy、HuhDept、gelenmedya 和各项目的贡献者。界面还依赖 [Zed GPUI](https://github.com/zed-industries/zed)、[GPUI Component](https://github.com/longbridge/gpui-kit) 和 [AccessKit](https://github.com/AccessKit/accesskit)。许可见 [NOTICE](NOTICE.md)，上游提交见 [UPSTREAM](source/UPSTREAM.md)。
