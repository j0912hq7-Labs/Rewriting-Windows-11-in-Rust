# 上游来源和 S2C 的改动

这份文件说明 SV09（Windows 29716.1001）的 Arke 由哪些上游组成、哪些代码取自哪里、S2C 自己改了哪些部分。每项改动的说明在 `S2C_29716_MODIFICATIONS.md`，许可在 `THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.md` 和两个 `LICENSE-*-MIT.txt`。

## 1. 上游的准确提交

1. Arke，<https://github.com/Koimsurai/Arke>，`main` 分支。
   - 现在的底：`06c1ea9fddf591f1c44345c741b1f3002e8a59bf`，2026-12-21。它是 0.14.1（`0b1fadc8b8a0b0a384ff869d59c36f956847e65c`）之后唯一的一个提交，只改文档。
   - 0.14.2（`a272bf9becaae11a505f73b8811899d1f848b0ef`）在 2026-12-22 16:49 发布，晚于上面那次拉取。没有整体并入，只取了其中 12 个修复，见第 3.3 节；没有取的见第 5 节。
   - SV08 的底：0.12.3，`588f33030525c7ff498f680277058dc86e836eb7`。两者之间的 1291 个提交全部并入。
   - 许可：AGPL-3.0-only。
2. WinRust，<https://github.com/The-Rustceeans/WinRust>，对照到 `ab275583cacc53ef51404bce87a325d6cff242bc`，2026-12-22。只取单个函数，没有整体并入。许可：MIT 或 Apache-2.0，这里按 MIT 使用。
3. rustyfiles，<https://github.com/gelenmedya/rustyfiles>，对照到 `2cb9b22ab9c733a044bc1f543732981f5aa1ab96`，2026-12-22。只取单个函数，没有整体并入。许可：MIT。
4. GPUI 是 Arke 自带的版本：`gpui-pre` 0.3.14，Zed 快照 `zed@f126950`，加上 Arke 的补丁（`third_party/patches`）和 S2C 的改动（第 4 节第 7 条）。

## 2. 这个分支怎样组成

1. `e2453d674a458cd194fe4b90872517923393c347`：SV08 发布的源码，放在 0.12.3 之上。
2. `c23f2a0aa5449b41c204f5e4fd85c9f42a07ef1d`：SV08 之后准备的一批修正（打开方式规则、无线网络、手机写入、冷启动时的 Win 键）。
3. `f3d66ad54e8e14845d1d8bae0023ae3accd49ab2`：并入上游 0.12.3 到 `06c1ea9f`。
4. `4e31b6795472ed19df82a52016c33c2d96afbdd0`：并入 `s2c/sv09-s2`（`5c64920c`）：Win 键、菜单、输入法、文件夹路由、登录启动项、桌面崩溃后恢复。
5. `58b62d0994a8ef6703bdd7205cf1353e18ee2fb4`：并入 `s2c/sv09-s1`（`581b4f49`）：系统页面、设置页面、网络、声音和蓝牙面板。
6. 到 `951daf970d3cbaf4f6601372842e02c5cc86059c` 为止是合并完成后的补充和文档。这一版经过独立审查和虚拟机试用。
7. 之后的提交修正审查和试用发现的问题，每个提交写明对应的编号。其中 `s2c/sv09-tb` 单独进行：`e8bebfdec7e089319b0a109cab368125e09add9a` 带来任务栏的程序接口、通知区域、全屏窗口和多媒体键，经 `68c98429c01369d9f673f0e71b1f90723b20feb6` 并入；`55156380c6a78d99657e2012aea08dd0a6167352` 带来桌面拖放、同名文件的询问和虚拟文件的粘贴，经 `3499bc3992c9685404262fef72334316c2e72e1a` 并入；`709be3a6cbddf4e4725b18693d8eb90741b63007` 带来窗口列表和任务栏的键盘操作，经 `6c5c36cd9d380c05f13bd1b96d91e3233a6d2937` 并入。
8. 最后 12 个修复取自上游 0.14.2，见第 3.3 节。

## 3. 取自其他项目的代码

### 3.1 WinRust

