# 29716.1001 任务管理器与桌面配套源码

从总包解压后，`Argus`、`WinRust` 和 `DesktopBuild` 是本说明覆盖的三个目录。Arke 主工程由总包另行提供。**只在独立构建目录中操作，不要覆盖当前电脑的 Windows 程序。**

## 源码和程序的对应关系

| 镜像中位置 | 工作目录和源码 | 原构建 |
| --- | --- | --- |
| `Windows/System32/Taskmgr.exe` | `Argus/argus-26100/src-gpui`，Argus 0.8.0 主程序 | ag08a，64 位 GNU |
| `Windows/SysWOW64/Taskmgr.exe` | `Argus/argus-26100/crates/s2c-taskmgr32`，1.0.0 转发器 | ag02g，32 位 MSVC 目标 |
| `Windows/SysWOW64/explorer.exe` | Arke 的 `workspace-explorer/crates/s2c-explorer32`，1.0.0 转发器 | q09z9bb，32 位 MSVC 目标 |
| `Windows/System32/rex-ext-host.exe` | Arke 的 `workspace-explorer/crates/rex-ext-host`，1.0.0 外壳扩展宿主 | q09z9bb，64 位 GNU |
| `Program Files/S2C/LICENSE-WinRust-MIT.txt` | `WinRust/upstream/LICENSE-MIT`，对应 Arke 内的输入法识别代码 | WinRust 0.8.3 |

`argus-26100` 只是沿用的工程目录名。本次构建号为 29716，四件程序的文件版本资源均为 10.0.29716.1001。原始长度、SHA-256、具体目标和编译命令见 `components.json`。这里只核对这四件程序、WinRust 引用和许可。Windows 本身、微软原厂组件和第三方商店应用的源代码没有随附。

## 在 Windows 上编译

原编译环境为 Rust 和 Cargo 1.100.1，宿主目标 `x86_64-pc-windows-gnu`，使用 Rust LLD 和 MinGW 的 `dlltool.exe`。32 位转发器另需同版 `i686-pc-windows-msvc` 目标标准库。先准备可用的 Rust 工具链、相应目标库和 Cargo 离线缓存。`ArgusRegistry.json` 列出了原记录的 551 份 crate 散列，已逐件匹配 Cargo.lock。锁文件跨平台共含 888 个带散列的依赖项。源码包不含依赖缓存、编译工具或 Windows 镜像。

四项构建分别在独立的 PowerShell 进程中进行，避免继承上一项的环境变量。每个进程先执行这段公共设置。

```powershell
$env:S2C_WINDOWS_BUILD = '29716'
$env:CARGO_NET_OFFLINE = 'true'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP ([Guid]::NewGuid().ToString())
$sysroot = (rustc --print sysroot).Trim()
$lld = Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe'
if (-not (Test-Path -LiteralPath $lld -PathType Leaf)) { throw '请核对 GNU 工具链与 rust-lld' }
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $lld
$env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_LINKER = $lld
```

### 任务管理器

在 `Argus/argus-26100` 中执行，输出为目标目录下的 `release/argus.exe`。

```powershell
$env:ARGUS_LOCALE = 'en-US'
$env:ARGUS_BUILD_METADATA = 'r4.cda1ea66c1f8'
cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu
cargo build --offline --release --locked -j 4 -p argus --bin argus
```

### 32 位任务管理器转发器

在 `Argus/argus-26100` 中执行。对应的是旧批次中沿用的转发器，它的七件直接源码、两个本地依赖工程、根清单及锁文件已经逐件对照。

```powershell
$env:ARGUS_LOCALE = 'en-US'
$env:ARGUS_BUILD_METADATA = 'r4.ebb80c3ab9ed'
$env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUSTFLAGS = '-C linker-flavor=lld-link -C link-arg=/DEBUG:NONE'
cargo build --offline --release --locked -j 1 -p s2c-taskmgr32 --bin Taskmgr32 --target i686-pc-windows-msvc
```

### 32 位资源管理器转发器

