# S2C 对 Argus 的修改

本目录是 Argus 的修改版。S2C 的 Windows 11 29716 系统映像用它作为任务管理器，路径是 `C:\Windows\System32\Taskmgr.exe`。它不是 Argus 的官方版本。

## 来源与许可

1. 上游项目：<https://github.com/Ray-lea/Argus>，v0.9.2 之后的提交 `2eb16c73b31b26226ff003939a502355c1d247c9`（2026 年 12 月 22 日）。
2. 修改日期：2026 年 12 月 22 日和 23 日。SV08 映像使用的上一版基于上游提交 `acddf326`。
3. 许可证与上游相同，为 AGPL-3.0-or-later，见 [LICENSE](LICENSE)。第三方组件的声明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。`crates/s2c-taskmgr-svc` 与 `crates/s2c-taskmgr32` 的许可证写在各自的 `Cargo.toml` 中。

## 删除的内容

1. AI 对话、MCP 与自动化接口，以及只供它们使用的管道、设置页、文档和图片。
2. 官网源码 `website/` 及其图片。

## 系统映像中关闭的功能

以 `S2C_WINDOWS_BUILD=29716` 编译时，`src-gpui/src/system_image.rs` 关闭以下功能，代码仍保留：

1. 检查、下载和安装更新，更新内容，首次启动引导与评分提示。
2. 安装、更新和卸载特权服务与内核驱动，替换系统任务管理器，管理员运行的一次性授权。
3. 登录时启动、托盘图标与后台常驻、任务栏监控，便携版的提示与清理。
4. 关于页中 QQ 群以外的群组。

## 新增的内容

1. `src-gpui/src/s2c_shim.rs`：系统任务管理器的命令行参数、`DisableTaskMgr` 策略与 `TaskManagerWindow` 窗口类；没有图形设备可用时显示的应急窗口。
2. `crates/argus-core/src/wct.rs`：等待链分析，以及读取本机的电源限制与崩溃转储策略。
3. `crates/argus-view-logic/src/model/shell_names.rs`：Windows 自带程序的中文与英文名称。
4. `crates/s2c-taskmgr-svc`：仅供管理员使用的本机维护服务。`crates/s2c-taskmgr32`：`SysWOW64` 中的 32 位转发程序。
5. `src-gpui/src/instance/stuck.rs` 与 `src-gpui/src/leaving.rs`：处理没有响应的旧进程，限制退出所用的时间。

## 系统任务管理器的启动与退出

1. 每次启动都会出现窗口：
   - 旧进程正在退出时，新进程等它结束后自己打开窗口，不再把请求交给即将消失的窗口。
   - 旧进程忙时，新进程在 12 秒内反复转交请求，等它恢复。旧进程一直没有响应时，弹出对话框询问是否结束它；选择“否”时保留旧进程。
   - 带 `-d`、`-lm` 参数启动或内存不足时，已有的窗口仍会显示，没有窗口时才使用应急窗口。
   - 没有 `APPDATA` 或 `LOCALAPPDATA` 环境变量，或命令行含有无效字符时，照常启动。
2. 退出时的保存与收尾最多用 9 秒，超过后结束进程，硬盘或驱动没有响应时也能再次打开。
3. 固定的设置（不常驻后台、没有托盘图标、不检查更新等）只在与文件不同时保存一次，保存在窗口出现之后进行。首次启动建立历史记录文件夹时，窗口也不等待硬盘写入。
4. 系统映像没有托盘图标，因此 `/min` 与显示或隐藏窗口的快捷键把窗口最小化到任务栏，不会隐藏。
5. 界面线程不列出显卡，NVIDIA 驱动配置先于显卡列表读取；启动时不为缺少的字体重新读取全部字体。

## 修复

编号为上游的问题编号。

1. [#754](https://github.com/Ray-lea/Argus/issues/754)：放宽刷新间隔的每条提示写明原因，互不相同；单击“不再提醒”后，同类提示一并消失。
2. [#766](https://github.com/Ray-lea/Argus/issues/766)：没有安装特权服务时，启动不再记录“rejected path”警告。
3. [#767](https://github.com/Ray-lea/Argus/issues/767)：命令行指定的页面只影响本次打开，**默认页面**保持所选的页面。
4. [#768](https://github.com/Ray-lea/Argus/issues/768)：进程搜索同时匹配 Windows 自带程序的中文与英文名称。
5. [#769](https://github.com/Ray-lea/Argus/issues/769)：没有显卡驱动时，界面由 Windows 的软件渲染器（WARP）绘制，首帧不再使程序异常退出。
6. 从其他程序关闭 `TaskManagerWindow` 窗口时，先保存设置再退出。
7. 单击状态栏的版本号打开**关于**页。
8. 外壳窗口由系统的 `ShellAppRuntime.exe` 持有时，按任务栏所在的进程识别桌面：“重新启动 Windows 资源管理器”可用；直接结束桌面进程会被拦下，并提示改用“重新启动”。没有进程持有外壳窗口时同样如此。
9. **运行新任务**：已有管理员权限时直接打开，文件夹、文档、网址与 `ms-settings:` 不再因为只支持“打开”而失败。
10. **打开文件位置**：把系统映像的外壳 Arke 当作资源管理器，用 `explorer.exe /select,` 选中文件；关闭 UAC 后没有普通权限的令牌时，不再尝试改用普通权限。
11. 标题栏的搜索框从第一帧起就可以单击和输入；界面繁忙时，单击搜索框后立即送来的文字不会丢失。
12. 顶部标签在各页面上样式一致，窄窗口中切换页面不会移动标签。
13. 第一次打开**服务**页时只排版最宽的几项文字，界面不再停顿。

## 界面库与构建

1. GPUI 的改动写在 `vendor/gpui`、`vendor/gpui_platform_windows` 与 `vendor/gpui_renderer_d3d11` 各自的 `ARGUS-PATCHES.md` 中，见“S2C system image”一节。
2. `../shared/patches/gpui-component-1.0.0` 去掉了对 GDI+ 的依赖，见其中的 `S2C-PATCHES.md`。
3. 使用 `x86_64-pc-windows-gnu` 工具链与 `rust-lld` 构建，着色器由 System32 的 `d3dcompiler_47.dll` 编译，不需要 Windows SDK。程序没有延迟导入。