1. `crates/app/src/s2c_shell/open_with_dialog.rs`：从开始菜单快捷方式里找程序、去掉安装和卸载程序。来自 `plugins/rust-explorer/src/appchooser.rs` 的 `start_apps` 和 `is_app_target`，提交 `61eb1835c28d76951546585e2f5bf204d8d8721e`。
2. `crates/app/src/s2c_shell/net_flyout.rs`：当前连接的读取和“拒绝访问”的处理。来自 `plugins/topbar/src/fly/radio.rs` 和 `plugins/topbar/src/status.rs`，提交 `61eb1835c28d76951546585e2f5bf204d8d8721e`。
3. `crates/app/src/s2c_shell/keyboard/winrust_input.rs`：输入指示器。来自 `plugins/topbar/src/lang.rs`，0.8.3，提交 `544e8c9194aee47f280dd52441d1fbc4d0aa9f1e`。没有应答时的次数限制来自 `d10472ba8e64db0286272610378a28181eb77ce5`（#1358，问题 #1340）。
4. `crates/app/src/s2c_shell/keyboard/picker/methods.rs`：共用同一键盘布局的几种输入法分开列出和切换。来自 `plugins/topbar/src/lang/profile.rs` 和 `plugins/topbar/src/lang.rs` 的 `choices`，提交 `dc72e3a2fbf6b2e2dfae642b37e2c54d0cddded5`（#965）。
5. `crates/app/src/s2c_shell/start_keys/hook.rs`：屏蔽键、单独发送按键的线程、定期重装钩子。来自 `plugins/topbar/src/run.rs`（`init_synth`、`kb_hook`）、`activate.rs`（`masked_release`）和 `main.rs`，提交 `954697b6375d95cacb0b51a196f6c875b2d63424`。
6. `crates/app/src/s2c_shell/flyouts/audio.rs`：输出设备列表和切换默认设备。来自 `common/src/audio.rs`，提交 `954697b6375d95cacb0b51a196f6c875b2d63424`。
7. `crates/app/src/s2c_shell/taskbar/switcher.rs`：Alt+Tab 和 Win+Tab 窗口列表的先后顺序、卡片的排列和画面在卡片里的位置。来自 `plugins/topbar/src/alt_order.rs` 的 `switcher_order`、`plugins/topbar/src/thumbs.rs` 的 `grid` 和 `fit_thumbnail`、`plugins/topbar/src/switcher.rs`，提交 `954697b6375d95cacb0b51a196f6c875b2d63424`。

第 1、2 条的三个源文件在 `61eb1835` 和 `954697b6` 之间没有变化。从 `954697b6` 到 `ab275583`，`audio.rs`、`alt_order.rs`、`status.rs` 和 `lang/profile.rs` 没有变化，`appchooser.rs`、`lang.rs` 和 `thumbs.rs` 只改了文字和常量；`run.rs`、`activate.rs`、`switcher.rs` 和 `radio.rs` 里新增的部分是它自己的面板用的，没有取。

只取了做法、代码是自己写的：

1. 输入法切换来迟时不再执行（`s2c_shell/keyboard.rs`）。规则同 `f51ec1a5d0d0d299791593b009cecd88bdbadc64`（#1356，问题 #1337）。
2. WPA3 企业版不要求个人密码（`s2c_shell/net_flyout.rs`）。算法范围同 PR #1357 的 `94450a34360576580703d5f29fd7620d67636e00`。WinRust 后来并入的是 #1367（`878f77c2e643b95e352d19a71e6e14625d336a26`），只有 4、7、9 三种要求密码，与这里相同。

这里自己写的：名称不是 UTF-8 的无线网络会混在一起（#1338，`s2c_shell/net_flyout/identity.rs`）。WinRust 后来以 #1369（`2be15c2af07c836c69152928a9ee991b50c6e8be`）修了同一问题，同样按原始字节区分。

### 3.2 rustyfiles

1. `crates/app/src/s2c_shell/open_rules.rs`：扩展名整理、可执行文件的保护、文件参数的引号、每个扩展名的规则。来自 `crates/rf-core/src/openrules.rs`（`clean_ext`、`ext_of`、`runs_by_itself`、`clean_program`、`program_label`、`file_argument`）和 `crates/rf-win/src/openrules.rs`，提交 `19876a06c280c29e000c21ed98c9353189650198`。
2. `crates/app/src/s2c_shell/net_flyout.rs`：无线网络代数的名称、位置权限被拒、名称的排序和去重。来自 `crates/rf-win/src/sysstatus/wifi.rs`，同一提交。

这三个源文件在 `19876a06` 和 `2cb9b22a` 之间没有变化。

### 3.3 Arke 0.14.2 的修复

每条是一个提交，说明里有原来的编号（`cherry picked from commit`）。带 # 的是上游的问题编号。

