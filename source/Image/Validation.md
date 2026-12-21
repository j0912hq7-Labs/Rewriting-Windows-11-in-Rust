# SV08 运行验证

## 验证的范围

两台用于 Hyper-V 验证的隔离机都部署自与本次压缩对应的正式 WIM，SHA-256 为 `3387e8fe7f67f719d35ea46a618f1c1ad7924cef76cd9966dd5a5739ca6647d3`。在空白测试盘部署完成后，为获取结果，这两台机器临时使用了测试应答和采集程序。测试应答及程序未写入交付的安装映像。桌面和入口测试单独使用从相同配方独立制作的试装盘。通过文件清单、关键程序内容和桌面配置操作核对两条路径。

## 成品光盘实装

用交付目录内的 ISO 在独立的 UEFI 空白虚拟硬盘上安装。手动确认唯一目标盘后，直至 Administrator 自动进入 [1280 × 800 桌面](Evidence/InstalledDesktop.png)，键鼠输入次数为 0。完成部署后经开始菜单正常关机，保留系统盘与 UEFI 状态，交接启动时已卸下光盘。可以比对[安装记录](Evidence/Installed.json)与[成品摘要](Release.json)中的 SHA-256。安装验证与下文的嵌套虚拟化试验使用独立的虚拟机。

## Hyper-V

| 检查项 | 实际结果 |
| --- | --- |
| 具备嵌套虚拟化能力的试机 | [原生功能窗口](Evidence/optional-before.png)中主角色和两个管理工具可操作。窗口关闭后 151 项状态未变 |
| 启用 | 使用 DISM 启用角色与工具。重启后 8 个相关项已启用，其他功能未改变 |
| 管理功能 | VMMS 和 VMCompute 正常运行，WMI 与本地管理接口可用，[管理器窗口](Evidence/manager.png)能打开、响应并关闭 |
| 虚拟机 | 新建一台无网络的第二代虚拟机，启用安全启动，分配 1,536 MiB 内存。两次开机都启动到 29716.1001 WinPE，写回不同轮次的就绪标记，然后正常关机 |
| 关闭和重启 | 在另一台部署同一 WIM 的空盘上启用并重启，随后关闭管理工具、主角色以及本次启用的上级依赖，再重启。151 项功能状态逐项恢复，VMMS 停止 |

完整对照见 [Windows.json](Windows.json)。界面自动化能识别该窗口，原版树没有提供 TogglePattern，实际开关使用 Windows 自带的 DISM。没有把按钮是否可用当作手动点击全流程通过。第一台试机完成内层虚拟机两次开机后，清除临时虚拟机登记时要求交互确认，未发出关闭角色的命令。因此另用同一正式映像完成开关往返。

项目保留的桌面虚拟机采用 QEMU，沿用离线、无网卡的配置。其来宾看到的虚拟处理器未提供 Hyper-V 所需的全部能力，因此可能显示[灰色提示](Evidence/000553-tooltip-compact.png)。该环境用于查看和操作桌面。嵌套验证使用另一个明确开放处理器虚拟化扩展的隔离环境。没有用这些结果推断全部实体机的固件、显卡、网卡或笔记本电源管理兼容性。

## 桌面和系统信息

- [开始按钮](Evidence/000545-start-button.png)中的「Windows 功能」直接打开[原版功能窗口](Evidence/000548-start-native.png)。从[控制面板](Evidence/000606-panel-native.png)及[设置中的更多 Windows 功能](Evidence/000631-settings-native.png)也能访问。
- 直接调用 `ms-settings:about` 会进入[系统首页](Evidence/000614-about-result.png)，[系统页底部](Evidence/000625-system-end.png)没有「关于」。[此电脑属性](Evidence/000570-pc-properties.png)仍可查询系统信息。
- 原生窗口允许显示部分被关闭的服务器选项。NFS 服务器缺少服务端依赖。参考 [Microsoft 对 NFS 角色和客户端的区分](https://learn.microsoft.com/zh-cn/windows-server/storage/nfs/nfs-overview)。保留了普通 NFS 客户端项。
