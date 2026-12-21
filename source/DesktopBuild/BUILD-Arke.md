# 编译 Arke 29716.1001

本入口对应 Arke 0.12.3 的 menu08 原始源码。脚本在独立副本编译，保留原工程里的链接器路径，只在构建子进程内覆盖它。不会启动 Arke 或替换 Windows 文件。

## 先核对源码

保持解压后的 `Arke/workspace-explorer`、`Arke/shared`、`Arke/build_arke.py` 与 `DesktopBuild/Build-Arke29716.ps1` 相对位置。请在解压根目录打开 PowerShell。

```powershell
.\DesktopBuild\Build-Arke29716.ps1 -Mode Check
```

这一步不需要 Rust、Python 或网络。原始树共 1,572 件，SHA-256 为 `f1b6b174ac12ffbbf69d0030ffc80037c0174b2005f6229bfb08e51b89211fab`。不要先改 `.cargo/config.toml`。脚本用这份树的摘要绑定本次构建标识，修改过的工作树会被识别出来。若目录另有安排，使用 `-ArkeRoot` 指向含上述三个条目的文件夹。

只读预检使用 PowerShell 7.6.11。请在既有执行策略允许本地脚本的环境中使用。脚本语法要求至少 5.1，本次 Windows PowerShell 5.1 环境禁止脚本执行，未完成该环境下的运行验证。

## 准备离线环境

- Windows x64、PowerShell 5.1 或以上。原工具链为 Rust 和 Cargo 1.100.1，宿主目标 `x86_64-pc-windows-gnu`，包含对应标准库和 `rust-lld.exe`。请指定实际工具链的 `bin` 目录，避免传入 rustup 代理所在的目录。
- 原编译使用 WinLibs GCC 16.2.0 MSVCRT r3 的 `mingw64`。脚本核对 `bin/dlltool.exe` 及 `x86_64-w64-mingw32/lib/libimm32.a`。原始导入库为 108,018 字节，SHA-256 为 `0a332b0abc3d95f40689d339435c50a5c2a2a381dce141887b1860432c020de8`，脚本将它复制到新建的独立 `imm` 目录。
- 请准备含 `registry/cache` 和 `registry/index` 的 crates.io 稀疏缓存，索引目录为 `index.crates.io-1949cf8c6b5b557f`。锁文件跨平台含 756 份带校验值的依赖。原构建缓存有 615 份 crate、669 份索引和一份配置。源码包未附工具链和缓存。脚本只复制锁文件对应的缓存输入，不复制账号、凭据或 Cargo 的用户配置。

下面的路径是示例。将三个输入目录和一个现有工作目录改成自己的路径。工作目录应在源码、工具链和缓存之外，优先选择有足够空间的短路径。

```powershell
$inputs = @{
    RustBin   = 'D:\Rust\stable-x86_64-pc-windows-gnu\bin'
    MinGWBin  = 'D:\WinLibs\mingw64\bin'
    CargoHome = 'D:\CargoOffline'
}
$work = 'D:\ArkeBuilds'
.\DesktopBuild\Build-Arke29716.ps1 @inputs -Mode Tools
.\DesktopBuild\Build-Arke29716.ps1 @inputs -WorkParent $work -Mode Build
```

`Tools` 只检查原源码、六件工具及库、已有锁定依赖的散列，不会调用 Cargo。只有通过离线依赖解析才能确认缓存完整。`Build` 在工作目录内生成独立的 `arke29716-*` 子目录，先核对元数据，再构建 `target/release/arke.exe`，最后显示程序版本核对结果与 SHA-256。仅检查离线依赖时，把 `Build` 换成 `Metadata`。运行桌面模块测试时使用 `Test`。这三种模式各自新建工作目录，测试模式会编译并运行测试代码。

## 本轮构建参数与证据

脚本固定 `S2C_WINDOWS_BUILD=29716`、`ARKE_COMMIT=f1b6b174ac12`、`ARKE_CHANNEL=stable` 和空的 `ARKE_RELEASES_REPO`。提交标识取自本次源码树摘要。脚本给子进程指定 `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`，并将链接方式、自带链接库选项和独立 `imm` 路径用 U+001F 连接成 `CARGO_ENCODED_RUSTFLAGS`。并行度为 6，禁用增量编译和联网。以下命令由入口在准备好的环境中执行。

```text
cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-gnu --locked --offline
cargo build --release -p arke-app --bin arke --locked --offline
cargo test --release -p arke-app --lib --locked --offline -- --test-threads=1 s2c_shell::
```

原始发布记录中的目标平台元数据有 530 个包。原版程序为 x64，文件版本 10.0.29716.1001，46,157,824 字节，SHA-256 为 `9bbc29598ffb07dc173ec322e27d4df6379d9633827ce787b9654c08177d7a02`。原桌面模块测试通过 390 项、失败 0 项、忽略 14 项。新入口交付前只做了静态核对和只读检查，未通过它重新编译或运行测试。独立复建时，路径等环境差异可能影响二进制散列。