1. `23ccde84`：多台显示器时菜单开到另一台（#2180）。
2. `3d970d30`：手机不给文件日期时“全部替换”不生效（#2281）。上游对不能改名的手机先删掉旧文件再写新文件，这一部分没有取：S2C 总是先写好新文件，再删旧文件，做不到时拒绝，旧文件保留。
3. `47db0860` 和 `870ad254`：复制含有已保存网页的文件夹时报告名称已被占用。S2C 另改一处：上游把压缩包也当成文件夹，网页和压缩包一起复制时，网页的文件夹会漏掉；这里压缩包按文件处理。
4. `d8e3551c`：带扩展属性的文件不能复制到不支持它的网络存储（#2228）。
5. `f50cc31c`：从 U 盘最上层复制大文件时进度一开始就是满的（#1332）。
6. `d8cc2398`：合并以后留下只读的空文件夹。
7. `568cc384`：等候中的线程留下不应答的隐藏窗口。
8. `fc06ed1a`：其他程序的“在文件夹中显示”没有选中文件（#1336）。
9. `6bee1fa1`：文件夹大小没有算进超过 260 个字符的路径。
10. `1e49323f`：重做合并过文件夹的移动时，里面的项目直接放进了目标文件夹。
11. `234b2e36`：打开着的回收站页面不随其他程序的删除和还原更新（#1881）。

随这些修复一起照上游后来的写法改的，都不影响行为：`2fd3b498`（回收站页面的写法检查）、`7d5729d9`（网页测试先建目标文件夹，`conflicts.rs` 改用 `off_disk`）、`b43e7e07`（一处测试注释）、`92a2fa69`（测试清单加一行），以及 `350d00ae` 里 `remove_writable` 的可见范围。

### 3.4 其他

1. `crates/app/src/s2c_shell/start_menu/argus_sdf.rs`：开始菜单用的 24 个图标取自 Lucide（ISC，一部分是 MIT），画法和 Argus 一致。
2. Arke 上游自己的来源说明没有改动，都在 `THIRD_PARTY_NOTICES.md`。

## 4. S2C 的改动，按部分

和 `06c1ea9f` 相比，改动涉及三百多个文件，其中外壳占一百多个。

1. 外壳：`crates/app/src/s2c_shell.rs` 和 `crates/app/src/s2c_shell/`。上游没有这一部分，全部由 S2C 加入。
   - 登录和会话：`winlogon.rs`、`startup_gate.rs`、`logon_items.rs`、`session.rs`、`session_lifecycle.rs`、`environment.rs`、`machine_once.rs`、`installation.rs`。
   - 与 ShellAppRuntime.exe 的配合和崩溃后恢复：`immersive.rs`、`immersive/lifeline.rs`、`immersive/ownership.rs`。
   - 桌面：`desktop.rs`、`desktop/`、`desktop_layout.rs`、`desktop_shortcut.rs`、`desktop_actor.rs`、`type_icon.rs`、`wallpaper_com.rs`、`managed_shortcut.rs`、`package_link.rs`、`package_events.rs`。
   - 任务栏和窗口：`taskbar.rs`、`taskbar/`、`taskbar_layout.rs`、`taskbar_pins.rs`、`window_cycle.rs`、`restore_stack.rs`、`foreground.rs`、`minimize_keys.rs`、`chord_release.rs`。
   - 按键、菜单和消息循环：`start_keys.rs`、`start_keys/`、`shell_loop.rs`、`menu_letters.rs`、`menu_icons.rs`。
   - 开始菜单和搜索：`start_menu.rs`、`start_menu/`、`app_catalog.rs`、`start_focus.rs`、`start_ime.rs`、`update_entries.rs`、`product_entries.rs`、`native_tools.rs`。
   - 输入法：`keyboard.rs`、`keyboard/`。
   - 网络、声音、蓝牙、日历和电源面板：`net_flyout.rs`、`net_flyout/`、`flyouts.rs`、`flyouts/`、`power_flyout.rs`。
   - 控制面板、设置和 `shell:` 名称的路由：`control_route.rs`、`factory.rs`、`named_places.rs`。
   - 打开方式：`open_rules.rs`、`open_rules/`、`open_with_dialog.rs`、`open_with_dialog/`。
   - 启动程序、文件命令、运行、属性和权限：`launch.rs`、`file_commands.rs`、`file_commands/`、`run_launch.rs`、`run_focus.rs`、`native_props_host.rs`、`ntfs_acl.rs`、`ntfs_acl_win32_ui.rs`、`security_cli.rs`、`folder_options.rs`。
   - 文件窗口的启动、图形选择和软件绘制的后备窗口：`fm_requests.rs`、`fm_recovery.rs`、`fm_view.rs`、`fm_scroll.rs`、`gpu_probe.rs`、`fallback_explorer.rs`、`recycled_view.rs`。
   - 文件夹路由：`user_folders.rs`。
