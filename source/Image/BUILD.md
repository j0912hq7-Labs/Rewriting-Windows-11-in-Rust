# 29716.1001 服务器转制过程

## 怎样读这份工程

先打开 [发行记录](Release.json) 和 [文件来源](SourceMap.json)。工程入口位于 `workspace/S2C_R4/qa/schemeb/postuser/n8/sxs6/`，下面用相对文件名指它里面的脚本。工厂脚本保留实际构建时的固定目录、输入散列、空目录检查和回执校验，方便追查本次构建。不同电脑需要准备原料，配置新的专用工作目录，并按依赖顺序重新生成回执。旧回执用于比对，不能充当一次新构建的证明。

**不要在日常使用的 Windows 上直接运行 WinPE 批处理或分区脚本。** 本次所有带分区、挂载及组件维护的实验都在专用虚拟机上进行。随包的 WinPE 命令保留为文本，目标是独立空白虚拟盘。用于安装成品的应答文件会保留选盘界面。

### 需要另外准备的材料

| 输入 | 对应记录 |
| --- | --- |
| 29716.1001 简体中文 x64 Server Datacenter OEMRET 原版，索引 1 | `hv08/source.json`，原始 install.wim 的 SHA-256 为 `d9e6278d649cb3371236360ea112ae00db2fed58a554aecf80688cbd1a8cfefa` |
| 旧项目 v3 IoT Enterprise 转制素材及 B1 角色分批配置 | `../server/lineage.py` 记录旧输入指纹，`workspace/S2C_29716_IoTEnterprise_B1_Extreme/configs/roles_batches.json` 记录分组 |
| 桌面集成前的 P02 组件来源、原始应用及许可、中文卫星包、WebView2、XPS 按需组件 | `../server/stock8/p02/accept.json`、`../server/stock8/p02/serviced.json`、`../server/runtime5.py`、`sv08/wim/readback.json` |
| 同版原始安装程序、启动文件与 WinPE 环境 | [成品安装文件清单](SetupFiles.json) 中除应答文件和安装映像以外的 979 项 |
| Windows x64 构建机，Python 3.12，PowerShell 7，wimlib-imagex，DISM 与 WIMGAPI，oscdimg，7-Zip，pycdlib，QEMU 及 UEFI 固件 | `master8.py`、`../drivers/pe_media.py`、`../../recompose7/optical7.py`、`../rebuild/run.py` 和本包的发行记录 |
| 桌面编译工具及对应依赖 | [Arke 构建](../DesktopBuild/BUILD-Arke.md) 与 [Argus 等构建](../DesktopBuild/README.md) |

本包提供 S2C 的桌面源码、这次转制所用的工程代码、两份应答文件及关键清单。Windows 组件、原始系统镜像、已生成的注册表配置单元、编译器和缓存需自行备齐或重新生成。仅凭一个微软原版 ISO 和这份 ZIP，不能一键复刻项目此前生成的全部中间输入。

## 从原厂内容到桌面

