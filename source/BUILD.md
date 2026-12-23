# 编译 · Building · 빌드

[中文](#zh) · [English](#en) · [한국어](#ko)

<a id="zh"></a>

## 中文

成品用的工具：

1. Rust 和 Cargo 1.100.0，`x86_64-pc-windows-gnu`。链接用它自带的 `rust-lld.exe`。
2. MinGW-w64（WinLibs，GCC 16.2.0，msvcrt，r3），它的 `mingw64\bin` 要在 PATH 里。
3. 32 位转发器还要同版本的 `i686-pc-windows-msvc` 标准库。
4. 依赖以两份 `Cargo.lock` 为准，第一次编译要联网下载。

用 PowerShell 7，在这个文件夹里运行。脚本只编译，不安装，也不改动系统。请把源码放在较短的路径下。

```powershell
.\tools\Build-SV09.ps1 -Program Arke
.\tools\Build-SV09.ps1 -Program Argus
.\tools\Build-SV09.ps1 -Program Forwarders
```

编出的文件和镜像里的位置：

1. `arke.exe` 对应 `C:\Windows\explorer.exe`，53,960,704 字节，SHA-256 `fb6ce160bf1bb5b8bbe7ea000046808ed1ccb41ef6ce69ba206b8220f93e33cb`。
2. `rex-ext-host.exe` 对应 `C:\Windows\System32\rex-ext-host.exe`，584,192 字节，SHA-256 `6920961c17012e839f6c30817b91905f7fd9821ce9d83dc88db76f0df70b5c28`。它是读第三方右键菜单用的独立进程。
3. `argus.exe` 对应 `C:\Windows\System32\Taskmgr.exe`，47,566,848 字节，SHA-256 `faca76364c3e9d38f6d87f2f171ea288b5e6b9b3e1300f0cc17947e708971790`。
4. `explorer32.exe` 和 `Taskmgr32.exe` 对应 `C:\Windows\SysWOW64` 里的 `explorer.exe`（6,144 字节）和 `Taskmgr.exe`（53,760 字节）。成品沿用 SV08 的文件，源码也没有变。

自己编出来的程序，散列可能和上面不同。工具链、文件夹名和依赖的位置都会影响结果。成品编好以后还用 [symname.py](tools/symname.py) 把链接器写进符号表的编译文件夹名换成了等长的名字，这一步不碰代码、数据和导入。

不要直接覆盖正在用的 Windows 程序。先在虚拟机里试。

测试结果：

1. Arke：外壳测试 619 个通过，0 个失败，19 个要人工跑的没有跑。其余测试 5502 个通过，2 个失败，4 个特意不跑。这 2 个在我们改动之前就失败，判断是测试电脑的环境造成的。
2. Argus：2669 个通过，0 个失败，94 个忽略，4 个会弹窗口的没有跑。上游自带的脚本测试 313 个里有 15 个不过，改动前也不过。
3. Clippy 把警告当错误：Arke 的 11 个 crate、Argus 的 9 个 crate 通过。
4. ohmyrust 静态审计不通过，绝大多数提示来自上游原有代码。`cargo-deny` 和 `cargo-machete` 没有跑。

<a id="en"></a>

## English

Tools used for the release:

1. Rust and Cargo 1.100.0, `x86_64-pc-windows-gnu`, linking with its own `rust-lld.exe`.
2. MinGW-w64 (WinLibs, GCC 16.2.0, msvcrt, r3) with its `mingw64\bin` on PATH.
3. The `i686-pc-windows-msvc` standard library of the same version for the 32-bit forwarders.
4. Dependencies as pinned in the two `Cargo.lock` files. The first build downloads them.

Run the three commands above in this folder with PowerShell 7. The script only builds. It installs nothing and changes nothing in Windows. Keep the source under a short path.

What the results become in the image:

1. `arke.exe` is `C:\Windows\explorer.exe`.
2. `rex-ext-host.exe` is `C:\Windows\System32\rex-ext-host.exe`, a separate process that reads third-party context menus.
3. `argus.exe` is `C:\Windows\System32\Taskmgr.exe`.
4. `explorer32.exe` and `Taskmgr32.exe` are `explorer.exe` and `Taskmgr.exe` in `C:\Windows\SysWOW64`. The image keeps the SV08 files. Their source has not changed.

Sizes and hashes are listed above. Your own build may have other hashes, because the toolchain, folder names and dependency paths affect the result. After the build we also used [symname.py](tools/symname.py) to replace the name of the build folder in the symbol table with another of the same length. That touches no code, data or imports.

Do not overwrite the programs of a Windows you are using. Try the result in a virtual machine first.

Test results:

1. Arke: 619 shell tests passed, 0 failed, 19 that need a person were not run. Of the other tests 5,502 passed, 2 failed and 4 were left out on purpose. The 2 failures were there before our changes and appear to come from the test computer.
2. Argus: 2,669 passed, 0 failed, 94 ignored, and 4 that open windows were not run. Of the 313 script tests from upstream, 15 fail, as they did before our changes.
3. Clippy with warnings as errors passes for 11 Arke crates and 9 Argus crates.
4. The ohmyrust static audit does not pass. Nearly all of its findings are in upstream code. `cargo-deny` and `cargo-machete` were not run.

<a id="ko"></a>

## 한국어

릴리스에 쓴 도구입니다.

1. Rust와 Cargo 1.100.0, `x86_64-pc-windows-gnu`. 링크에는 함께 들어 있는 `rust-lld.exe`를 씁니다.
2. MinGW-w64(WinLibs, GCC 16.2.0, msvcrt, r3). `mingw64\bin`이 PATH에 있어야 합니다.
3. 32비트 전달 프로그램에는 같은 버전의 `i686-pc-windows-msvc` 표준 라이브러리도 필요합니다.
4. 의존성은 두 `Cargo.lock`을 따릅니다. 처음 빌드할 때 내려받습니다.

PowerShell 7로 이 폴더에서 위의 세 명령을 실행하세요. 빌드만 하며, 설치하거나 시스템을 바꾸지 않습니다. 소스는 짧은 경로에 두세요.

이미지에서의 위치입니다.

1. `arke.exe`는 `C:\Windows\explorer.exe`입니다.
2. `rex-ext-host.exe`는 `C:\Windows\System32\rex-ext-host.exe`이며, 다른 프로그램의 오른쪽 클릭 메뉴를 읽는 별도 프로세스입니다.
3. `argus.exe`는 `C:\Windows\System32\Taskmgr.exe`입니다.
4. `explorer32.exe`와 `Taskmgr32.exe`는 `C:\Windows\SysWOW64`의 `explorer.exe`와 `Taskmgr.exe`입니다. 이미지에는 SV08의 파일을 그대로 썼고 소스도 바뀌지 않았습니다.

크기와 해시는 위에 있습니다. 직접 빌드하면 도구 모음, 폴더 이름, 의존성 위치에 따라 해시가 달라질 수 있습니다. 릴리스는 빌드한 뒤 [symname.py](tools/symname.py)로 심벌 표에 적힌 빌드 폴더 이름을 같은 길이의 다른 이름으로 바꿨습니다. 코드, 데이터, 가져오기에는 손대지 않습니다.

사용 중인 Windows의 프로그램을 덮어쓰지 마세요. 먼저 가상 머신에서 시험하세요.

테스트 결과입니다.

1. Arke: 셸 테스트 619개 통과, 실패 0개, 사람이 직접 해야 하는 19개는 실행하지 않았습니다. 나머지는 5,502개 통과, 2개 실패, 4개는 일부러 뺐습니다. 실패한 2개는 변경 전에도 실패했으며 테스트 컴퓨터의 환경 때문으로 보입니다.
2. Argus: 2,669개 통과, 실패 0개, 제외 94개. 창을 띄우는 4개는 실행하지 않았습니다. 업스트림 스크립트 테스트 313개 중 15개는 변경 전과 마찬가지로 실패합니다.
3. 경고를 오류로 처리한 Clippy는 Arke crate 11개와 Argus crate 9개에서 통과했습니다.
4. ohmyrust 정적 감사는 통과하지 못했습니다. 지적의 대부분은 업스트림 코드에 있습니다. `cargo-deny`와 `cargo-machete`는 실행하지 않았습니다.