2. 启动和映像托管：`lib.rs`、`cli.rs`、`instance.rs`、`resident_service.rs`、`platform/windows/pipe.rs`、`build_info.rs`、`update.rs`、`update_quiet.rs`、`workspace/settings_panel/registry.rs`。编译时 `S2C_WINDOWS_BUILD` 为 29716，或程序就是 `C:\Windows\explorer.exe` 时，关掉更新、安装、接管、托盘、开机启动、“新变化”和“开始使用”。
3. 文件窗口（`crates/app/src` 的其余部分）：经典右键菜单（`explorer/menu/classic.rs`）、同名命令的区分（`explorer/menu/windows_menu/collisions.rs`）、“更多选项”原地展开、外壳扩展菜单的归类（`shell/rows/`）、此电脑属性的入口、属性窗口的内容、手机的规则（`remote_shell/phone.rs`）、手机被拔掉或锁定时的页面（`explorer/phone_page.rs`）、重命名以后的选择（`explorer/ops.rs`）、内置产品项目的过滤、网络位置里没有 SFTP。
4. `crates/platform`：扩展菜单的独立进程（`windows/menu/sandbox.rs`）、扩展在命令返回以后继续使用的线程（`windows/thread_ref.rs`）、只读查看回收站（`windows/recycle/read_only.rs`）、由 Windows 询问同名文件的复制和移动（`windows/fileops/perform.rs`、`windows/fileops/engine.rs`）、文件夹接口的登记和检查、驱动器状态、打开方式。
5. `crates/core`、`crates/remote`、`crates/ui`、`crates/indexd`：地址 `mtp://` 和没有写服务器的地址、手机的替换和移动、去掉 SSH（`rsa_key.rs` 删除，`sftp.rs` 只负责说明）、菜单原地展开、品牌图标、新增文字的各种语言、管道的客户端提前离开时的处理（`crates/indexd/src/pipe.rs`，文件管理器也用它）。
6. 自己的程序和共用部分：`crates/rex-ext-host`（扩展菜单的独立进程，装在 System32，把选中的每一项交给扩展，等命令做完才结束）、`crates/s2c-explorer32`（SysWOW64 里的转发程序）、`crates/s2c-classic-start`（以前的开始菜单，不随产品发布）、上一级目录的 `shared/s2c-*`。
7. `third_party/gpui-pre-windows`：窗口激活只跟随用户的操作（`activation.rs`）；图形设备按硬件、WARP、失败的顺序选择和恢复（`directx_devices.rs`）；软件绘制时不用提前深度测试，避开 29716 的 `d3d10warp.dll` 首帧崩溃（`directx_renderer.rs`，对应上游 #1043）；着色器由 `s2c-win-hardening` 编译。`third_party/gpui-pre` 只改了 `build.rs`。这些改动没有写成 `third_party/patches` 里的补丁文件，`cargo xtask gpui-patches check` 会把它们列出来。以后升级 GPUI 时，按 `git diff 06c1ea9fddf591f1c44345c741b1f3002e8a59bf HEAD -- third_party` 重新套用。
8. 构建：`.cargo/config.toml` 用 rust-lld 链接 windows-gnu 目标；`Cargo.toml` 加入 S2C 的几个 crate，去掉只给 SSH 用的条目；`crates/app/build.rs` 写入版本 10.0.29716.1001 和清单，发布版没有 12 位提交号时报错；`rust-toolchain.toml` 删除，工具链由构建环境给出。

## 5. 有意不取的部分

1. SSH 和 SFTP：`russh`、`russh-sftp`、`ring` 等不进入程序。`THIRD_PARTY_NOTICES.md` 里上游的那一段仍提到它们。
2. Arke 0.14.2 的其余部分。整体并入有 38 个文件冲突，其中图形设备的释放和重建、会话状态和界面布局的重写要重新做全部测试；“没有安装的 Arke 退出时把文件夹交还文件资源管理器”和登记的自动跟随不适合映像里的外壳。单独看过、没有取的修复：`380c5c0a`（这里已有自己的修正）；`03a7cd5c`（映像的前台锁定时间是 0，菜单打开的程序本来就能到前面）；`350d00ae` 和 `ad06ac49`（超过 260 个字符的移动，重写约 1,100 行）；`ced52cce`（手机连接的同步文件夹，映像里没有这个应用）。其余是界面调整、索引、预览、安装程序和 Linux。
3. WinRust 在任务栏上显示输入法图标的部分（同在 #965 里）。这里只在列表中写出输入法的名称。

## 6. 怎样核对

1. 上游提交确实在内：`git merge-base --is-ancestor 06c1ea9fddf591f1c44345c741b1f3002e8a59bf HEAD`，返回 0。
2. S2C 的全部改动：`git diff --stat 06c1ea9fddf591f1c44345c741b1f3002e8a59bf HEAD`。
3. 取自 0.14.2 的提交：`git log --format=%B 06c1ea9fddf591f1c44345c741b1f3002e8a59bf..HEAD` 里带 `cherry picked from commit` 的 12 条。
4. SV09 自己的提交：`git log --no-merges c23f2a0aa5449b41c204f5e4fd85c9f42a07ef1d..HEAD --not 06c1ea9fddf591f1c44345c741b1f3002e8a59bf`。
