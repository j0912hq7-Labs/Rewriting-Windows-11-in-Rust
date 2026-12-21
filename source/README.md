# S2C 29716.1001 · SV08 制作源码

本包与同目录的 `297161001 S2C WinRust Argus Arke IoT Enterprise ExtremeOpt x64 zh-CN.iso` 对应。系统采用同版 Windows Server Datacenter 中文 x64 素材，按项目的 IoT Enterprise 桌面配置转制。安装介质只有一个安装索引，位置是 `sources/install.esd`。压缩方式为 LZMS 固实压缩。

[正式 ISO 安装后的桌面](Image/Evidence/InstalledDesktop.png) · [实测记录](Image/Validation.md) · [制作步骤](Image/BUILD.md)

## 先看这三点

1. 从开始菜单或 Win+X 打开「Windows 功能」，运行的是系统自带的 `OptionalFeatures.exe`。没有内置 S2C Windows 功能面板。原版列表会保留部分 Server 名称，包括已关闭且缺少服务端依赖的 NFS 服务器。不要把这行当作可用的服务器角色，也不要关闭 Server-Shell 或 Server-Core。
2. Hyper-V 默认关闭。需要时，在原版窗口中展开 Hyper-V，选择联机和脱机组件，另勾选需要的管理控制台和 PowerShell cmdlet，再按系统提示重启。主机保护支持可以保持关闭。实际验证方式及结果见 [安装验证记录](Image/Validation.md)。该记录区分了窗口是否可操作与实际使用的开关方式。虚拟机内还需要外层提供虚拟化扩展。参见[微软的硬件要求](https://learn.microsoft.com/zh-cn/windows-server/virtualization/hyper-v/host-hardware-requirements)和[嵌套虚拟化说明](https://learn.microsoft.com/zh-cn/windows-server/virtualization/hyper-v/enable-nested-virtualization)。
3. 已通过[设置页可见性策略](https://learn.microsoft.com/zh-cn/windows/configuration/settings/page-visibility)隐藏整个「关于」页面。右键「此电脑 → 属性」和 Win+Pause 打开系统信息。**29716 仍是限期预览构建**，系统信息会显示 Insider Preview。实际有效期、激活和许可逻辑均未改变。参见[微软 29716 发布公告](https://techcommunity.microsoft.com/discussions/windowsserverinsiders/announcing-windows-server-2028vnext-preview-build-29716/4580034)。

## 安装和安全

启动安装介质后手动选定目标磁盘和分区，再按无人值守文件继续。部署前备份目标盘资料，避免选择包含重要数据的分区。使用内置 Administrator，不创建额外账户。按本项目要求，默认关闭 UAC、使用空管理员密码并启用自动登录。任何能进入桌面的人都可获得管理员权限，建议仅用于受信、物理环境可控的设备。交付的演示虚拟机沿用离线配置。

## 源码在哪里

| 目录 | 内容 |
| --- | --- |
| [Image/BUILD.md](Image/BUILD.md) | 制作顺序、原料、关键命令、校验与复现边界 |
| [Image/workspace](Image/workspace) | 镜像生产脚本、配置、无人值守应答与关键构建记录，沿用原工程相对路径 |
| [Arke](Arke) | 桌面、资源管理器、开始菜单和键盘输入适配的实际源码 |
| [Argus](Argus) | 任务管理器及配套模块的源码 |
| [WinRust](WinRust) | 使用到的输入法适配、上游参考及 MIT 许可 |
| [DesktopBuild](DesktopBuild) | [Arke 编译入口](DesktopBuild/BUILD-Arke.md)和[任务管理器与配套程序构建说明](DesktopBuild/README.md) |
| [Image/Release.json](Image/Release.json) | 正式 ISO、内部 ESD、母版 WIM 以及两份应答文件的 SHA-256 |
| [Image/SetupFiles.json](Image/SetupFiles.json) | 安装介质内全部 981 个文件的 SHA-256 |

Windows 原始镜像、商业组件源代码、编译器、依赖缓存及激活材料均不随此 ZIP 提供。Argus 仓库保留其自带的依赖和测试夹具。要从原料重建 Windows 镜像，需要自行准备有使用权的原版材料、原项目转制输入和构建环境。直接查看源码和核验成品无需还原原工作站。

## 核对手里的文件

解压到较短的独立目录，保持目录结构。以下命令在解压根目录运行，建议使用 Python 3.12 与 PowerShell 7。如果 ISO 在其他位置，改成它的实际路径。

```powershell
python -I -B -X utf8 check.py --iso "..\297161001 S2C WinRust Argus Arke IoT Enterprise ExtremeOpt x64 zh-CN.iso"
python -I -B -X utf8 DesktopBuild/verify.py Arke
.\DesktopBuild\Build-Arke29716.ps1 -Mode Check
```

第一条命令对照 `SHA256SUMS` 检查包内文件，并读取完整 ISO 核对交付摘要。其余两条分别核验配套程序和 Arke 源码。校验脚本不需要网络，不会改动 Windows。
