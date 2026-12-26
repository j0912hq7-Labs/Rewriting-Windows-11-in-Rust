/* os-i18n.js — Trilingual localization dictionary (zh-CN, en, ko) for RustWindows11 Web OS */
(() => {
  'use strict';

  const DICT = {
    'zh-CN': {
      langLabel: '中',
      langName: '简体中文',
      bezel: {
        brand: 'SV09 · 29716.1001',
        simBadge: '网页交互演示',
        crashTest: '模拟 1 秒自愈',
        fullscreen: '全屏体验',
        exitFullscreen: '退出全屏',
        shortcutHint: '焦点内快捷键: Ctrl+Space / Alt+S 开始菜单 · Alt+Q 切换窗口',
        statusRunning: 'Arke 桌面运行中',
        statusRecovering: '正在恢复外壳...'
      },
      desktop: {
        icons: {
          thispc: '此电脑',
          arke: 'Arke 文件',
          argus: 'Argus 任务管理器',
          terminal: 'PowerShell 7',
          settings: '控制面板 & 材质',
          arch: 'SV09 架构 & 画图',
          footage: 'SV09 实录',
          recycle: '回收站'
        },
        wallpaperClassic: 'SV09 深空极光',
        wallpaperVenom: '黑曜液态金属',
        context: {
          refresh: '刷新桌面',
          newFolder: '新建文件夹',
          openTerminal: '在此处打开 PowerShell 7',
          openTaskmgr: '打开 Argus 任务管理器',
          toggleWallpaper: '切换壁纸材质',
          crashShell: '模拟 1 秒自愈'
        },
        newFolderName: '新建文件夹'
      },
      taskbar: {
        start: '开始',
        searchPlaceholder: '搜索应用、命令、huatu...',
        trayIme: '切换语言 / IME (中 / EN / 한)',
        trayQuick: '快捷设置',
        trayFirewallOn: '防火墙已开启 (安全)',
        trayFirewallOff: '防火墙已关闭 (存在风险)',
        trayClockTitle: '系统时间'
      },
      quickSettings: {
        title: '快捷设置',
        wifi: 'WLAN (SV09-Lab)',
        bluetooth: '蓝牙 (虚拟设备)',
        firewall: 'Windows 防火墙',
        firewallOn: '已开启 · 全配置文件受保护',
        firewallOff: '已关闭 · 建议立即开启',
        volume: '主音量',
        openSettings: '打开控制面板 & 材质实验室'
      },
      startMenu: {
        searchPlaceholder: '输入应用名或拼音 (如 huatu, arke, argus, footage)...',
        pinnedTitle: '已固定应用',
        resultsTitle: '搜索结果 (按 Enter 启动首项)',
        noResults: '未找到匹配的应用或命令',
        footerBadge: 'Windows 11 IoT Enterprise · 29716.1001 · Arke 0.14.1+12 + Argus 0.9.2',
        launchHint: '打开',
        items: {
          arke: { name: 'Arke 文件管理器', desc: 'Rust GPUI 多标签文件浏览与桌面临时投送', keywords: 'arke files explorer wenjian 文件 资源管理器' },
          argus: { name: 'Argus 任务管理器', desc: '实时进程、性能曲线、启动项管理与外壳恢复', keywords: 'argus taskmgr task manager renwu 任务管理器 进程' },
          terminal: { name: 'PowerShell 7 终端', desc: 'SV09 编译、防火墙指令与任务终止 CLI', keywords: 'ps powershell cmd terminal zhongduan 终端 命令行' },
          settings: { name: '控制面板 & 材质实验室', desc: 'SV09 联网前安全检查与非牛顿液态金属参数调节', keywords: 'settings control firewall lab shezhi 设置 控制面板 防火墙 材质' },
          arch: { name: 'SV09 架构图', desc: 'Arke / Argus / Windows 29716.1001 三层架构总览', keywords: 'arch architecture jiagou 架构 sv09' },
          footage: { name: 'SV09 实录', desc: 'VM 实机录屏回放与验证遥测证据 (explorer/Taskmgr/362.1ms)', keywords: 'footage video media shilu 实录 视频 录屏 vm' },
          paint: { name: '画图 (Paint)', desc: '支持黑曜液金/液态钛/Rust余烬笔刷的触控画板', keywords: 'paint huatu draw 画图 绘画' }
        }
      },
      switcher: {
        title: '窗口切换 (Alt+Tab / Alt+Q)',
        empty: '当前没有打开的窗口',
        minimized: '已最小化',
        active: '当前焦点',
        closeHint: '点击切换 · Esc 关闭'
      },
      mobileDock: {
        desktop: '桌面',
        start: '开始',
        windows: '窗口',
        quick: '快捷',
        noWindows: '暂无打开的窗口'
      },
      recovery: {
        title: 'Winlogon → ShellAppRuntime.exe 作业对象看护触发',
        desc: '检测到 explorer.exe 意外终止，正在重建 Arke 任务栏与桌面图标（已打开窗口保持不丢）...',
        doneTitle: 'Arke 桌面外壳已自动恢复',
        doneDesc: '耗时约 1.0 秒 · 所有应用窗口状态完整保留',
        elapsedPrefix: '自愈计时'
      },
      winControls: {
        minimize: '最小化',
        maximize: '最大化',
        restore: '还原',
        close: '关闭'
      },
      apps: {
        arke: {
          title: 'Arke 文件管理器',
          newTab: '新建标签页',
          closeTab: '关闭标签页',
          sidebarTitle: '快速访问',
          places: {
            desktop: '桌面',
            thispc: '此电脑',
            windows: 'C:\\Windows',
            source: 'source\\Arke',
            recycle: '回收站'
          },
          toolbar: {
            newFolder: '新建文件夹',
            sendToDesktop: '发送到桌面',
            up: '上一级',
            inspector: '属性'
          },
          columns: {
            name: '名称',
            type: '类型',
            size: '大小',
            modified: '说明 / 路径'
          },
          inspectorTitle: '属性检查器',
          inspectorEmpty: '选择一个文件或目录以查看 SV09 构件详情',
          sentToast: '已将快捷图标投送到桌面',
          alreadyOnDesktop: '桌面已存在该图标',
          folderCreated: '已新建文件夹',
          types: {
            folder: '文件夹',
            rust_pe: 'Rust · PE',
            exe: 'Win32 · PE',
            esd: 'ESD',
            xml: 'XML',
            rs: 'Rust',
            toml: 'TOML',
            drive: 'NTFS'
          }
        },
        argus: {
          title: 'Argus 任务管理器',
          simBadge: '网页交互演示',
          tabs: {
            processes: '进程',
            performance: '性能',
            startup: '启动应用'
          },
          searchPlaceholder: '搜索进程 (如 资源管理器 / explorer / argus)...',
          endTask: '结束任务',
          cols: {
            name: '进程名称',
            pid: 'PID',
            cpu: 'CPU',
            mem: '内存',
            role: '子系统 / 状态'
          },
          processNames: {
            explorer: '资源管理器 (Arke GPUI 外壳)',
            taskmgr: 'Argus 任务管理器',
            rex: 'REX 扩展宿主 (rex-ext-host.exe)',
            shellruntime: '外壳作业看护 (ShellAppRuntime.exe)',
            dwm: '桌面窗口管理器 (dwm.exe)',
            svchost: 'Windows 服务宿主 (svchost.exe)',
            winlogon: 'Windows 登录与生命周期管理'
          },
          perf: {
            cpuTitle: 'CPU · 8 核 16 线程 (x64)',
            memTitle: '内存 · 16.0 GB DDR5',
            gpuTitle: 'WebGL2 GPU · 帧耗时与调度',
            utilization: '利用率 (演示采样)',
            committed: '已提交 (演示采样)',
            frameTime: '渲染帧耗时',
            nominal: '正常 (<16.7ms)'
          },
          startupCols: {
            name: '启动项名称',
            publisher: '来源',
            status: '状态'
          },
          startupEnabled: '已启用',
          startupDisabled: '已禁用',
          endTaskBlocked: '核心系统进程受保护，请尝试结束 explorer.exe 体验 1 秒外壳自愈。',
          recoveringHint: '外壳正在恢复中...'
        },
        terminal: {
          title: 'PowerShell 7 终端 (SV09)',
          simBadge: '网页交互演示',
          banner: 'PowerShell 7.4.6 · Windows 11 IoT Enterprise (29716.1001 · SV09) [网页交互演示]\n输入 "help" 查看可用 SV09 命令，或尝试 "taskkill /f /im explorer.exe" / "netsh advfirewall set allprofiles state on"。',
          prompt: 'PS C:\\SV09\\source>',
          runBtn: '运行',
          quickCmdsLabel: '快捷指令:',
          helpText: [
            '可用命令:',
            '  help                                          显示此帮助列表',
            '  ver | sysinfo                                 显示 SV09 系统与 Rust 组件版本',
            '  .\\tools\\Build-SV09.ps1 -Program Arke          模拟编译 Arke (GPUI 外壳与文件管理器)',
            '  .\\tools\\Build-SV09.ps1 -Program Argus         模拟编译 Argus (任务管理器)',
            '  .\\tools\\Build-SV09.ps1 -Program Forwarders    模拟编译 Win32 转发器',
            '  netsh advfirewall set allprofiles state on    开启系统防火墙 (红盾 -> 绿盾)',
            '  netsh advfirewall set allprofiles state off   关闭系统防火墙',
            '  taskkill /f /im explorer.exe                  强行结束桌面，触发 1 秒自愈恢复',
            '  sv09-selfcheck                                执行 SV09-SelfCheck 完整性校验',
            '  dir | ls                                      列出当前目录内容',
            '  clear | cls                                   清空终端输出'
          ].join('\n'),
          unknownCmd: '无法识别的命令: "{cmd}"。输入 "help" 查看受支持的 SV09 命令。',
          firewallOnOut: '确定。\n[SV09 防火墙] 域、专用、公用配置文件均已设为 ON —— 安全盾牌已切换为绿色受保护状态。',
          firewallOffOut: '确定。\n[SV09 防火墙] 全部配置文件已设为 OFF —— 安全盾牌已切换为红色警告状态。',
          taskkillOut: '成功: 已终止进程 "explorer.exe"，PID 为 4120。\n[Winlogon] ShellAppRuntime.exe 作业对象触发 1 秒重启恢复...',
          selfcheckOut: [
            '[SV09-SelfCheck] Build: 29716.1001-SV09-x64-zh-CN (网页交互演示)',
            '[PASS] Arke explorer.exe        53.96 MB · GPUI Shell & File Explorer',
            '[PASS] Argus Taskmgr.exe        47.57 MB · Process & Perf Monitor',
            '[PASS] rex-ext-host.exe         584.00 KB · C:\\Windows\\System32\\rex-ext-host.exe',
            '[PASS] ShellAppRuntime.exe      1.75 MiB (1,832,688 bytes) · Winlogon Job Object',
            '[PASS] WebView2 Runtime         已保留 · 应用网页渲染正常',
            '[INFO] 防火墙默认状态由联网前四步控制，当前状态: {fw}'
          ].join('\n'),
          fwStateOn: '已开启 (安全)',
          fwStateOff: '未开启 (建议开启)'
        },
        settings: {
          title: '控制面板 & 材质实验室',
          secTitle: 'SV09 联网前四项安全设置',
          secDesc: 'SV09 默认空密码自动登录且关闭防火墙与 UAC。在此核验并同步状态（与终端命令实时联动）。',
          checks: {
            adminPwd: 'Administrator 账户密码',
            adminPwdSet: '已设置强密码',
            adminPwdEmpty: '空密码 (存在风险)',
            autoLogon: 'AutoAdminLogon 自动登录',
            autoLogonOff: '已关闭 (REG_SZ = 0)',
            autoLogonOn: '已开启 (默认自动登录)',
            firewall: 'Windows Defender 防火墙',
            firewallOn: '绿盾 · 全配置文件已开启',
            firewallOff: '红盾 · 默认已关闭',
            uac: '用户账户控制 (EnableLUA)',
            uacOn: '已开启 (EnableLUA = 1)',
            uacOff: '已关闭 (默认关闭)'
          },
          applyBtn: '应用全部安全基线',
          appliedToast: '已应用 SV09 联网前安全基线，系统托盘盾牌已同步。',
          labTitle: '活体黑曜液态金属与稀有金属实验室',
          labDesc: '实时驱动页面顶部非牛顿流体 WebGL2 物理着色器与桌面液态金属壁纸。',
          presets: {
            'obsidian-symbiote': '黑曜液态金属',
            'liquid-titanium': '液态钛金属',
            'palladium-ember': '钯金余烬',
            'iridium-obsidian': '深空铱金'
          },
          sliders: {
            viscosity: '静态粘度 (Viscosity)',
            shearThreshold: '剪切增稠阈值 (Shear)',
            tension: '表面张力 (Tension)',
            emberGlow: 'Rust 余烬辉光 (Ember)'
          },
          engineActive: '已连接 WebGL2 实时流体引擎',
          engineFallback: '纯界面模式 (流体引擎静态或降级，参数已保存)'
        },
        arch: {
          title: 'SV09 架构 & 画图',
          tabArch: '三层架构总览',
          tabPaint: '画图 (Paint)',
          archHeading: '从 Windows Server 29716.1001 重构的 Rust 桌面栈',
          layers: [
            {
              id: 'arke',
              name: 'Arke GPUI 外壳层',
              badge: '1,291 上游提交 · explorer.exe (53.96 MB)',
              desc: '全面接管桌面图标、任务栏、开始菜单（支持拼音首字母/全拼检索）、Alt+Tab / Win+Tab 缩略图及多标签文件管理器。'
            },
            {
              id: 'argus',
              name: 'Argus 系统监控层',
              badge: '302 上游提交 · Taskmgr.exe (47.57 MB)',
              desc: '提供实时进程检索、多核 CPU/内存/GPU 曲线绘制与启动项持久化控制，并与外壳生命周期联动。'
            },
            {
              id: 'win',
              name: 'Windows 29716.1001 内核与 Win32 层',
              badge: 'IoT Enterprise x64 · 原生驱动兼容',
              desc: '保留 NT 内核、设备驱动、Win32 API、控制面板及 WebView2，同时通过 Winlogon 作业对象 (ShellAppRuntime.exe · 1.75 MiB) 实现约 1 秒外壳自愈。'
            }
          ],
          paint: {
            brushes: {
              venom: '黑曜液金',
              titanium: '液态钛',
              ember: 'Rust 余烬'
            },
            sizeLabel: '粗细',
            undo: '撤销',
            clear: '清空画布',
            hint: '直接在此画布上绘制（已启用触控防误滑隔离）'
          }
        },
        footage: {
          title: 'SV09 实录',
          badge: 'VM 实机验证录屏',
          listHeading: '已验证实机录屏片段',
          telemetryHeading: 'QEMU / WHPX 实测构建遥测 (29716.1001)',
          metrics: [
            { label: 'explorer.exe (Arke)', val: '53.96 MB' },
            { label: 'Taskmgr.exe (Argus)', val: '47.57 MB' },
            { label: 'ShellAppRuntime.exe', val: '1.75 MiB' },
            { label: 'VM 自愈实测耗时', val: '362.1 ms' }
          ],
          clips: {
            start: { title: '开始菜单与拼音检索', desc: '单按 Win 键打开开始菜单，输入 huatu 回车直接启动画图。' },
            switch: { title: 'Alt+Tab / Win+Tab 切换', desc: '实时窗口缩略图切换、键盘焦点流转与音量控制。' },
            arke: { title: 'Arke 多标签文件管理器', desc: '新建标签页、快速跳转与文件直接投送到桌面。' },
            argus: { title: 'Argus 任务管理器', desc: '实时进程筛选、性能指标监控与启动项持久化开关。' },
            recover: { title: '362.1 ms 外壳自愈恢复', desc: '强行终止 explorer.exe 后由 Winlogon 作业对象自动拉起，已开窗口不丢。' },
            firewall: { title: '一条命令开启防火墙', desc: '执行 netsh advfirewall set allprofiles state on，状态切换为全配置绿盾。' },
            boot: { title: '冷启动到 Arke 桌面', desc: 'Windows 11 IoT Enterprise 29716.1001 (SV09) 从开机到桌面就绪。' },
            setup: { title: '离线 U 盘安装实录', desc: '测试环境下从点下一步到完成安装共 6 分 41 秒，仅需选一次磁盘。' }
          }
        }
      }
    },

    'en': {
      langLabel: 'EN',
      langName: 'English',
      bezel: {
        brand: 'SV09 · 29716.1001',
        simBadge: 'Web Simulation',
        crashTest: 'Simulate 1s Recovery',
        fullscreen: 'Fullscreen',
        exitFullscreen: 'Exit Fullscreen',
        shortcutHint: 'Focused shortcuts: Ctrl+Space / Alt+S Start · Alt+Q Switcher',
        statusRunning: 'Arke Shell Active',
        statusRecovering: 'Recovering Shell...'
      },
      desktop: {
        icons: {
          thispc: 'This PC',
          arke: 'Arke Files',
          argus: 'Argus Taskmgr',
          terminal: 'PowerShell 7',
          settings: 'Settings & Lab',
          arch: 'SV09 Arch & Paint',
          footage: 'Real Footage',
          recycle: 'Recycle Bin'
        },
        wallpaperClassic: 'SV09 Dark Aurora',
        wallpaperVenom: 'Obsidian Liquid Metal',
        context: {
          refresh: 'Refresh Desktop',
          newFolder: 'New Folder',
          openTerminal: 'Open PowerShell 7 Here',
          openTaskmgr: 'Open Argus Taskmgr',
          toggleWallpaper: 'Switch Wallpaper Material',
          crashShell: 'Simulate 1s Recovery'
        },
        newFolderName: 'New Folder'
      },
      taskbar: {
        start: 'Start',
        searchPlaceholder: 'Search apps, commands, huatu...',
        trayIme: 'Switch Language / IME (中 / EN / 한)',
        trayQuick: 'Quick Settings',
        trayFirewallOn: 'Firewall ON (Protected)',
        trayFirewallOff: 'Firewall OFF (At Risk)',
        trayClockTitle: 'System Clock'
      },
      quickSettings: {
        title: 'Quick Settings',
        wifi: 'Wi-Fi (SV09-Lab)',
        bluetooth: 'Bluetooth (Virtual)',
        firewall: 'Windows Firewall',
        firewallOn: 'Active · All profiles protected',
        firewallOff: 'Disabled · Enable before online',
        volume: 'Volume',
        openSettings: 'Open Settings & Material Lab'
      },
      startMenu: {
        searchPlaceholder: 'Type app name or pinyin (huatu, arke, argus, footage)...',
        pinnedTitle: 'Pinned Apps',
        resultsTitle: 'Search Results (Enter to launch top match)',
        noResults: 'No matching apps or commands found',
        footerBadge: 'Windows 11 IoT Enterprise · 29716.1001 · Arke 0.14.1+12 + Argus 0.9.2',
        launchHint: 'Open',
        items: {
          arke: { name: 'Arke Files', desc: 'Rust GPUI multi-tab file explorer & desktop drop', keywords: 'arke files explorer wenjian' },
          argus: { name: 'Argus Taskmgr', desc: 'Live processes, performance sparklines & startup manager', keywords: 'argus taskmgr task manager processes' },
          terminal: { name: 'PowerShell 7 Terminal', desc: 'SV09 build, firewall & taskkill CLI interpreter', keywords: 'ps powershell cmd terminal shell' },
          settings: { name: 'Settings & Material Lab', desc: 'SV09 pre-online checklist & non-Newtonian liquid-metal rheology', keywords: 'settings control firewall lab material' },
          arch: { name: 'SV09 Architecture', desc: 'Arke / Argus / Windows 29716.1001 3-layer stack', keywords: 'arch architecture sv09 stack' },
          footage: { name: 'Real Footage', desc: 'Verified VM screen captures & telemetry (explorer/Taskmgr/362.1ms)', keywords: 'footage video media vm clip recording' },
          paint: { name: 'Paint (画图)', desc: 'Touch-ready canvas with Obsidian, Titanium & Ember brushes', keywords: 'paint huatu draw canvas' }
        }
      },
      switcher: {
        title: 'Window Switcher (Alt+Tab / Alt+Q)',
        empty: 'No open windows',
        minimized: 'Minimized',
        active: 'Focused',
        closeHint: 'Click to focus · Esc to close'
      },
      mobileDock: {
        desktop: 'Desktop',
        start: 'Start',
        windows: 'Windows',
        quick: 'Quick',
        noWindows: 'No open windows'
      },
      recovery: {
        title: 'Winlogon → ShellAppRuntime.exe job object triggered',
        desc: 'explorer.exe terminated unexpectedly. Rebuilding Arke taskbar & desktop icons while keeping open windows intact...',
        doneTitle: 'Arke Desktop Shell Recovered',
        doneDesc: 'Completed in ~1.0s · All open app windows preserved',
        elapsedPrefix: 'Recovery'
      },
      winControls: {
        minimize: 'Minimize',
        maximize: 'Maximize',
        restore: 'Restore',
        close: 'Close'
      },
      apps: {
        arke: {
          title: 'Arke Files',
          newTab: 'New Tab',
          closeTab: 'Close Tab',
          sidebarTitle: 'Quick Access',
          places: {
            desktop: 'Desktop',
            thispc: 'This PC',
            windows: 'C:\\Windows',
            source: 'source\\Arke',
            recycle: 'Recycle Bin'
          },
          toolbar: {
            newFolder: 'New Folder',
            sendToDesktop: 'Send to Desktop',
            up: 'Up',
            inspector: 'Inspector'
          },
          columns: {
            name: 'Name',
            type: 'Type',
            size: 'Size',
            modified: 'Notes / Path'
          },
          inspectorTitle: 'Inspector',
          inspectorEmpty: 'Select a file or folder to inspect SV09 artifact metadata',
          sentToast: 'Pinned shortcut icon to Desktop',
          alreadyOnDesktop: 'Already on Desktop',
          folderCreated: 'Created folder',
          types: {
            folder: 'Folder',
            rust_pe: 'Rust · PE',
            exe: 'Win32 · PE',
            esd: 'ESD',
            xml: 'XML',
            rs: 'Rust',
            toml: 'TOML',
            drive: 'NTFS'
          }
        },
        argus: {
          title: 'Argus Taskmgr',
          simBadge: 'Web Simulation',
          tabs: {
            processes: 'Processes',
            performance: 'Performance',
            startup: 'Startup'
          },
          searchPlaceholder: 'Filter processes (e.g. explorer, 资源管理器, argus)...',
          endTask: 'End Task',
          cols: {
            name: 'Process',
            pid: 'PID',
            cpu: 'CPU',
            mem: 'Memory',
            role: 'Subsystem / State'
          },
          processNames: {
            explorer: 'Explorer (Arke GPUI Shell)',
            taskmgr: 'Argus Task Manager',
            rex: 'REX Extension Host (rex-ext-host.exe)',
            shellruntime: 'Shell Lifeline Job (ShellAppRuntime.exe)',
            dwm: 'Desktop Window Manager (dwm.exe)',
            svchost: 'Service Host (svchost.exe)',
            winlogon: 'Windows Logon Session'
          },
          perf: {
            cpuTitle: 'CPU · 8C 16T (x64)',
            memTitle: 'Memory · 16.0 GB DDR5',
            gpuTitle: 'WebGL2 GPU · Frame Timing',
            utilization: 'Utilization (Simulated)',
            committed: 'Committed (Simulated)',
            frameTime: 'Frame Time',
            nominal: 'Nominal (<16.7ms)'
          },
          startupCols: {
            name: 'Startup App',
            publisher: 'Publisher',
            status: 'Status'
          },
          startupEnabled: 'Enabled',
          startupDisabled: 'Disabled',
          endTaskBlocked: 'Protected kernel process. End explorer.exe to test the 1s desktop lifeline recovery.',
          recoveringHint: 'Shell recovery in progress...'
        },
        terminal: {
          title: 'PowerShell 7 Terminal (SV09)',
          simBadge: 'Web Simulation',
          banner: 'PowerShell 7.4.6 · Windows 11 IoT Enterprise (29716.1001 · SV09) [Web Simulation]\nType "help" for SV09 commands, or try "taskkill /f /im explorer.exe" / "netsh advfirewall set allprofiles state on".',
          prompt: 'PS C:\\SV09\\source>',
          runBtn: 'Run',
          quickCmdsLabel: 'Quick commands:',
          helpText: [
            'Supported commands:',
            '  help                                          Show this command reference',
            '  ver | sysinfo                                 Display SV09 OS & Rust component versions',
            '  .\\tools\\Build-SV09.ps1 -Program Arke          Build Arke (GPUI Shell & File Explorer)',
            '  .\\tools\\Build-SV09.ps1 -Program Argus         Build Argus (Task Manager)',
            '  .\\tools\\Build-SV09.ps1 -Program Forwarders    Build Win32 DLL forwarders',
            '  netsh advfirewall set allprofiles state on    Enable firewall (Red -> Green shield)',
            '  netsh advfirewall set allprofiles state off   Disable firewall',
            '  taskkill /f /im explorer.exe                  Kill desktop shell & trigger 1s recovery',
            '  sv09-selfcheck                                Run SV09-SelfCheck verification summary',
            '  dir | ls                                      List directory contents',
            '  clear | cls                                   Clear terminal output'
          ].join('\n'),
          unknownCmd: 'Command not recognized: "{cmd}". Type "help" for supported SV09 commands.',
          firewallOnOut: 'Ok.\n[SV09 Firewall] Domain, Private, and Public profiles set to ON — tray shield is now GREEN.',
          firewallOffOut: 'Ok.\n[SV09 Firewall] All profiles set to OFF — tray shield is now RED.',
          taskkillOut: 'SUCCESS: The process "explorer.exe" with PID 4120 has been terminated.\n[Winlogon] ShellAppRuntime.exe job object initiating 1s desktop recovery...',
          selfcheckOut: [
            '[SV09-SelfCheck] Build: 29716.1001-SV09-x64-zh-CN (Web Simulation)',
            '[PASS] Arke explorer.exe        53.96 MB · GPUI Shell & File Explorer',
            '[PASS] Argus Taskmgr.exe        47.57 MB · Process & Perf Monitor',
            '[PASS] rex-ext-host.exe         584.00 KB · C:\\Windows\\System32\\rex-ext-host.exe',
            '[PASS] ShellAppRuntime.exe      1.75 MiB (1,832,688 bytes) · Winlogon Job Object',
            '[PASS] WebView2 Runtime         Preserved · App web views ready',
            '[INFO] Pre-online firewall state: {fw}'
          ].join('\n'),
          fwStateOn: 'ON (Protected)',
          fwStateOff: 'OFF (Action Recommended)'
        },
        settings: {
          title: 'Settings & Material Lab',
          secTitle: 'SV09 Pre-Online Safety Checklist',
          secDesc: 'SV09 ships with blank Administrator auto-login and Firewall/UAC disabled. Verify & sync status live with Terminal.',
          checks: {
            adminPwd: 'Administrator Password',
            adminPwdSet: 'Configured',
            adminPwdEmpty: 'Blank (Action Needed)',
            autoLogon: 'AutoAdminLogon',
            autoLogonOff: 'Disabled (REG_SZ = 0)',
            autoLogonOn: 'Enabled (Default Auto Sign-in)',
            firewall: 'Windows Defender Firewall',
            firewallOn: 'Green Shield · All Profiles ON',
            firewallOff: 'Red Shield · Off by Default',
            uac: 'User Account Control (EnableLUA)',
            uacOn: 'Enabled (EnableLUA = 1)',
            uacOff: 'Disabled (Off by Default)'
          },
          applyBtn: 'Apply All Safety Steps',
          appliedToast: 'Applied SV09 pre-online safety baseline. Tray shield updated.',
          labTitle: 'Living Obsidian Liquid Metal & Rare Metals Lab',
          labDesc: 'Live-drives the non-Newtonian fluid WebGL2 shader on the page hero and desktop wallpaper.',
          presets: {
            'obsidian-symbiote': 'Obsidian Liquid Metal',
            'liquid-titanium': 'Liquid Titanium',
            'palladium-ember': 'Palladium Ember',
            'iridium-obsidian': 'Iridium Dark'
          },
          sliders: {
            viscosity: 'Viscosity',
            shearThreshold: 'Shear Threshold',
            tension: 'Surface Tension',
            emberGlow: 'Rust Ember Glow'
          },
          engineActive: 'Connected to live WebGL2 Fluid Engine',
          engineFallback: 'UI State Ready (Fluid Engine static/unavailable; preferences preserved)'
        },
        arch: {
          title: 'SV09 Architecture & Paint',
          tabArch: '3-Layer Stack',
          tabPaint: 'Paint (画图)',
          archHeading: 'Rust Desktop Stack over Windows Server 29716.1001',
          layers: [
            {
              id: 'arke',
              name: 'Arke GPUI Shell Layer',
              badge: '1,291 upstream commits · explorer.exe (53.96 MB)',
              desc: 'Replaces desktop icons, taskbar, Start menu (with pinyin search), Alt+Tab / Win+Tab live thumbnails, and multi-tab file manager.'
            },
            {
              id: 'argus',
              name: 'Argus Telemetry & Task Layer',
              badge: '302 upstream commits · Taskmgr.exe (47.57 MB)',
              desc: 'Provides live process filtering, CPU/RAM/GPU telemetry sparklines, startup item toggles, and shell recovery hooks.'
            },
            {
              id: 'win',
              name: 'Windows 29716.1001 Kernel & Win32 Layer',
              badge: 'IoT Enterprise x64 · Native Drivers',
              desc: 'Preserves NT kernel, hardware drivers, Win32 APIs, Control Panel, and WebView2, backed by Winlogon ShellAppRuntime.exe (1.75 MiB) recovery.'
            }
          ],
          paint: {
            brushes: {
              venom: 'Obsidian Ink',
              titanium: 'Liquid Titanium',
              ember: 'Rust Ember'
            },
            sizeLabel: 'Size',
            undo: 'Undo',
            clear: 'Clear',
            hint: 'Draw directly on the canvas (touch-action isolated for pointer/touch)'
          }
        },
        footage: {
          title: 'Real Footage',
          badge: 'Verified VM Captures',
          listHeading: 'Verified Guest Recordings',
          telemetryHeading: 'QEMU / WHPX Verified Build Telemetry (29716.1001)',
          metrics: [
            { label: 'explorer.exe (Arke)', val: '53.96 MB' },
            { label: 'Taskmgr.exe (Argus)', val: '47.57 MB' },
            { label: 'ShellAppRuntime.exe', val: '1.75 MiB' },
            { label: 'VM Lifeline Recovery', val: '362.1 ms' }
          ],
          clips: {
            start: { title: 'Start Menu & Pinyin Search', desc: 'Single Win key opens Start, typing huatu + Enter launches Paint directly.' },
            switch: { title: 'Alt+Tab / Win+Tab Switcher', desc: 'Live window thumbnail switcher, focus traversal, and media keys.' },
            arke: { title: 'Arke Multi-Tab Explorer', desc: 'Tab management, quick jump, and dragging files directly onto the Desktop.' },
            argus: { title: 'Argus Task Manager', desc: 'Live process search, performance sparklines, and persistent startup toggles.' },
            recover: { title: '362.1 ms Shell Lifeline', desc: 'Killing explorer.exe triggers Winlogon job object respawn while keeping app windows intact.' },
            firewall: { title: 'One-Command Firewall Enable', desc: 'netsh advfirewall set allprofiles state on turns all profile shields green.' },
            boot: { title: 'Cold Boot to Arke Shell', desc: 'Windows 11 IoT Enterprise 29716.1001 (SV09) cold boot straight to Arke desktop.' },
            setup: { title: 'Offline USB Setup Flow', desc: 'Full clean install from USB in 6m 41s, prompting only for target disk selection.' }
          }
        }
      }
    },

    'ko': {
      langLabel: '한',
      langName: '한국어',
      bezel: {
        brand: 'SV09 · 29716.1001',
        simBadge: '웹 시뮬레이션',
        crashTest: '1초 복구 시뮬레이션',
        fullscreen: '전체 화면',
        exitFullscreen: '전체 화면 종료',
        shortcutHint: '포커스 단축키: Ctrl+Space / Alt+S 시작 · Alt+Q 창 전환',
        statusRunning: 'Arke 셸 실행 중',
        statusRecovering: '셸 복구 중...'
      },
      desktop: {
        icons: {
          thispc: '내 PC',
          arke: 'Arke 파일',
          argus: 'Argus 작업관리자',
          terminal: 'PowerShell 7',
          settings: '설정 & 재질 랩',
          arch: 'SV09 구조 & 그림',
          footage: 'SV09 실제 녹화',
          recycle: '휴지통'
        },
        wallpaperClassic: 'SV09 다크 오로라',
        wallpaperVenom: '흑요석 액체 금속',
        context: {
          refresh: '바탕 화면 새로 고침',
          newFolder: '새 폴더',
          openTerminal: '여기서 PowerShell 7 열기',
          openTaskmgr: 'Argus 작업 관리자 열기',
          toggleWallpaper: '배경 재질 전환',
          crashShell: '1초 복구 시뮬레이션'
        },
        newFolderName: '새 폴더'
      },
      taskbar: {
        start: '시작',
        searchPlaceholder: '앱, 명령어, huatu 검색...',
        trayIme: '언어 / IME 전환 (中 / EN / 한)',
        trayQuick: '빠른 설정',
        trayFirewallOn: '방화벽 켜짐 (보호됨)',
        trayFirewallOff: '방화벽 꺼짐 (주의)',
        trayClockTitle: '시스템 시계'
      },
      quickSettings: {
        title: '빠른 설정',
        wifi: 'Wi-Fi (SV09-Lab)',
        bluetooth: '블루투스 (가상 장치)',
        firewall: 'Windows 방화벽',
        firewallOn: '켜짐 · 모든 프로필 보호 중',
        firewallOff: '꺼짐 · 온라인 연결 전 켜기 권장',
        volume: '볼륨',
        openSettings: '설정 & 재질 랩 열기'
      },
      startMenu: {
        searchPlaceholder: '앱 이름 또는 병음 입력 (huatu, arke, argus, footage)...',
        pinnedTitle: '고정된 앱',
        resultsTitle: '검색 결과 (Enter로 첫 항목 실행)',
        noResults: '일치하는 앱이나 명령어가 없습니다',
        footerBadge: 'Windows 11 IoT Enterprise · 29716.1001 · Arke 0.14.1+12 + Argus 0.9.2',
        launchHint: '열기',
        items: {
          arke: { name: 'Arke 파일 관리자', desc: 'Rust GPUI 멀티 탭 파일 탐색 및 바탕 화면 전송', keywords: 'arke files explorer 파일 탐색기' },
          argus: { name: 'Argus 작업 관리자', desc: '실시간 프로세스, 성능 그래프 및 시작 프로그램 관리', keywords: 'argus taskmgr task 작업 관리자 프로세스' },
          terminal: { name: 'PowerShell 7 터미널', desc: 'SV09 빌드, 방화벽 및 taskkill CLI 명령어', keywords: 'ps powershell cmd terminal 터미널' },
          settings: { name: '설정 & 재질 랩', desc: 'SV09 온라인 전 보안 점검 및 비뉴턴 액체 금속 제어', keywords: 'settings control firewall lab 설정 방화벽' },
          arch: { name: 'SV09 아키텍처', desc: 'Arke / Argus / Windows 29716.1001 3계층 구조', keywords: 'arch architecture 구조 sv09' },
          footage: { name: 'SV09 실제 녹화', desc: 'VM 실기 검증 영상 및 빌드 텔레메트리 (explorer/Taskmgr/362.1ms)', keywords: 'footage video media 녹화 영상 vm' },
          paint: { name: '그림판 (Paint)', desc: '흑요석 블랙 · 리퀴드 티타늄 · Rust 엠버 브러시 캔버스', keywords: 'paint huatu draw 그림판' }
        }
      },
      switcher: {
        title: '창 전환 (Alt+Tab / Alt+Q)',
        empty: '열린 창이 없습니다',
        minimized: '최소화됨',
        active: '현재 창',
        closeHint: '클릭하여 전환 · Esc로 닫기'
      },
      mobileDock: {
        desktop: '바탕화면',
        start: '시작',
        windows: '창 목록',
        quick: '빠른설정',
        noWindows: '열린 창 없음'
      },
      recovery: {
        title: 'Winlogon → ShellAppRuntime.exe 작업 개체 복구 실행',
        desc: 'explorer.exe 종료가 감지되었습니다. 열린 창을 유지한 채 Arke 작업 표시줄과 아이콘을 복구합니다...',
        doneTitle: 'Arke 데스크톱 셸 복구 완료',
        doneDesc: '약 1.0초 소요 · 열린 앱 창 상태 그대로 유지됨',
        elapsedPrefix: '복구 경과'
      },
      winControls: {
        minimize: '최소화',
        maximize: '최대화',
        restore: '이전 크기로',
        close: '닫기'
      },
      apps: {
        arke: {
          title: 'Arke 파일 관리자',
          newTab: '새 탭',
          closeTab: '탭 닫기',
          sidebarTitle: '빠른 액세스',
          places: {
            desktop: '바탕 화면',
            thispc: '내 PC',
            windows: 'C:\\Windows',
            source: 'source\\Arke',
            recycle: '휴지통'
          },
          toolbar: {
            newFolder: '새 폴더',
            sendToDesktop: '바탕 화면으로 보내기',
            up: '위로',
            inspector: '속성'
          },
          columns: {
            name: '이름',
            type: '유형',
            size: '크기',
            modified: '설명 / 경로'
          },
          inspectorTitle: '속성 검사기',
          inspectorEmpty: 'SV09 구성 요소 정보를 보려면 파일 또는 폴더를 선택하세요',
          sentToast: '바탕 화면에 바로 가기 아이콘을 추가했습니다',
          alreadyOnDesktop: '바탕 화면에 이미 아이콘이 있습니다',
          folderCreated: '새 폴더가 생성되었습니다',
          types: {
            folder: '폴더',
            rust_pe: 'Rust · PE',
            exe: 'Win32 · PE',
            esd: 'ESD',
            xml: 'XML',
            rs: 'Rust',
            toml: 'TOML',
            drive: 'NTFS'
          }
        },
        argus: {
          title: 'Argus 작업 관리자',
          simBadge: '웹 시뮬레이션',
          tabs: {
            processes: '프로세스',
            performance: '성능',
            startup: '시작 앱'
          },
          searchPlaceholder: '프로세스 검색 (예: explorer, 资源管理器, argus)...',
          endTask: '작업 끝내기',
          cols: {
            name: '프로세스 이름',
            pid: 'PID',
            cpu: 'CPU',
            mem: '메모리',
            role: '하위 시스템 / 상태'
          },
          processNames: {
            explorer: '탐색기 (Arke GPUI 셸)',
            taskmgr: 'Argus 작업 관리자',
            rex: 'REX 확장 호스트 (rex-ext-host.exe)',
            shellruntime: '셸 복구 감시자 (ShellAppRuntime.exe)',
            dwm: '데스크톱 창 관리자 (dwm.exe)',
            svchost: '서비스 호스트 (svchost.exe)',
            winlogon: 'Windows 로그온 세션'
          },
          perf: {
            cpuTitle: 'CPU · 8코어 16스레드 (x64)',
            memTitle: '메모리 · 16.0 GB DDR5',
            gpuTitle: 'WebGL2 GPU · 프레임 시간',
            utilization: '사용률 (시뮬레이션)',
            committed: '커밋됨 (시뮬레이션)',
            frameTime: '프레임 시간',
            nominal: '정상 (<16.7ms)'
          },
          startupCols: {
            name: '시작 항목',
            publisher: '게시자',
            status: '상태'
          },
          startupEnabled: '사용',
          startupDisabled: '사용 안 함',
          endTaskBlocked: '보호된 커널 프로세스입니다. explorer.exe를 끝내 1초 셸 복구를 확인하세요.',
          recoveringHint: '셸 복구 진행 중...'
        },
        terminal: {
          title: 'PowerShell 7 터미널 (SV09)',
          simBadge: '웹 시뮬레이션',
          banner: 'PowerShell 7.4.6 · Windows 11 IoT Enterprise (29716.1001 · SV09) [웹 시뮬레이션]\n"help"를 입력하거나 "taskkill /f /im explorer.exe", "netsh advfirewall set allprofiles state on"을 실행해 보세요.',
          prompt: 'PS C:\\SV09\\source>',
          runBtn: '실행',
          quickCmdsLabel: '빠른 명령:',
          helpText: [
            '지원되는 명령:',
            '  help                                          명령어 도움말 표시',
            '  ver | sysinfo                                 SV09 OS 및 Rust 구성 요소 버전 표시',
            '  .\\tools\\Build-SV09.ps1 -Program Arke          Arke (GPUI 셸 및 파일 관리자) 빌드',
            '  .\\tools\\Build-SV09.ps1 -Program Argus         Argus (작업 관리자) 빌드',
            '  .\\tools\\Build-SV09.ps1 -Program Forwarders    Win32 포워더 빌드',
            '  netsh advfirewall set allprofiles state on    방화벽 켜기 (빨간 방패 -> 초록 방패)',
            '  netsh advfirewall set allprofiles state off   방화벽 끄기',
            '  taskkill /f /im explorer.exe                  데스크톱 종료 및 1초 자동 복구 실행',
            '  sv09-selfcheck                                SV09-SelfCheck 무결성 요약 실행',
            '  dir | ls                                      디렉터리 목록 표시',
            '  clear | cls                                   터미널 화면 지우기'
          ].join('\n'),
          unknownCmd: '인식할 수 없는 명령입니다: "{cmd}". "help"를 입력해 지원 목록을 확인하세요.',
          firewallOnOut: '확인됨.\n[SV09 방화벽] 도메인, 개인, 공용 프로필이 모두 ON으로 설정되었습니다 — 트레이 방패가 초록색으로 전환되었습니다.',
          firewallOffOut: '확인됨.\n[SV09 방화벽] 모든 프로필이 OFF로 설정되었습니다 — 트레이 방패가 빨간색 경고 상태로 전환되었습니다.',
          taskkillOut: '성공: PID 4120인 "explorer.exe" 프로세스를 종료했습니다.\n[Winlogon] ShellAppRuntime.exe 작업 개체가 1초 셸 복구를 시작합니다...',
          selfcheckOut: [
            '[SV09-SelfCheck] Build: 29716.1001-SV09-x64-zh-CN (웹 시뮬레이션)',
            '[PASS] Arke explorer.exe        53.96 MB · GPUI 셸 & 파일 관리자',
            '[PASS] Argus Taskmgr.exe        47.57 MB · 프로세스 & 성능 모니터',
            '[PASS] rex-ext-host.exe         584.00 KB · C:\\Windows\\System32\\rex-ext-host.exe',
            '[PASS] ShellAppRuntime.exe      1.75 MiB (1,832,688 bytes) · Winlogon 작업 개체',
            '[PASS] WebView2 Runtime         유지됨 · 앱 웹 뷰 정상',
            '[INFO] 현재 방화벽 상태: {fw}'
          ].join('\n'),
          fwStateOn: '켜짐 (보호됨)',
          fwStateOff: '꺼짐 (켜기 권장)'
        },
        settings: {
          title: '설정 & 재질 랩',
          secTitle: 'SV09 인터넷 연결 전 4단계 보안 점검',
          secDesc: 'SV09는 빈 암호 자동 로그인과 방화벽/UAC 비활성 상태로 시작됩니다. 터미널 명령과 실시간으로 동기화됩니다.',
          checks: {
            adminPwd: 'Administrator 암호',
            adminPwdSet: '설정 완료',
            adminPwdEmpty: '빈 암호 (설정 필요)',
            autoLogon: 'AutoAdminLogon 자동 로그인',
            autoLogonOff: '사용 안 함 (REG_SZ = 0)',
            autoLogonOn: '사용 중 (기본 자동 로그인)',
            firewall: 'Windows Defender 방화벽',
            firewallOn: '초록 방패 · 모든 프로필 켜짐',
            firewallOff: '빨간 방패 · 기본 꺼짐',
            uac: '사용자 계정 컨트롤 (EnableLUA)',
            uacOn: '켜짐 (EnableLUA = 1)',
            uacOff: '꺼짐 (기본 꺼짐)'
          },
          applyBtn: '모든 보안 기준 적용',
          appliedToast: 'SV09 보안 기준을 적용했습니다. 시스템 트레이 방패가 동기화되었습니다.',
          labTitle: '살아있는 흑요석 액체 금속 · 희소 금속 랩',
          labDesc: '상단 비뉴턴 유체 WebGL2 물리 셰이더와 데스크톱 액체 금속 배경을 실시간으로 제어합니다.',
          presets: {
            'obsidian-symbiote': '흑요석 액체 금속',
            'liquid-titanium': '리퀴드 티타늄',
            'palladium-ember': '팔라듐 엠버',
            'iridium-obsidian': '이리듐 다크'
          },
          sliders: {
            viscosity: '점도 (Viscosity)',
            shearThreshold: '전단 농화 임계값 (Shear)',
            tension: '표면 장력 (Tension)',
            emberGlow: 'Rust 엠버 발광 (Ember)'
          },
          engineActive: '실시간 WebGL2 유체 엔진 연결됨',
          engineFallback: 'UI 상태 저장됨 (유체 엔진 정적/비활성 상태)'
        },
        arch: {
          title: 'SV09 구조 & 그림판',
          tabArch: '3계층 아키텍처',
          tabPaint: '그림판 (Paint)',
          archHeading: 'Windows Server 29716.1001 위의 Rust 데스크톱 스택',
          layers: [
            {
              id: 'arke',
              name: 'Arke GPUI 셸 계층',
              badge: '업스트림 커밋 1,291개 · explorer.exe (53.96 MB)',
              desc: '바탕 화면 아이콘, 작업 표시줄, 시작 메뉴(병음 검색 지원), Alt+Tab / Win+Tab 실시간 미리 보기, 멀티 탭 파일 관리자를 담당합니다.'
            },
            {
              id: 'argus',
              name: 'Argus 모니터링 계층',
              badge: '업스트림 커밋 302개 · Taskmgr.exe (47.57 MB)',
              desc: '실시간 프로세스 필터링, CPU/RAM/GPU 그래프, 시작 프로그램 제어 및 셸 복구 연동을 제공합니다.'
            },
            {
              id: 'win',
              name: 'Windows 29716.1001 커널 & Win32 계층',
              badge: 'IoT Enterprise x64 · 네이티브 드라이버',
              desc: 'NT 커널, 드라이버, Win32, 제어판 및 WebView2를 유지하며 Winlogon ShellAppRuntime.exe (1.75 MiB) 복구를 지원합니다.'
            }
          ],
          paint: {
            brushes: {
              venom: '흑요석 블랙',
              titanium: '리퀴드 티타늄',
              ember: 'Rust 엠버'
            },
            sizeLabel: '크기',
            undo: '실행 취소',
            clear: '지우기',
            hint: '캔버스에 직접 그리세요 (터치 스크롤 간섭 차단 적용)'
          }
        },
        footage: {
          title: 'SV09 실제 녹화',
          badge: 'VM 실기 검증 녹화',
          listHeading: '검증된 게스트 녹화 목록',
          telemetryHeading: 'QEMU / WHPX 실측 빌드 텔레메트리 (29716.1001)',
          metrics: [
            { label: 'explorer.exe (Arke)', val: '53.96 MB' },
            { label: 'Taskmgr.exe (Argus)', val: '47.57 MB' },
            { label: 'ShellAppRuntime.exe', val: '1.75 MiB' },
            { label: 'VM 셸 자동 복구', val: '362.1 ms' }
          ],
          clips: {
            start: { title: '시작 메뉴 & 병음 검색', desc: 'Win 키로 시작 메뉴를 열고 huatu 입력 후 Enter로 그림판을 즉시 실행합니다.' },
            switch: { title: 'Alt+Tab / Win+Tab 창 전환', desc: '실시간 창 미리 보기 전환, 키보드 포커스 이동 및 미디어 키 동작.' },
            arke: { title: 'Arke 멀티 탭 파일 탐색기', desc: '새 탭 열기, 빠른 이동 및 바탕 화면으로 파일 드래그 앤 드롭.' },
            argus: { title: 'Argus 작업 관리자', desc: '실시간 프로세스 필터링, 성능 그래프 및 시작 프로그램 제어.' },
            recover: { title: '362.1 ms 셸 자동 복구', desc: 'explorer.exe 강제 종료 시 열린 창을 유지한 채 Winlogon 작업 개체가 즉시 재시작합니다.' },
            firewall: { title: '한 줄 방화벽 활성화', desc: 'netsh advfirewall set allprofiles state on 실행으로 모든 프로필이 보호 상태로 전환됩니다.' },
            boot: { title: '콜드 부팅 후 Arke 셸', desc: 'Windows 11 IoT Enterprise 29716.1001 (SV09) 부팅 직후 Arke 바탕 화면 진입.' },
            setup: { title: '오프라인 USB 설치 과정', desc: 'USB에서 클린 설치 완료까지 6분 41초 소요, 대상 디스크만 선택하면 됩니다.' }
          }
        }
      }
    }
  };

  function resolveLocale(loc) {
    if (!loc) return 'zh-CN';
    const norm = String(loc).toLowerCase();
    if (norm.startsWith('zh')) return 'zh-CN';
    if (norm.startsWith('ko')) return 'ko';
    if (norm.startsWith('en')) return 'en';
    return 'zh-CN';
  }

  window.RustWinI18n = {
    DICT,
    resolveLocale,
    get(loc) {
      return DICT[resolveLocale(loc)] || DICT['zh-CN'];
    }
  };
})();
