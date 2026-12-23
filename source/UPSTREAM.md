# 上游提交与取用的代码 · Upstream commits · 업스트림 커밋

[中文](#zh) · [English](#en) · [한국어](#ko)

<a id="zh"></a>

## 中文

### 并入到哪里

1. [Arke](https://github.com/Koimsurai/Arke)，作者 Koimsurai，AGPL-3.0-only。底是 [`06c1ea9fddf591f1c44345c741b1f3002e8a59bf`](https://github.com/Koimsurai/Arke/commit/06c1ea9fddf591f1c44345c741b1f3002e8a59bf)，即 0.14.1 之后的一个提交。SV08 的底是 0.12.3（`588f33030525c7ff498f680277058dc86e836eb7`），中间的 1291 个提交全部并入。
2. [Argus](https://github.com/Ray-lea/Argus)，作者 Ray-lea，AGPL-3.0-or-later。底是 [`2eb16c73b31b26226ff003939a502355c1d247c9`](https://github.com/Ray-lea/Argus/commit/2eb16c73b31b26226ff003939a502355c1d247c9)，即 0.9.2 之后的第 3 个提交。SV08 的起点是 `acddf326d76863180b2b4ccaf1eb55c910cc7e91`，中间的 302 个提交全部并入。
3. WinRust，[HuhDept/WinRust](https://github.com/HuhDept/WinRust) 和 [The-Rustceeans/WinRust](https://github.com/The-Rustceeans/WinRust)，对照到 `ab275583cacc53ef51404bce87a325d6cff242bc`。SV08 用的是 [Lemxy/WinRust](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) 0.8.3。只取单个函数，按 MIT 使用。
4. [rustyfiles](https://github.com/gelenmedya/rustyfiles)，作者 gelenmedya，MIT，对照到 `2cb9b22ab9c733a044bc1f543732981f5aa1ab96`。只取单个函数。

从 WinRust 和 rustyfiles 取了哪些函数、取自哪个文件和提交，写在 [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) 第 3 节。

### 我们的改动

1. Arke 成品提交 `c0ea349c36c3c32f4ab9b2291a4d48034bd7cb28`。上游之上有 133 个提交，其中 12 个取自 Arke 0.14.2。共改动 412 个文件：新增 195 个，修改 215 个，删除 2 个。新增的主要是外壳，也就是桌面、任务栏和开始菜单，上游没有这一部分。
2. Argus 成品提交 `b6918bae8ed84b7cbc845a1e055f7105dad17993`。上游之上有 38 个提交，共改动 589 个文件：新增 67 个，修改 197 个，删除 325 个。删除的几乎都是上游官网的源码和说明图片，与程序无关。
3. 共用库：Arke 用的 `2bf5da3c72c0` 和 SV08 相同，Argus 用的 `72e7145edf5e` 比 SV08 多 3 个提交。
4. 完整补丁是 [arke-s2c-sv09.patch](patches/arke-s2c-sv09.patch) 和 [argus-s2c-sv09.patch](patches/argus-s2c-sv09.patch)。在上面两个上游提交上套用过，得到的源码与成品用的完全相同。`arke-shared-s2c-sv09.patch` 是空文件，表示没有改动。

### Arke 0.14.2

我们合并完以后，上游在 2026 年 12 月 22 日发布了 0.14.2（`a272bf9becaae11a505f73b8811899d1f848b0ef`）。没有整体并入，只取了 12 个修复。试合并有 38 个文件冲突，其中图形设备、会话状态和界面布局是重写，全部测试要重来；另有几处不适合当系统外壳用，例如没有安装的 Arke 退出时会把文件夹交还给文件资源管理器。取了哪些、没取哪些，写在 [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) 第 3.3 节和第 5 节。

### 12 个上游问题的结果

1. #2444 回收站有一处损坏就整页读不出：我们修，有测试。
2. #2445 同名的右键菜单命令被藏掉：我们修，有测试。
3. #2446 右键菜单读取完成后位置跳动：我们修，有测试。
4. #1043 软件渲染时 Arke 首帧崩溃：我们修，测试里真的用软件渲染画出一帧。
5. #769 同一问题在 Argus：我们修，有测试。
6. #767 用参数打开“启动应用”页后，默认页面被改掉：我们修，有测试。
7. #768 中英文都能搜到系统进程：我们修，覆盖表里的 63 个系统程序。
8. #754 刷新变慢的提示分不清原因、反复出现：我们修，有测试。
9. #1337 迟到的输入法切换打到别的窗口：按上游 #1356 的规则重写，有测试。
10. #1338 名称不是 UTF-8 的无线网络混在一起：我们修，做法和上游后来的 #1369 相同，有测试，没有上机验证。
11. #1339 WPA3 企业无线网络误弹个人密码框：算法范围与 #1357 相同，有测试，没有真实企业网络可验。
12. #1340 中英指示超时后仍显示旧状态：取自上游 #1358，有测试。

#2444 到 #1043 是 Arke 的问题，#769 到 #754 是 Argus 的，其余是 WinRust 的。

### 许可证

1. Arke 和 Argus 是 AGPL。把程序交给别人时，要同时给出对应的完整源码，就是这一份。
2. 其余第三方组件的声明在 Arke 的 [THIRD_PARTY_NOTICES.md](Arke/workspace-explorer/THIRD_PARTY_NOTICES.md)、[THIRD_PARTY_LICENSES.md](Arke/workspace-explorer/THIRD_PARTY_LICENSES.md) 和 Argus 的 [THIRD-PARTY-NOTICES.txt](Argus/argus-26100/THIRD-PARTY-NOTICES.txt)。
3. 程序还静态链接了 Rust 标准库（MIT 或 Apache-2.0）、MinGW-w64 运行库和 GCC 支持库（GPL，带运行库例外）。Arke 的清单没有写这三样，在这里补上。那份清单里的 russh 和 russh-sftp 是多写的，程序里已经没有。
4. 名称以 `s2c-` 开头的几个库是本项目自己写的，随 AGPL 程序一起提供源码。

<a id="en"></a>

## English

### What was merged

1. [Arke](https://github.com/Koimsurai/Arke) by Koimsurai, AGPL-3.0-only. Base: `06c1ea9fddf591f1c44345c741b1f3002e8a59bf`, one commit after 0.14.1. SV08 was based on 0.12.3 (`588f33030525c7ff498f680277058dc86e836eb7`). All 1,291 commits in between are merged.
2. [Argus](https://github.com/Ray-lea/Argus) by Ray-lea, AGPL-3.0-or-later. Base: `2eb16c73b31b26226ff003939a502355c1d247c9`, the third commit after 0.9.2. SV08 started from `acddf326d76863180b2b4ccaf1eb55c910cc7e91`. All 302 commits in between are merged.
3. WinRust, [HuhDept/WinRust](https://github.com/HuhDept/WinRust) and [The-Rustceeans/WinRust](https://github.com/The-Rustceeans/WinRust), compared up to `ab275583cacc53ef51404bce87a325d6cff242bc`. SV08 used [Lemxy/WinRust](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) 0.8.3. Single functions only, used under MIT.
4. [rustyfiles](https://github.com/gelenmedya/rustyfiles) by gelenmedya, MIT, compared up to `2cb9b22ab9c733a044bc1f543732981f5aa1ab96`. Single functions only.

Section 3 of [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) names each function, its file and its commit.

### Our changes

1. Arke ships at `c0ea349c36c3c32f4ab9b2291a4d48034bd7cb28`: 133 commits on top of upstream, 12 of them taken from Arke 0.14.2. 412 files differ: 195 added, 215 changed, 2 removed. Most of the new files are the shell (desktop, taskbar, Start menu), which upstream does not have.
2. Argus ships at `b6918bae8ed84b7cbc845a1e055f7105dad17993`: 38 commits on top of upstream. 589 files differ: 67 added, 197 changed, 325 removed. Nearly all of the removed files are the upstream website and its pictures.
3. Shared libraries: `2bf5da3c72c0` for Arke is the same as in SV08. `72e7145edf5e` for Argus has 3 more commits.
4. The full patches are [arke-s2c-sv09.patch](patches/arke-s2c-sv09.patch) and [argus-s2c-sv09.patch](patches/argus-s2c-sv09.patch). Applied to the upstream commits above, they give exactly the source that was built. `arke-shared-s2c-sv09.patch` is empty because nothing changed.

### Arke 0.14.2

Upstream released 0.14.2 (`a272bf9becaae11a505f73b8811899d1f848b0ef`) on December 22, 2026, after our merge was done. We took 12 fixes and left the rest. A trial merge gave conflicts in 38 files, with rewrites of the graphics device, session state and layout that would have meant repeating every test. Some of it also does not suit a system shell. Sections 3.3 and 5 of [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) list what was taken and what was not.

### Twelve upstream issues

1. Arke #2444, #2445, #2446 and #1043: fixed here, each with a test.
2. Argus #769, #767, #768 and #754: fixed here. The name search of #768 covers 63 system programs.
3. WinRust #1337: rewritten to the rule of upstream #1356, with a test.
4. WinRust #1338 and #1339: fixed here with tests, in the same way as upstream did later. Not tried on real networks.
5. WinRust #1340: taken from upstream #1358, with a test.

### Licences

1. Arke and Argus are under the AGPL. Whoever passes the programs on must pass on the complete matching source, which is this folder.
2. Notices of the other components: [THIRD_PARTY_NOTICES.md](Arke/workspace-explorer/THIRD_PARTY_NOTICES.md) and [THIRD_PARTY_LICENSES.md](Arke/workspace-explorer/THIRD_PARTY_LICENSES.md) for Arke, [THIRD-PARTY-NOTICES.txt](Argus/argus-26100/THIRD-PARTY-NOTICES.txt) for Argus.
3. The programs also link the Rust standard library (MIT or Apache-2.0), the MinGW-w64 run-time library and the GCC support library (GPL with the runtime library exception). The Arke list does not name these three. It still names russh and russh-sftp, which are no longer in the program.
4. The libraries whose names start with `s2c-` were written for this project. Their source is supplied with the AGPL programs.

<a id="ko"></a>

## 한국어

### 병합한 업스트림

1. [Arke](https://github.com/Koimsurai/Arke), Koimsurai, AGPL-3.0-only. 기준은 0.14.1 다음 커밋인 `06c1ea9fddf591f1c44345c741b1f3002e8a59bf`입니다. SV08의 기준은 0.12.3(`588f33030525c7ff498f680277058dc86e836eb7`)이었고, 그 사이 커밋 1,291개를 모두 병합했습니다.
2. [Argus](https://github.com/Ray-lea/Argus), Ray-lea, AGPL-3.0-or-later. 기준은 0.9.2 다음 세 번째 커밋인 `2eb16c73b31b26226ff003939a502355c1d247c9`입니다. SV08은 `acddf326d76863180b2b4ccaf1eb55c910cc7e91`에서 시작했고, 그 사이 커밋 302개를 모두 병합했습니다.
3. WinRust, [HuhDept/WinRust](https://github.com/HuhDept/WinRust)와 [The-Rustceeans/WinRust](https://github.com/The-Rustceeans/WinRust), `ab275583cacc53ef51404bce87a325d6cff242bc`까지 대조했습니다. SV08은 [Lemxy/WinRust](https://github.com/Lemxy/WinRust/tree/544e8c9194aee47f280dd52441d1fbc4d0aa9f1e) 0.8.3을 썼습니다. 개별 함수만 가져와 MIT 조건으로 사용합니다.
4. [rustyfiles](https://github.com/gelenmedya/rustyfiles), gelenmedya, MIT, `2cb9b22ab9c733a044bc1f543732981f5aa1ab96`까지 대조했습니다. 개별 함수만 가져왔습니다.

가져온 함수와 원본 파일, 커밋은 [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) 3절에 있습니다.

### 이 프로젝트의 변경

1. Arke는 `c0ea349c36c3c32f4ab9b2291a4d48034bd7cb28`로 빌드했습니다. 업스트림 위에 커밋 133개가 있고, 그중 12개는 Arke 0.14.2에서 가져왔습니다. 파일 412개가 다릅니다. 추가 195개, 수정 215개, 삭제 2개입니다. 새 파일은 대부분 업스트림에 없는 셸, 즉 바탕 화면·작업 표시줄·시작 메뉴입니다.
2. Argus는 `b6918bae8ed84b7cbc845a1e055f7105dad17993`로 빌드했습니다. 업스트림 위에 커밋 38개가 있고 파일 589개가 다릅니다. 추가 67개, 수정 197개, 삭제 325개입니다. 삭제한 파일은 거의 모두 업스트림 웹사이트와 그림입니다.
3. 공용 라이브러리는 Arke용 `2bf5da3c72c0`이 SV08과 같고, Argus용 `72e7145edf5e`는 커밋이 3개 더 있습니다.
4. 전체 패치는 [arke-s2c-sv09.patch](patches/arke-s2c-sv09.patch)와 [argus-s2c-sv09.patch](patches/argus-s2c-sv09.patch)입니다. 위의 업스트림 커밋에 적용하면 빌드에 쓴 소스와 똑같아집니다. `arke-shared-s2c-sv09.patch`는 변경이 없어 비어 있습니다.

### Arke 0.14.2

병합을 마친 뒤인 2026년 12월 22일에 업스트림이 0.14.2(`a272bf9becaae11a505f73b8811899d1f848b0ef`)를 냈습니다. 수정 12개만 가져왔습니다. 시험 병합에서 파일 38개가 충돌했고, 그래픽 장치·세션 상태·레이아웃이 새로 작성되어 모든 테스트를 다시 해야 했습니다. 시스템 셸에 맞지 않는 부분도 있었습니다. 자세한 목록은 [S2C-UPSTREAM.md](Arke/workspace-explorer/S2C-UPSTREAM.md) 3.3절과 5절에 있습니다.

### 업스트림 이슈 12개

1. Arke #2444, #2445, #2446, #1043: 여기서 고쳤고 각각 테스트가 있습니다.
2. Argus #769, #767, #768, #754: 여기서 고쳤습니다. #768의 이름 검색은 시스템 프로그램 63개를 다룹니다.
3. WinRust #1337: 업스트림 #1356의 규칙대로 다시 썼고 테스트가 있습니다.
4. WinRust #1338, #1339: 여기서 고쳤고 테스트가 있습니다. 업스트림도 나중에 같은 방식으로 고쳤습니다. 실제 네트워크에서는 확인하지 못했습니다.
5. WinRust #1340: 업스트림 #1358에서 가져왔고 테스트가 있습니다.

### 라이선스

1. Arke와 Argus는 AGPL입니다. 프로그램을 남에게 줄 때는 대응하는 전체 소스, 곧 이 폴더를 함께 줘야 합니다.
2. 다른 구성 요소의 고지는 Arke의 [THIRD_PARTY_NOTICES.md](Arke/workspace-explorer/THIRD_PARTY_NOTICES.md), [THIRD_PARTY_LICENSES.md](Arke/workspace-explorer/THIRD_PARTY_LICENSES.md)와 Argus의 [THIRD-PARTY-NOTICES.txt](Argus/argus-26100/THIRD-PARTY-NOTICES.txt)에 있습니다.
3. 프로그램에는 Rust 표준 라이브러리(MIT 또는 Apache-2.0), MinGW-w64 런타임, GCC 지원 라이브러리(런타임 예외가 붙은 GPL)도 정적으로 링크되어 있습니다. Arke의 목록에는 이 세 가지가 빠져 있어 여기에 적습니다. 목록에 남아 있는 russh와 russh-sftp는 프로그램에 더 이상 없습니다.
4. 이름이 `s2c-`로 시작하는 라이브러리는 이 프로젝트에서 직접 만들었으며, AGPL 프로그램과 함께 소스를 제공합니다.