在总包 Arke 的 `workspace-explorer` 内执行。两个 32 位输出均位于目标目录的 `i686-pc-windows-msvc/release`。原构建将 32 位库放在独立 sysroot，以上和以下命令假设该目标库已安装到当前同版 Rust 工具链。

```powershell
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_PROFILE_RELEASE_PANIC = 'abort'
$env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUSTFLAGS = '-C linker-flavor=lld-link -C panic=abort -C opt-level=z -C link-arg=/DEBUG:NONE'
cargo build --locked --offline -p s2c-explorer32 --bin explorer32 --target i686-pc-windows-msvc --release
```

### 64 位外壳扩展宿主

也在 Arke 的 `workspace-explorer` 中执行。输出为目标目录下的 `release/rex-ext-host.exe`。

```powershell
$env:CARGO_BUILD_JOBS = '1'
$env:ARKE_COMMIT = '8e7159a7419c'
$env:ARKE_CHANNEL = 'stable'
cargo build --locked --offline --release -p rex-ext-host --bin rex-ext-host
```

## 版本来源、修改与许可

- Argus 上游为 [Ray-lea/Argus](https://github.com/Ray-lea/Argus)，工程版本 0.8.0，AGPL-3.0-or-later。保留了 `Argus/argus-26100/LICENSE`、`THIRD-PARTY-NOTICES.txt` 和各依赖许可。项目归档未给出可独立确认的 Argus 上游精确提交号。2026 年 12 月 20 日的 S2C 修改去除了任务管理器的 AI、MCP 和连接入口，保留原更新入口限制。与旧源码相比改动 93 件、删除 35 件。原有手册和测试用图可能反映早期界面。
- 交付工程取自已核验的 29716 SV05 桌面源码包。在原归档的 2,214 件 Rust 工程文件中，2,212 件保持原始字节，包括全部 Rust 源文件和锁文件。2026 年 12 月 21 日整理源码时将 `.cargo/config.toml` 的机器专用路径改为可覆盖的 `rust-lld.exe`，并把下述上游压缩包展开。原归档外层两件旧版内部打包工具未收录。原工程清单见 `ArgusOriginal.sha256`，整理后的文件以 `SHA256SUMS` 为准。
- `crates/argus-service/vendor/pawnio` 保留 [PawnIO.Modules 0.2.11](https://github.com/namazso/PawnIO.Modules/tree/0.2.11) 的 LGPL-2.1-or-later 许可、六件供编译时嵌入的已编译模块和 37 件对应源代码及工程资料。原始 `source-0.2.11.tar.gz` 展开为 `PawnIO.Modules-0.2.11` 子目录，两个 Linux 编译工具 RPM 未分发。模块及两份 CPU 测试样本是二进制输入，其路径见 `components.json`。没有附带驱动安装器。源代码还含原版字体、图标、托盘帧和文档素材，许可见对应目录及第三方声明。
- `s2c-taskmgr32` 的 Cargo 清单标为 MIT 或 Apache-2.0。Arke 的工作区清单为 AGPL-3.0-only，各子项目及本地依赖以各自声明为准。随总包提供的 Arke 工作树中，两件配套程序及直接依赖的 18 个文件与原配套归档逐件相同，见 `ArkeCompanions.sha256`。
- 输入法识别改编自 [Lemxy/WinRust](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) 0.8.3 的 `plugins/topbar/src/lang.rs` 第 15–33 行和第 225–234 行，采用 MIT 许可。保留作者署名、上游文件、原 Cargo 清单和实际集成的 `adapted/winrust_input.rs`。该文件需随 Arke 的 `s2c_shell/keyboard` 模块编译。仅收录本版所用部分，没有提供完整 WinRust 启动器工程。

## 不启动程序的复核

在总包中找到本目录，从它的上一级运行 `python -I -B -X utf8 DesktopBuild/verify.py`。追加包含 `workspace-explorer` 与 `shared` 两个目录的 Arke 源码根路径，可同时核验配套程序源码、输入法改编文件和 MIT 文本。若总包调整了相对路径，请先进入包含这三个桌面目录的位置。

本次整理核对了四件原程序、原始构建回执和源码散列，未在整理时重新编译。不同工具链、路径和构建环境可能导致程序字节差异。