1. **建立独立 Server 样本。** `hvsource8.py` 核对原始安装映像。结合 `hvphase8.py`、`hvroles8.py` 和 `hvcheckpoint8.py` 处理角色分组。保留 Hyper-V 主角色、服务、管理端和所需的 RSAT 父项。分批处理后的 C1 样本保留 152 个功能，组件存储检查通过。实际命令保存在 [C1 作业文本](WinPE/boot12/QA6.CMD.txt)，回执在 `hv08/run05/summary.json`。
2. **准备桌面转制配置。** `../server/stock.py`、`../server/stockpe2.py` 和 `../server/serviced.py` 负责已有 v3 转制配置及应用供给。P02 记录了商店、购买授权和 Xbox 等应用。用 `../rebuild/meta.py`、`../rebuild/export.py`、`layout6.py`、`project6.py` 整理文件目录、权限与硬链接。检查表中有 162 处补齐的 WinSxS 路径。没有将旧版成品或启动过的虚拟机系统盘重新捕获为本次安装盘。
3. **按文件内容重建。** `hvprofile8.py` 核对共享数据流。正式样本的 64,283 条数据流中，61,740 条取自新生成的 C1 样本，其余 2,543 条取自预先核验的桌面转制素材。两路数据不重复。可查 `hv08/profile-fresh/standalone.json` 及 `hv08/catalog/`。
4. **补齐 Hyper-V 及工具。** `hvsxs8.py` 从同版 Server 核对包、清单及文件。通过 `hvlang8.py`、`hvfinal8.py` 生成[正式 WinPE 作业](WinPE/boot16/QA6.CMD.txt)，在独立盘上执行七次组件添加，包含对应的中文资源。用 `hvcapture8.py` 读取已提交并关机的离线映像。保留 144 个包标识、445 份组件清单、345 份相关文件内容，共核对 1,078 个文件。实际功能表共 151 项，Hyper-V 和管理工具默认关闭。对照 `hv08/test8/focus.json` 和 `hv08/run08/logs/table-configured.txt`。
5. **接入桌面。** 从本包 Arke 源码编译主程序，源码标识为 `f1b6b174ac12`。使用 Argus 任务管理器、32 位转发器和外壳扩展宿主。WinRust 输入法适配编译在 Arke 内。原版入口逻辑见 [native_tools.rs](../Arke/workspace-explorer/crates/app/src/s2c_shell/native_tools.rs)。`nav8.py` 将控制面板及设置目录的两个分支都指向系统 OptionalFeatures.exe，整理「关于」搜索项。`desktop8.py` 在新样本的注册表配置单元上复用桌面策略，将 storqosflt 的 Start 设为 2，并把 about 加入原有的设置页隐藏清单。
6. **组装新的 WIM。** `assemble8.py` 在 NTFS 独立目录导出映像并按 `sv08/wim/changes.wim.txt` 一次性写入桌面、应答和配置。安装盘根目录的 `autounattend.xml` 与映像内部的 `unattend.xml` 可在 [answer6](workspace/S2C_R4/qa/schemeb/postuser/owner/answer6) 查看。只有两件额外的 XPS CAB。未添加那一批服务器角色离线安装文件。
7. **交叉检查。** `check8.py` 校验文件流、权限及每组硬链接的路径。最终 WIM 含 103,381 个文件和 22,473 个目录，共 125,854 个路径，30,205 组硬链接。162 处补齐路径中 144 处仍与系统文件相连，18 处因桌面文件已替换或退出而保留原组件的独立内容。与原 Server 直接比较时，角色检查清单中有 8 处硬链接关系不同，相关内容无缺失、无散列差异。实际路径在 `hv08/test8/focus.json` 的 `delta`。与独立试装样本的比较保存在 `sv08/comparison.json`。
8. **固实压缩和制盘。** `solid8.py` 从通过复核的正式 WIM 导出 ESD。`check8.py` 按路径对比解压后数据、时间、文件流、权限与硬链接，并回读 18 项关键文件。`master8.py` 调用 Windows 原生映像接口核对单索引信息，再生成 UDF 1.02 双启动光盘。`publication8.py` 在交付目录重新读取整个 ISO，逐项比对 981 个文件、启动记录及整体 SHA-256。

## 关键命令

下列是本次生产脚本传给工具的参数顺序。示例使用便于阅读的相对路径。请在单独的工程工作区准备好输入，避免覆盖已有文件。核对原厂内容、分批角色、运行环境和桌面源码等上游步骤，不能仅靠最后三条命令完成。

```powershell
wimlib-imagex verify .\wim\install.wim
wimlib-imagex export .\wim\install.wim 1 .\esd\install.esd --solid --solid-compress=LZMS:100 --solid-chunk-size=64M --recompress --check --threads=8
wimlib-imagex verify .\esd\install.esd
```

安装树根目录放置外层应答文件，`sources` 下保留新制的 `install.esd` 作为唯一安装映像。本次指定最多 8 个线程，工具按可用内存实际使用了 2 个线程，固实压缩使用 64 MiB 分块。

### 复核光盘时的 Python 依赖

这次成品校验使用项目内已固定版本的 `pycdlib`。独立启动 Python 进程时，先在同一进程调用 `publication8.a.deps()` 验证并加载读盘库，再调用 `publication8.publish(...)`。例如，下列代码在原生产工作站的 `n8/sxs6` 目录运行，参数 `verify` 使用正式发布记录的摘要，检查已交付的 ISO。它仅适用于更名前、清理前的生产快照，需要原始目录、工具和历史回执全部在位。正式 ISO 使用英文短文件名，文件内容和散列保持不变。原始回执中仍保留制盘时的名称。仅有交付包时，请使用根目录下的 `check.py`。

```python
import publication8
publication8.a.deps()
publication8.publish("verify", "b9f34414c0f228b6d0bf50608cb0938e4674d0561de89294fc80e800ac2d7eb1")
```

### 用已交付的 ISO 检查或复制作业

用工具从成品 ISO 完整提取安装文件到一个空目录。仅提取实际光盘文件系统，跳过工具另外导出的虚拟启动目录。下面的第一条只读核对全部文件，第二条用相同的 oscdimg 制作独立的新光盘，保留 BIOS 和 UEFI 引导。需要自备同版本工具，新输出目录必须尚未创建。

```powershell
python -I -B -X utf8 Image/media.py D:\work\disc
python -I -B -X utf8 Image/media.py D:\work\disc --oscdimg D:\tools\oscdimg.exe --output D:\work\new-disc
```

这一步只处理安装介质，不能更改已压缩的系统内容。重新制盘时文件时间和 UDF 元数据可能改变整个 ISO 的摘要，核查时应同时对照文件清单。请保留与本包对应的交付摘要。
