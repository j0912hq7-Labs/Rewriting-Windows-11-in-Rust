/* os-apps.js — Shared OS state and interactive system applications for RustWindows11 Web OS */
(() => {
  'use strict';

  function esc(str) {
    return String(str ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function createInitialState() {
    const fs = {
      thispc: [
        { id: 'c_drive', name: 'Local Disk (C:)', typeKey: 'drive', size: '48.2 GB / 120 GB', meta: 'NTFS · SV09 System Root', targetPath: 'windows', icon: 'drive' },
        { id: 's_drive', name: 'source\\Arke', typeKey: 'folder', size: '39.3 MB', meta: 'Rust Workspace · 1,291 upstream commits', targetPath: 'source', icon: 'folder' },
        { id: 'esd_file', name: 'install.esd', typeKey: 'esd', size: '4.01 GB', meta: 'C:\\sources\\install.esd · SV09 29716.1001 IoT', icon: 'image' },
        { id: 'xml_file', name: 'autounattend.xml', typeKey: 'xml', size: '18.4 KB', meta: 'Offline setup · Disk selection only', icon: 'code' }
      ],
      windows: [
        { id: 'explorer_bin', name: 'explorer.exe', typeKey: 'rust_pe', size: '53.96 MB', meta: 'C:\\Windows\\explorer.exe · Arke GPUI Shell 0.14.1+12', icon: 'app' },
        { id: 'taskmgr_bin', name: 'Taskmgr.exe', typeKey: 'rust_pe', size: '47.57 MB', meta: 'C:\\Windows\\System32\\Taskmgr.exe · Argus 0.9.2', icon: 'pulse' },
        { id: 'rex_bin', name: 'rex-ext-host.exe', typeKey: 'rust_pe', size: '584 KB', meta: 'C:\\Windows\\System32\\rex-ext-host.exe · 584,192 bytes · Shell Extension Host', icon: 'chip' },
        { id: 'shell_rt', name: 'ShellAppRuntime.exe', typeKey: 'exe', size: '1.75 MiB', meta: 'C:\\Windows\\System32\\ShellAppRuntime.exe · 1,832,688 bytes · Winlogon Job Object', icon: 'shield' },
        { id: 'win_autounattend', name: 'autounattend.xml', typeKey: 'xml', size: '18.4 KB', meta: 'C:\\Windows\\Panther\\autounattend.xml', icon: 'code' }
      ],
      source: [
        { id: 'arke_crate', name: 's2c_shell\\mod.rs', typeKey: 'rs', size: '142 KB', meta: 'crates\\app\\src\\s2c_shell · Start/Taskbar/Desktop', icon: 'code' },
        { id: 'argus_crate', name: 'argus-26100\\Cargo.toml', typeKey: 'toml', size: '4.8 KB', meta: 'source\\Argus\\argus-26100 · 302 upstream commits', icon: 'code' },
        { id: 'build_ps1', name: 'Build-SV09.ps1', typeKey: 'xml', size: '24.6 KB', meta: 'source\\tools\\Build-SV09.ps1', icon: 'terminal' },
        { id: 'readme_img', name: 'Image\\README.md', typeKey: 'xml', size: '19.2 KB', meta: 'SV09 29716.1001 Server-to-IoT Conversion Notes', icon: 'doc' }
      ],
      desktop: [
        { id: 'd_note', name: 'SV09-Checklist.txt', typeKey: 'xml', size: '2.1 KB', meta: 'Desktop · Four pre-online security steps', icon: 'doc' },
        { id: 'd_shot', name: 'Arke-Build-Note.md', typeKey: 'xml', size: '3.4 KB', meta: 'Desktop · Drag or pin files here', icon: 'doc' }
      ],
      recycle: [
        { id: 'r_edge', name: 'MicrosoftEdgeStub.exe', typeKey: 'exe', size: '0 KB (Removed)', meta: 'Stripped cleanly from SV09 image', icon: 'trash' },
        { id: 'r_telemetry', name: 'DiagTrack-Legacy.xml', typeKey: 'xml', size: '12 KB (Removed)', meta: 'Replaced with opt-in SV09-GetLogs.cmd', icon: 'trash' }
      ]
    };

    return {
      arke: {
        tabs: [
          { id: 'tab-1', path: 'windows', selectedId: 'explorer_bin' },
          { id: 'tab-2', path: 'source', selectedId: 'arke_crate' }
        ],
        activeTabId: 'tab-1',
        nextTabSeq: 3,
        nextFolderSeq: 1,
        inspectorOpen: false,
        fs
      },
      footage: {
        activeClip: 'start',
        clips: ['start', 'switch', 'arke', 'argus', 'recover', 'firewall', 'boot', 'setup']
      },
      argus: {
        activeTab: 'processes',
        query: '',
        selectedPid: 4120,
        processes: [
          { id: 'explorer', exe: 'explorer.exe', pid: 4120, cpu: 3.4, mem: 148, killable: true, zh: '资源管理器 arke shell desktop', en: 'explorer arke shell desktop' },
          { id: 'taskmgr', exe: 'Taskmgr.exe', pid: 5388, cpu: 1.8, mem: 96, killable: false, zh: '任务管理器 argus', en: 'argus task manager taskmgr' },
          { id: 'rex', exe: 'rex-ext-host.exe', pid: 4416, cpu: 0.4, mem: 34, killable: false, zh: '扩展宿主 rex', en: 'rex extension host' },
          { id: 'shellruntime', exe: 'ShellAppRuntime.exe', pid: 3912, cpu: 0.2, mem: 28, killable: false, zh: '外壳看护 job', en: 'shell runtime lifeline' },
          { id: 'dwm', exe: 'dwm.exe', pid: 1408, cpu: 2.1, mem: 112, killable: false, zh: '桌面窗口管理器', en: 'desktop window manager dwm' },
          { id: 'svchost', exe: 'svchost.exe', pid: 1024, cpu: 0.6, mem: 64, killable: false, zh: '系统服务宿主', en: 'service host svchost' },
          { id: 'winlogon', exe: 'winlogon.exe', pid: 816, cpu: 0.1, mem: 18, killable: false, zh: '登录管理器', en: 'windows logon' }
        ],
        startup: [
          { id: 'st_arke', name: 'Arke Shell (explorer.exe)', publisher: 'SV09 / Koimsurai', enabled: true },
          { id: 'st_argus', name: 'Argus Tray Monitor', publisher: 'SV09 / Ray-lea', enabled: true },
          { id: 'st_ime', name: 'Input Indicator (IME)', publisher: 'SV09 Runtime', enabled: true },
          { id: 'st_wsl', name: 'WSL Offline Service', publisher: 'Microsoft / SV09', enabled: false }
        ],
        history: {
          cpu: Array.from({ length: 32 }, (_, i) => 12 + Math.round(Math.sin(i * 0.45) * 6 + Math.random() * 5)),
          mem: Array.from({ length: 32 }, (_, i) => 42 + Math.round(Math.cos(i * 0.25) * 3)),
          gpu: Array.from({ length: 32 }, (_, i) => 7 + Math.round(Math.sin(i * 0.6) * 2.5 + Math.random() * 2))
        }
      },
      terminal: {
        lines: [],
        initialized: false,
        cmdHistory: [],
        historyIndex: -1
      },
      security: {
        adminPasswordSet: false,
        autoAdminLogon: true,
        firewallOn: false,
        uacEnabled: false
      },
      material: {
        preset: 'obsidian-symbiote',
        physics: {
          viscosity: 0.56,
          shearThreshold: 0.36,
          tension: 0.64,
          emberGlow: 0.52
        }
      },
      arch: {
        tab: 'arch',
        selectedLayer: 'arke',
        paint: {
          brush: 'titanium',
          size: 6,
          strokes: [],
          snapshot: null
        }
      },
      quick: {
        wifi: true,
        bluetooth: true,
        volume: 72
      }
    };
  }

  /* -------------------------------------------------------------
     1. Arke File Explorer
     ------------------------------------------------------------- */
  function renderArke(container, api) {
    const t = api.t().apps.arke;
    const st = api.state.arke;
    const activeTab = st.tabs.find((tb) => tb.id === st.activeTabId) || st.tabs[0];
    const items = st.fs[activeTab.path] || [];
    const selectedItem = items.find((item) => item.id === activeTab.selectedId) || null;
    const places = ['desktop', 'thispc', 'windows', 'source', 'recycle'];

    container.innerHTML = `
      <div class="rw-arke">
        <div class="rw-arke-tabs" role="tablist">
          ${st.tabs.map((tb) => `
            <div class="rw-arke-tab ${tb.id === activeTab.id ? 'is-active' : ''}" data-tab-id="${esc(tb.id)}">
              <button type="button" class="rw-arke-tab-btn" data-action="switch-tab" data-tab-id="${esc(tb.id)}">
                ${esc(t.places[tb.path] || tb.path)}
              </button>
              ${st.tabs.length > 1 ? `<button type="button" class="rw-arke-tab-close" data-action="close-tab" data-tab-id="${esc(tb.id)}" aria-label="${esc(t.closeTab)}">×</button>` : ''}
            </div>
          `).join('')}
          <button type="button" class="rw-arke-tab-add" data-action="new-tab" aria-label="${esc(t.newTab)}" title="${esc(t.newTab)}">+</button>
        </div>

        <div class="rw-arke-toolbar">
          <button type="button" class="rw-btn-sm" data-action="go-up" ${activeTab.path === 'thispc' ? 'disabled' : ''}>↑ ${esc(t.toolbar.up)}</button>
          <div class="rw-arke-crumb">${esc(t.places[activeTab.path] || activeTab.path)}</div>
          <button type="button" class="rw-btn-sm" data-action="new-folder">+ ${esc(t.toolbar.newFolder)}</button>
          <button type="button" class="rw-btn-sm is-accent" data-action="send-desktop" ${!selectedItem ? 'disabled' : ''}>↗ ${esc(t.toolbar.sendToDesktop)}</button>
          <button type="button" class="rw-btn-sm rw-arke-insp-toggle ${st.inspectorOpen ? 'is-accent' : ''}" data-action="toggle-inspector" aria-pressed="${Boolean(st.inspectorOpen)}">ⓘ ${esc(t.toolbar.inspector)}</button>
        </div>

        <div class="rw-arke-body">
          <aside class="rw-arke-side">
            <div class="rw-arke-side-hd">${esc(t.sidebarTitle)}</div>
            ${places.map((p) => `
              <button type="button" class="rw-arke-place ${activeTab.path === p ? 'is-active' : ''}" data-action="nav" data-path="${p}">
                <span class="rw-arke-dot"></span>${esc(t.places[p])}
              </button>
            `).join('')}
          </aside>

          <div class="rw-arke-list-wrap">
            <table class="rw-table">
              <colgroup>
                <col class="rw-col-name">
                <col class="rw-col-type">
                <col class="rw-col-size">
                <col class="rw-col-meta">
              </colgroup>
              <thead>
                <tr>
                  <th>${esc(t.columns.name)}</th>
                  <th>${esc(t.columns.type)}</th>
                  <th>${esc(t.columns.size)}</th>
                  <th>${esc(t.columns.modified)}</th>
                </tr>
              </thead>
              <tbody>
                ${items.map((item) => `
                  <tr class="${item.id === activeTab.selectedId ? 'is-selected' : ''}" data-action="select-item" data-item-id="${esc(item.id)}">
                    <td data-col="name" title="${esc(item.name)}"><span class="rw-file-badge" data-kind="${esc(item.icon)}"></span><span class="rw-arke-cell-txt">${esc(item.name)}</span></td>
                    <td data-col="type"><span class="rw-type-badge" data-type="${esc(item.typeKey)}">${esc(t.types[item.typeKey] || item.typeKey)}</span></td>
                    <td data-col="size" class="rw-mono" title="${esc(item.size)}">${esc(item.size)}</td>
                    <td data-col="meta" class="rw-muted" title="${esc(item.meta)}">${esc(item.meta)}</td>
                  </tr>
                `).join('')}
              </tbody>
            </table>
          </div>

          <aside class="rw-arke-inspector ${st.inspectorOpen ? 'is-open' : ''}">
            <div class="rw-arke-insp-hd">
              <div class="rw-arke-side-hd">${esc(t.inspectorTitle)}</div>
              <button type="button" class="rw-btn-xs rw-arke-insp-close" data-action="toggle-inspector" aria-label="Close">×</button>
            </div>
            ${selectedItem ? `
              <div class="rw-inspector-card">
                <div class="rw-inspector-name">${esc(selectedItem.name)}</div>
                <div class="rw-inspector-row"><span>${esc(t.columns.type)}</span><b>${esc(t.types[selectedItem.typeKey] || selectedItem.typeKey)}</b></div>
                <div class="rw-inspector-row"><span>${esc(t.columns.size)}</span><b class="rw-mono">${esc(selectedItem.size)}</b></div>
                <div class="rw-inspector-meta">${esc(selectedItem.meta)}</div>
                <button type="button" class="rw-btn-sm is-accent rw-wfull" data-action="send-desktop">↗ ${esc(t.toolbar.sendToDesktop)}</button>
              </div>
            ` : `<p class="rw-muted rw-pad-sm">${esc(t.inspectorEmpty)}</p>`}
          </aside>
        </div>
      </div>
    `;

    const arkeEl = container.querySelector('.rw-arke');
    const inspEl = container.querySelector('.rw-arke-inspector');
    const syncInspectorInert = () => {
      if (!arkeEl || !inspEl) return;
      const w = arkeEl.clientWidth;
      inspEl.inert = Boolean(w > 0 && w < 860 && !st.inspectorOpen);
    };
    syncInspectorInert();
    if (container._arkeRo) {
      try { container._arkeRo.disconnect(); } catch {}
      container._arkeRo = null;
    }
    if ('ResizeObserver' in window && arkeEl) {
      container._arkeRo = new ResizeObserver(syncInspectorInert);
      container._arkeRo.observe(arkeEl);
    }

    container.onclick = (e) => {
      const btn = e.target.closest('[data-action]');
      if (!btn) return;
      const action = btn.dataset.action;

      if (action === 'switch-tab') {
        st.activeTabId = btn.dataset.tabId;
        renderArke(container, api);
      } else if (action === 'close-tab') {
        if (st.tabs.length <= 1) return;
        const idx = st.tabs.findIndex((x) => x.id === btn.dataset.tabId);
        st.tabs.splice(idx, 1);
        if (st.activeTabId === btn.dataset.tabId) {
          st.activeTabId = st.tabs[Math.max(0, idx - 1)].id;
        }
        renderArke(container, api);
      } else if (action === 'new-tab') {
        const id = 'tab-' + st.nextTabSeq++;
        st.tabs.push({ id, path: 'thispc', selectedId: st.fs.thispc[0]?.id || null });
        st.activeTabId = id;
        renderArke(container, api);
      } else if (action === 'nav') {
        activeTab.path = btn.dataset.path;
        activeTab.selectedId = (st.fs[activeTab.path] && st.fs[activeTab.path][0]?.id) || null;
        renderArke(container, api);
      } else if (action === 'go-up') {
        activeTab.path = 'thispc';
        activeTab.selectedId = st.fs.thispc[0]?.id || null;
        renderArke(container, api);
      } else if (action === 'select-item') {
        const item = items.find((x) => x.id === btn.dataset.itemId);
        if (!item) return;
        if (activeTab.selectedId === item.id && item.targetPath) {
          activeTab.path = item.targetPath;
          activeTab.selectedId = st.fs[item.targetPath]?.[0]?.id || null;
        } else {
          activeTab.selectedId = item.id;
        }
        renderArke(container, api);
      } else if (action === 'new-folder') {
        const folderId = 'custom_dir_' + st.nextFolderSeq;
        const folderName = `${api.t().desktop.newFolderName} (${st.nextFolderSeq++})`;
        const entry = {
          id: folderId,
          name: folderName,
          typeKey: 'folder',
          size: '0 KB',
          meta: `${t.places[activeTab.path] || activeTab.path} · ${t.folderCreated}`,
          icon: 'folder'
        };
        st.fs[activeTab.path].unshift(entry);
        activeTab.selectedId = folderId;
        api.toast(`${t.folderCreated}: ${folderName}`);
        renderArke(container, api);
      } else if (action === 'toggle-inspector') {
        st.inspectorOpen = !st.inspectorOpen;
        renderArke(container, api);
      } else if (action === 'send-desktop') {
        if (!selectedItem) return;
        const added = api.pinDesktopItem({
          id: 'pin_' + selectedItem.id,
          label: selectedItem.name,
          kind: selectedItem.icon || 'file',
          openApp: selectedItem.id === 'taskmgr_bin' ? 'argus' : 'arke',
          openPath: selectedItem.targetPath || activeTab.path
        });
        api.toast(added ? `${t.sentToast}: ${selectedItem.name}` : `${t.alreadyOnDesktop}: ${selectedItem.name}`);
      }
    };
  }

  /* -------------------------------------------------------------
     2. Argus Task Manager
     ------------------------------------------------------------- */
  function drawSparkline(canvas, values, strokeColor, fillColor) {
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(180, canvas.clientWidth || 260);
    const h = Math.max(70, canvas.clientHeight || 86);
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    // Subtle grid
    ctx.strokeStyle = 'rgba(255,255,255,0.06)';
    ctx.lineWidth = 1;
    for (let y = 16; y < h; y += 18) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }

    const maxVal = Math.max(100, ...values);
    const step = w / Math.max(1, values.length - 1);
    ctx.beginPath();
    values.forEach((v, idx) => {
      const x = idx * step;
      const y = h - 6 - (Math.min(maxVal, Math.max(0, v)) / maxVal) * (h - 14);
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.lineTo(w, h);
    ctx.lineTo(0, h);
    ctx.closePath();
    ctx.fillStyle = fillColor;
    ctx.fill();
    ctx.restore();
  }

  function renderArgusRows(tbody, t, st, isRecovering) {
    if (!tbody) return;
    const q = st.query.trim().toLowerCase();
    const filtered = st.processes.filter((p) => {
      if (!q) return true;
      const localized = (t.processNames[p.id] || '').toLowerCase();
      return (
        p.exe.toLowerCase().includes(q) ||
        localized.includes(q) ||
        p.zh.includes(q) ||
        p.en.includes(q)
      );
    });
    tbody.innerHTML = filtered.map((p) => `
      <tr class="${p.pid === st.selectedPid ? 'is-selected' : ''}" data-action="select-proc" data-pid="${p.pid}">
        <td>
          <div class="rw-proc-main">${esc(t.processNames[p.id] || p.exe)}</div>
          <div class="rw-proc-sub rw-mono">${esc(p.exe)}</div>
        </td>
        <td class="rw-mono">${p.pid}</td>
        <td class="rw-mono" data-metric-cpu="${p.pid}">${p.cpu.toFixed(1)}%</td>
        <td class="rw-mono" data-metric-mem="${p.pid}">${p.mem} MB</td>
        <td class="rw-col-hide-sm">
          ${p.killable
            ? `<button type="button" class="rw-btn-xs is-danger" data-action="end-pid" data-pid="${p.pid}" ${isRecovering ? 'disabled' : ''}>${esc(t.endTask)}</button>`
            : `<span class="rw-muted">Win32 / System</span>`}
        </td>
      </tr>
    `).join('');
  }

  function renderArgus(container, api) {
    const t = api.t().apps.argus;
    const st = api.state.argus;
    const isRecovering = api.getShellStatus() === 'recovering';

    container.innerHTML = `
      <div class="rw-argus">
        <div class="rw-argus-tabs" role="tablist">
          <button type="button" class="rw-argus-tab ${st.activeTab === 'processes' ? 'is-active' : ''}" data-action="tab" data-tab="processes">${esc(t.tabs.processes)}</button>
          <button type="button" class="rw-argus-tab ${st.activeTab === 'performance' ? 'is-active' : ''}" data-action="tab" data-tab="performance">${esc(t.tabs.performance)}</button>
          <button type="button" class="rw-argus-tab ${st.activeTab === 'startup' ? 'is-active' : ''}" data-action="tab" data-tab="startup">${esc(t.tabs.startup)}</button>
          <span class="rw-sim-badge rw-argus-sim">${esc(t.simBadge)}</span>
        </div>

        ${st.activeTab === 'processes' ? `
          <div class="rw-argus-bar">
            <input type="search" class="rw-input rw-argus-search" data-role="proc-search" value="${esc(st.query)}" placeholder="${esc(t.searchPlaceholder)}" />
            <button type="button" class="rw-btn-sm is-danger" data-action="end-task" ${isRecovering ? 'disabled' : ''}>${esc(isRecovering ? t.recoveringHint : t.endTask)}</button>
          </div>
          <div class="rw-argus-scroll">
            <table class="rw-table">
              <thead>
                <tr>
                  <th>${esc(t.cols.name)}</th>
                  <th>${esc(t.cols.pid)}</th>
                  <th>${esc(t.cols.cpu)}</th>
                  <th>${esc(t.cols.mem)}</th>
                  <th class="rw-col-hide-sm">${esc(t.cols.role)}</th>
                </tr>
              </thead>
              <tbody data-role="proc-tbody"></tbody>
            </table>
          </div>
        ` : ''}

        ${st.activeTab === 'performance' ? `
          <div class="rw-perf-grid">
            <div class="rw-perf-card">
              <div class="rw-perf-head"><span>${esc(t.perf.cpuTitle)}</span><b class="rw-mono" data-perf="cpu">${st.history.cpu[st.history.cpu.length - 1]}%</b></div>
              <div class="rw-perf-sub">${esc(t.perf.utilization)}</div>
              <canvas class="rw-spark" data-spark="cpu" width="300" height="90"></canvas>
            </div>
            <div class="rw-perf-card">
              <div class="rw-perf-head"><span>${esc(t.perf.memTitle)}</span><b class="rw-mono" data-perf="mem">${(st.history.mem[st.history.mem.length - 1] * 0.16).toFixed(1)} GB</b></div>
              <div class="rw-perf-sub">${esc(t.perf.committed)}</div>
              <canvas class="rw-spark" data-spark="mem" width="300" height="90"></canvas>
            </div>
            <div class="rw-perf-card">
              <div class="rw-perf-head"><span>${esc(t.perf.gpuTitle)}</span><b class="rw-mono" data-perf="gpu">${st.history.gpu[st.history.gpu.length - 1].toFixed(1)} ms</b></div>
              <div class="rw-perf-sub">${esc(t.perf.frameTime)} · ${esc(t.perf.nominal)}</div>
              <canvas class="rw-spark" data-spark="gpu" width="300" height="90"></canvas>
            </div>
          </div>
        ` : ''}

        ${st.activeTab === 'startup' ? `
          <div class="rw-argus-scroll">
            <table class="rw-table">
              <thead>
                <tr>
                  <th>${esc(t.startupCols.name)}</th>
                  <th class="rw-col-hide-sm">${esc(t.startupCols.publisher)}</th>
                  <th>${esc(t.startupCols.status)}</th>
                </tr>
              </thead>
              <tbody>
                ${st.startup.map((item) => `
                  <tr>
                    <td><b>${esc(item.name)}</b></td>
                    <td class="rw-col-hide-sm rw-muted">${esc(item.publisher)}</td>
                    <td>
                      <button type="button" class="rw-switch ${item.enabled ? 'is-on' : ''}" role="switch" aria-checked="${item.enabled}" data-action="toggle-startup" data-id="${esc(item.id)}">
                        <span>${esc(item.enabled ? t.startupEnabled : t.startupDisabled)}</span>
                      </button>
                    </td>
                  </tr>
                `).join('')}
              </tbody>
            </table>
          </div>
        ` : ''}
      </div>
    `;

    if (st.activeTab === 'processes') {
      renderArgusRows(container.querySelector('[data-role="proc-tbody"]'), t, st, isRecovering);
    }

    if (st.activeTab === 'performance') {
      drawSparkline(container.querySelector('[data-spark="cpu"]'), st.history.cpu, '#afc7ef', 'rgba(175,199,239,0.16)');
      drawSparkline(container.querySelector('[data-spark="mem"]'), st.history.mem, '#6ed3a4', 'rgba(110,211,164,0.14)');
      drawSparkline(container.querySelector('[data-spark="gpu"]'), st.history.gpu, '#ff7a33', 'rgba(255,122,51,0.15)');
    }

    const searchInput = container.querySelector('[data-role="proc-search"]');
    if (searchInput) {
      searchInput.oninput = (ev) => {
        st.query = ev.target.value;
        renderArgusRows(container.querySelector('[data-role="proc-tbody"]'), t, st, api.getShellStatus() === 'recovering');
      };
    }

    container.onclick = (e) => {
      const btn = e.target.closest('[data-action]');
      if (!btn) return;
      const action = btn.dataset.action;

      if (action === 'tab') {
        st.activeTab = btn.dataset.tab;
        renderArgus(container, api);
      } else if (action === 'select-proc') {
        st.selectedPid = Number(btn.dataset.pid);
        renderArgus(container, api);
      } else if (action === 'end-task' || action === 'end-pid') {
        const pid = action === 'end-pid' ? Number(btn.dataset.pid) : st.selectedPid;
        const proc = st.processes.find((x) => x.pid === pid);
        if (!proc) return;
        if (proc.killable) {
          api.triggerRecovery();
        } else {
          api.toast(t.endTaskBlocked);
        }
      } else if (action === 'toggle-startup') {
        const item = st.startup.find((x) => x.id === btn.dataset.id);
        if (item) {
          item.enabled = !item.enabled;
          renderArgus(container, api);
        }
      }
    };
  }

  function tickArgus(container, api) {
    const st = api.state.argus;
    st.processes.forEach((p) => {
      const delta = (Math.random() - 0.48) * 0.4;
      p.cpu = Math.max(0.1, Math.min(18.5, Number((p.cpu + delta).toFixed(1))));
      const cpuCell = container.querySelector(`[data-metric-cpu="${p.pid}"]`);
      if (cpuCell) cpuCell.textContent = `${p.cpu.toFixed(1)}%`;
    });

    const lastCpu = st.history.cpu[st.history.cpu.length - 1];
    const nextCpu = Math.max(4, Math.min(68, Math.round(lastCpu + (Math.random() - 0.5) * 8)));
    st.history.cpu.push(nextCpu);
    if (st.history.cpu.length > 32) st.history.cpu.shift();

    const lastMem = st.history.mem[st.history.mem.length - 1];
    const nextMem = Math.max(36, Math.min(64, Math.round(lastMem + (Math.random() - 0.5) * 2)));
    st.history.mem.push(nextMem);
    if (st.history.mem.length > 32) st.history.mem.shift();

    const lastGpu = st.history.gpu[st.history.gpu.length - 1];
    const nextGpu = Math.max(4.2, Math.min(14.8, Number((lastGpu + (Math.random() - 0.5) * 1.8).toFixed(1))));
    st.history.gpu.push(nextGpu);
    if (st.history.gpu.length > 32) st.history.gpu.shift();

    if (st.activeTab === 'performance') {
      const cpuLbl = container.querySelector('[data-perf="cpu"]');
      const memLbl = container.querySelector('[data-perf="mem"]');
      const gpuLbl = container.querySelector('[data-perf="gpu"]');
      if (cpuLbl) cpuLbl.textContent = `${nextCpu}%`;
      if (memLbl) memLbl.textContent = `${(nextMem * 0.16).toFixed(1)} GB`;
      if (gpuLbl) gpuLbl.textContent = `${nextGpu.toFixed(1)} ms`;
      drawSparkline(container.querySelector('[data-spark="cpu"]'), st.history.cpu, '#afc7ef', 'rgba(175,199,239,0.16)');
      drawSparkline(container.querySelector('[data-spark="mem"]'), st.history.mem, '#6ed3a4', 'rgba(110,211,164,0.14)');
      drawSparkline(container.querySelector('[data-spark="gpu"]'), st.history.gpu, '#ff7a33', 'rgba(255,122,51,0.15)');
    }
  }

  /* -------------------------------------------------------------
     3. PowerShell 7 Terminal
     ------------------------------------------------------------- */
  function execTerminalCommand(raw, api) {
    const t = api.t().apps.terminal;
    const st = api.state.terminal;
    const cmd = raw.trim();
    if (!cmd) return;

    st.cmdHistory.push(cmd);
    st.historyIndex = st.cmdHistory.length;
    st.lines.push({ kind: 'cmd', text: `${t.prompt} ${cmd}` });

    const norm = cmd.toLowerCase().replace(/\s+/g, ' ');

    if (norm === 'clear' || norm === 'cls') {
      st.lines = [];
      return;
    }

    if (norm === 'help' || norm === '?') {
      st.lines.push({ kind: 'out', text: t.helpText });
      return;
    }

    if (norm === 'ver' || norm === 'sysinfo') {
      st.lines.push({
        kind: 'ok',
        text: 'Windows 11 IoT Enterprise 29716.1001 x64 (SV09 · Arke 0.14.1+12 + Argus 0.9.2)\nKernel: NT 10.0.29716.1001 · Shell: Arke GPUI · Recovery: ShellAppRuntime.exe'
      });
      return;
    }

    if (norm === 'dir' || norm === 'ls') {
      st.lines.push({
        kind: 'out',
        text: [
          'Mode                 LastWriteTime         Length Name',
          '----                 -------------         ------ ----',
          'd-----        2026-12-26     09:12                Arke',
          'd-----        2026-12-26     09:12                Argus',
          'd-----        2026-12-26     09:12                Image',
          'd-----        2026-12-26     09:12                tools',
          '-a----        2026-12-26     09:12           2048 BUILD.md',
          '-a----        2026-12-26     09:12           4180 UPSTREAM.md'
        ].join('\n')
      });
      return;
    }

    if (norm === 'sv09-selfcheck') {
      const fwText = api.state.security.firewallOn ? t.fwStateOn : t.fwStateOff;
      st.lines.push({ kind: 'ok', text: t.selfcheckOut.replace('{fw}', fwText) });
      return;
    }

    if (/^netsh\s+advfirewall\s+set\s+allprofiles\s+state\s+(on|off)$/.test(norm)) {
      const turnOn = norm.endsWith('on');
      api.setFirewall(turnOn);
      st.lines.push({ kind: turnOn ? 'ok' : 'warn', text: turnOn ? t.firewallOnOut : t.firewallOffOut });
      return;
    }

    if (/^taskkill\b/.test(norm) && /explorer\.exe/.test(norm)) {
      st.lines.push({ kind: 'warn', text: t.taskkillOut });
      api.triggerRecovery();
      return;
    }

    const buildMatch = norm.match(/^\.?\\?tools\\?build-sv09\.ps1\s+-program\s+(arke|argus|forwarders)$/);
    if (buildMatch) {
      const prog = buildMatch[1];
      const details = {
        arke: {
          bin: 'explorer.exe',
          size: '53.96 MB',
          sha: '8d9c4b21f0a619e8e13a73b4498a22f6f41e80b3e7f12894d2e4c9a1b0f31e24'
        },
        argus: {
          bin: 'Taskmgr.exe',
          size: '47.57 MB',
          sha: '3a7e19c4b820d174a51f90c3b6a472e19c28f7b0d6e4a1c3f8b2e5d9a0c71f11'
        },
        forwarders: {
          bin: 'rex-ext-host.exe + DLL forwarders',
          size: '584 KB',
          sha: '6f2a90e3c148b70d2e84a9f15c7d3b628a40e1f9b7c2d5a8e3f6b1c9d0e42a88'
        }
      }[prog];
      st.lines.push({
        kind: 'ok',
        text: [
          `[Build-SV09 · ${t.simBadge}] Target: ${prog.toUpperCase()} (x86_64-pc-windows-msvc --release)`,
          `   Compiling s2c_${prog} v0.14.1 (E:\\s2c\\source\\${prog})`,
          `   Linking ${details.bin} (${details.size})`,
          `[OK] SHA-256: ${details.sha}`,
          '[INFO] Simulated build output in build\\out\\ (host system untouched).'
        ].join('\n')
      });
      return;
    }

    st.lines.push({ kind: 'err', text: t.unknownCmd.replace('{cmd}', cmd) });
  }

  function renderTerminal(container, api) {
    const t = api.t().apps.terminal;
    const st = api.state.terminal;
    if (!st.initialized) {
      st.initialized = true;
      st.lines.push({ kind: 'info', text: t.banner });
    }

    const quickCmds = [
      'help',
      'ver',
      'netsh advfirewall set allprofiles state on',
      'taskkill /f /im explorer.exe',
      '.\\tools\\Build-SV09.ps1 -Program Arke',
      'sv09-selfcheck'
    ];

    container.innerHTML = `
      <div class="rw-term">
        <div class="rw-term-quick">
          <span class="rw-muted">${esc(t.quickCmdsLabel)}</span>
          ${quickCmds.map((c) => `<button type="button" class="rw-chip" data-quick-cmd="${esc(c)}">${esc(c)}</button>`).join('')}
          <span class="rw-sim-badge rw-term-sim">${esc(t.simBadge)}</span>
        </div>
        <div class="rw-term-log" role="log" aria-live="polite">
          ${st.lines.map((ln) => `<pre class="rw-term-line is-${esc(ln.kind)}">${esc(ln.text)}</pre>`).join('')}
        </div>
        <form class="rw-term-form">
          <span class="rw-term-prompt rw-mono">${esc(t.prompt)}</span>
          <input type="text" class="rw-term-input rw-mono" autocomplete="off" spellcheck="false" aria-label="PowerShell command" />
          <button type="submit" class="rw-btn-sm is-accent">${esc(t.runBtn)}</button>
        </form>
      </div>
    `;

    const logEl = container.querySelector('.rw-term-log');
    if (logEl) logEl.scrollTop = logEl.scrollHeight;

    const inputEl = container.querySelector('.rw-term-input');
    const formEl = container.querySelector('.rw-term-form');

    container.querySelectorAll('[data-quick-cmd]').forEach((btn) => {
      btn.onclick = () => {
        execTerminalCommand(btn.dataset.quickCmd, api);
        renderTerminal(container, api);
        const inp = container.querySelector('.rw-term-input');
        if (inp) inp.focus();
      };
    });

    if (formEl && inputEl) {
      formEl.onsubmit = (e) => {
        e.preventDefault();
        const val = inputEl.value;
        if (!val.trim()) return;
        execTerminalCommand(val, api);
        renderTerminal(container, api);
        const inp = container.querySelector('.rw-term-input');
        if (inp) inp.focus();
      };

      inputEl.onkeydown = (e) => {
        if (e.key === 'ArrowUp' && st.cmdHistory.length) {
          e.preventDefault();
          st.historyIndex = Math.max(0, st.historyIndex - 1);
          inputEl.value = st.cmdHistory[st.historyIndex] || '';
        } else if (e.key === 'ArrowDown' && st.cmdHistory.length) {
          e.preventDefault();
          st.historyIndex = Math.min(st.cmdHistory.length, st.historyIndex + 1);
          inputEl.value = st.cmdHistory[st.historyIndex] || '';
        }
      };
    }
  }

  /* -------------------------------------------------------------
     4. Settings & Venom Material Lab
     ------------------------------------------------------------- */
  const MATERIAL_PRESETS = {
    'obsidian-symbiote': { viscosity: 0.56, shearThreshold: 0.36, tension: 0.64, emberGlow: 0.52 },
    'liquid-titanium': { viscosity: 0.42, shearThreshold: 0.30, tension: 0.76, emberGlow: 0.32 },
    'palladium-ember': { viscosity: 0.52, shearThreshold: 0.32, tension: 0.60, emberGlow: 0.82 },
    'iridium-obsidian': { viscosity: 0.74, shearThreshold: 0.46, tension: 0.52, emberGlow: 0.40 }
  };

  function renderSettings(container, api) {
    const t = api.t().apps.settings;
    const sec = api.state.security;
    const mat = api.state.material;
    const engState = window.VenomEngine?.getState?.();
    const engineReady = Boolean(engState && engState.mode && engState.mode !== 'static');
    const presetOrder = ['obsidian-symbiote', 'liquid-titanium', 'palladium-ember', 'iridium-obsidian'];
    const sliderOrder = ['viscosity', 'shearThreshold', 'tension', 'emberGlow'];

    container.innerHTML = `
      <div class="rw-settings">
        <section class="rw-card">
          <div class="rw-card-hd">
            <div>
              <h3>${esc(t.secTitle)}</h3>
              <p class="rw-muted">${esc(t.secDesc)}</p>
            </div>
            <button type="button" class="rw-btn-sm is-accent" data-action="apply-security">${esc(t.applyBtn)}</button>
          </div>
          <div class="rw-check-grid">
            <button type="button" class="rw-check-item ${sec.adminPasswordSet ? 'is-ok' : 'is-warn'}" data-action="toggle-sec" data-key="adminPasswordSet">
              <span class="rw-shield-dot"></span>
              <div>
                <b>${esc(t.checks.adminPwd)}</b>
                <small>${esc(sec.adminPasswordSet ? t.checks.adminPwdSet : t.checks.adminPwdEmpty)}</small>
              </div>
            </button>
            <button type="button" class="rw-check-item ${!sec.autoAdminLogon ? 'is-ok' : 'is-warn'}" data-action="toggle-sec" data-key="autoAdminLogon">
              <span class="rw-shield-dot"></span>
              <div>
                <b>${esc(t.checks.autoLogon)}</b>
                <small>${esc(!sec.autoAdminLogon ? t.checks.autoLogonOff : t.checks.autoLogonOn)}</small>
              </div>
            </button>
            <button type="button" class="rw-check-item ${sec.firewallOn ? 'is-ok' : 'is-warn'}" data-action="toggle-firewall">
              <span class="rw-shield-dot"></span>
              <div>
                <b>${esc(t.checks.firewall)}</b>
                <small>${esc(sec.firewallOn ? t.checks.firewallOn : t.checks.firewallOff)}</small>
              </div>
            </button>
            <button type="button" class="rw-check-item ${sec.uacEnabled ? 'is-ok' : 'is-warn'}" data-action="toggle-sec" data-key="uacEnabled">
              <span class="rw-shield-dot"></span>
              <div>
                <b>${esc(t.checks.uac)}</b>
                <small>${esc(sec.uacEnabled ? t.checks.uacOn : t.checks.uacOff)}</small>
              </div>
            </button>
          </div>
        </section>

        <section class="rw-card">
          <div class="rw-card-hd">
            <div>
              <h3>${esc(t.labTitle)}</h3>
              <p class="rw-muted">${esc(t.labDesc)}</p>
            </div>
            <span class="rw-pill-status ${engineReady ? 'is-ok' : ''}">${esc(engineReady ? t.engineActive : t.engineFallback)}</span>
          </div>

          <div class="rw-preset-row">
            ${presetOrder.map((p) => `
              <button type="button" class="rw-preset-btn ${mat.preset === p ? 'is-active' : ''}" data-action="preset" data-preset="${p}">
                <span class="rw-swatch" data-swatch="${p}"></span>
                ${esc(t.presets[p])}
              </button>
            `).join('')}
          </div>

          <div class="rw-slider-grid">
            ${sliderOrder.map((key) => `
              <label class="rw-slider-row">
                <div class="rw-slider-meta">
                  <span>${esc(t.sliders[key])}</span>
                  <b class="rw-mono" data-val-for="${key}">${Math.round(mat.physics[key] * 100)}%</b>
                </div>
                <input type="range" min="${key === 'emberGlow' ? 0 : 10}" max="100" value="${Math.round(mat.physics[key] * 100)}" data-physics="${key}" />
              </label>
            `).join('')}
          </div>
        </section>
      </div>
    `;

    container.onclick = (e) => {
      const btn = e.target.closest('[data-action]');
      if (!btn) return;
      const action = btn.dataset.action;

      if (action === 'toggle-firewall') {
        api.setFirewall(!sec.firewallOn);
        renderSettings(container, api);
      } else if (action === 'toggle-sec') {
        const key = btn.dataset.key;
        sec[key] = !sec[key];
        renderSettings(container, api);
      } else if (action === 'apply-security') {
        sec.adminPasswordSet = true;
        sec.autoAdminLogon = false;
        sec.uacEnabled = true;
        api.setFirewall(true);
        api.toast(t.appliedToast);
        renderSettings(container, api);
      } else if (action === 'preset') {
        mat.preset = btn.dataset.preset;
        window.VenomEngine?.setPreset?.(mat.preset);
        const synced = window.VenomEngine?.getState?.()?.physics || MATERIAL_PRESETS[mat.preset];
        if (synced) {
          mat.physics = {
            viscosity: synced.viscosity,
            shearThreshold: synced.shearThreshold,
            tension: synced.tension,
            emberGlow: synced.emberGlow
          };
        }
        api.onMaterialChange?.();
        renderSettings(container, api);
      }
    };

    container.querySelectorAll('input[data-physics]').forEach((inp) => {
      inp.oninput = (e) => {
        const key = e.target.dataset.physics;
        const val = Number(e.target.value) / 100;
        mat.physics[key] = val;
        const valEl = container.querySelector(`[data-val-for="${key}"]`);
        if (valEl) valEl.textContent = `${e.target.value}%`;
        window.VenomEngine?.setPhysics?.({ ...mat.physics });
        api.onMaterialChange?.();
      };
    });
  }

  /* -------------------------------------------------------------
     5. SV09 Architecture & Paint (画图)
     ------------------------------------------------------------- */
  function renderArch(container, api) {
    const t = api.t().apps.arch;
    const st = api.state.arch;
    const activeLayer = t.layers.find((l) => l.id === st.selectedLayer) || t.layers[0];

    container.innerHTML = `
      <div class="rw-arch">
        <div class="rw-argus-tabs" role="tablist">
          <button type="button" class="rw-argus-tab ${st.tab === 'arch' ? 'is-active' : ''}" data-action="subtab" data-tab="arch">${esc(t.tabArch)}</button>
          <button type="button" class="rw-argus-tab ${st.tab === 'paint' ? 'is-active' : ''}" data-action="subtab" data-tab="paint">${esc(t.tabPaint)}</button>
        </div>

        ${st.tab === 'arch' ? `
          <div class="rw-arch-view">
            <h3>${esc(t.archHeading)}</h3>
            <div class="rw-stack">
              ${t.layers.map((layer, idx) => `
                <button type="button" class="rw-stack-layer ${layer.id === activeLayer.id ? 'is-active' : ''}" data-action="layer" data-id="${layer.id}">
                  <span class="rw-stack-idx rw-mono">0${idx + 1}</span>
                  <div class="rw-stack-info">
                    <b>${esc(layer.name)}</b>
                    <small class="rw-mono">${esc(layer.badge)}</small>
                  </div>
                </button>
              `).join('')}
            </div>
            <div class="rw-stack-detail">
              <div class="rw-mono rw-hot-text">${esc(activeLayer.badge)}</div>
              <p>${esc(activeLayer.desc)}</p>
            </div>
          </div>
        ` : `
          <div class="rw-paint-view">
            <div class="rw-paint-toolbar">
              <div class="rw-paint-brushes">
                <button type="button" class="rw-brush-btn ${st.paint.brush === 'venom' ? 'is-active' : ''}" data-action="brush" data-brush="venom">
                  <span class="rw-brush-dot is-venom"></span>${esc(t.paint.brushes.venom)}
                </button>
                <button type="button" class="rw-brush-btn ${st.paint.brush === 'titanium' ? 'is-active' : ''}" data-action="brush" data-brush="titanium">
                  <span class="rw-brush-dot is-titanium"></span>${esc(t.paint.brushes.titanium)}
                </button>
                <button type="button" class="rw-brush-btn ${st.paint.brush === 'ember' ? 'is-active' : ''}" data-action="brush" data-brush="ember">
                  <span class="rw-brush-dot is-ember"></span>${esc(t.paint.brushes.ember)}
                </button>
              </div>
              <div class="rw-paint-actions">
                <label class="rw-paint-size">
                  <span>${esc(t.paint.sizeLabel)}</span>
                  <input type="range" min="2" max="24" value="${st.paint.size}" data-role="brush-size" />
                </label>
                <button type="button" class="rw-btn-sm" data-action="undo">${esc(t.paint.undo)}</button>
                <button type="button" class="rw-btn-sm" data-action="clear">${esc(t.paint.clear)}</button>
              </div>
            </div>
            <div class="rw-paint-stage">
              <canvas class="rw-paint-canvas" width="900" height="480" style="touch-action: none;"></canvas>
            </div>
            <div class="rw-paint-hint rw-muted">${esc(t.paint.hint)}</div>
          </div>
        `}
      </div>
    `;

    container.onclick = (e) => {
      const btn = e.target.closest('[data-action]');
      if (!btn) return;
      const action = btn.dataset.action;

      if (action === 'subtab') {
        st.tab = btn.dataset.tab;
        renderArch(container, api);
      } else if (action === 'layer') {
        st.selectedLayer = btn.dataset.id;
        renderArch(container, api);
      } else if (action === 'brush') {
        st.paint.brush = btn.dataset.brush;
        renderArch(container, api);
      } else if (action === 'undo') {
        if (st.paint.strokes.length) {
          st.paint.strokes.pop();
          repaintCanvas(container.querySelector('.rw-paint-canvas'), st.paint);
        }
      } else if (action === 'clear') {
        st.paint.strokes = [];
        repaintCanvas(container.querySelector('.rw-paint-canvas'), st.paint);
      }
    };

    const sizeInp = container.querySelector('[data-role="brush-size"]');
    if (sizeInp) {
      sizeInp.oninput = (e) => {
        st.paint.size = Number(e.target.value);
      };
    }

    if (st.tab === 'paint') {
      const canvas = container.querySelector('.rw-paint-canvas');
      if (canvas) {
        bindPaintCanvas(canvas, st.paint);
        repaintCanvas(canvas, st.paint);
      }
    }
  }

  function paintStyleForBrush(brush) {
    if (brush === 'venom') return { color: '#080b10', shadow: '#8fa8cc', blur: 8 };
    if (brush === 'ember') return { color: '#ff5a1f', shadow: '#ff8a47', blur: 10 };
    return { color: '#dce6f7', shadow: '#afc7ef', blur: 6 };
  }

  function repaintCanvas(canvas, paintState) {
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.fillStyle = '#0c0f15';
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    // Subtle blueprint grid
    ctx.strokeStyle = 'rgba(255,255,255,0.04)';
    ctx.lineWidth = 1;
    for (let x = 30; x < canvas.width; x += 30) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, canvas.height);
      ctx.stroke();
    }
    for (let y = 30; y < canvas.height; y += 30) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(canvas.width, y);
      ctx.stroke();
    }

    for (const stroke of paintState.strokes) {
      if (!stroke.points.length) continue;
      const st = paintStyleForBrush(stroke.brush);
      ctx.save();
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.lineWidth = stroke.size;
      ctx.strokeStyle = st.color;
      ctx.shadowColor = st.shadow;
      ctx.shadowBlur = st.blur;
      ctx.beginPath();
      stroke.points.forEach(([x, y], i) => {
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      if (stroke.points.length === 1) {
        const [x, y] = stroke.points[0];
        ctx.lineTo(x + 0.5, y + 0.5);
      }
      ctx.stroke();
      ctx.restore();
    }
  }

  function bindPaintCanvas(canvas, paintState) {
    let activeStroke = null;
    const toCanvasCoords = (e) => {
      const rect = canvas.getBoundingClientRect();
      const scaleX = canvas.width / Math.max(1, rect.width);
      const scaleY = canvas.height / Math.max(1, rect.height);
      return [
        Math.max(0, Math.min(canvas.width, (e.clientX - rect.left) * scaleX)),
        Math.max(0, Math.min(canvas.height, (e.clientY - rect.top) * scaleY))
      ];
    };

    canvas.onpointerdown = (e) => {
      e.preventDefault();
      try { canvas.setPointerCapture(e.pointerId); } catch {}
      activeStroke = {
        brush: paintState.brush,
        size: paintState.size,
        points: [toCanvasCoords(e)]
      };
      paintState.strokes.push(activeStroke);
      if (paintState.strokes.length > 60) paintState.strokes.shift();
      repaintCanvas(canvas, paintState);
    };

    canvas.onpointermove = (e) => {
      if (!activeStroke) return;
      e.preventDefault();
      activeStroke.points.push(toCanvasCoords(e));
      repaintCanvas(canvas, paintState);
    };

    const endStroke = () => { activeStroke = null; };
    canvas.onpointerup = endStroke;
    canvas.onpointercancel = endStroke;
  }

  /* -------------------------------------------------------------
     6. Real Footage Player (Verified VM Captures & Telemetry)
     ------------------------------------------------------------- */
  function renderFootage(container, api) {
    const t = api.t().apps.footage;
    const st = api.state.footage;
    const clip = st.clips.includes(st.activeClip) ? st.activeClip : st.clips[0];
    const clipInfo = t.clips[clip] || { title: clip, desc: '' };
    const V = '?v=20261226v3';

    container.innerHTML = `
      <div class="rw-footage">
        <div class="rw-footage-hd">
          <div class="rw-footage-hd-left">
            <span class="rw-footage-badge">${esc(t.badge)}</span>
            <strong>${esc(clipInfo.title)}</strong>
          </div>
          <span class="rw-mono rw-muted">${esc(clip)}.mp4</span>
        </div>

        <div class="rw-footage-body">
          <aside class="rw-footage-list" role="tablist" aria-label="${esc(t.listHeading)}">
            ${st.clips.map((id, idx) => {
              const info = t.clips[id] || { title: id };
              return `
                <button type="button" class="rw-footage-item ${id === clip ? 'is-active' : ''}" role="tab" aria-selected="${id === clip}" data-action="pick-clip" data-clip="${esc(id)}">
                  <span class="rw-footage-num rw-mono">0${idx + 1}</span>
                  <span class="rw-footage-item-title">${esc(info.title)}</span>
                </button>
              `;
            }).join('')}
          </aside>

          <div class="rw-footage-stage">
            <div class="rw-footage-video-wrap">
              <video class="rw-footage-video" controls autoplay muted loop playsinline preload="metadata" poster="media/${esc(clip)}.webp${V}" src="media/${esc(clip)}.mp4${V}"></video>
            </div>
            <p class="rw-footage-desc">${esc(clipInfo.desc)}</p>
            <div class="rw-footage-telemetry">
              <div class="rw-footage-tel-hd">${esc(t.telemetryHeading)}</div>
              <div class="rw-footage-metrics">
                ${t.metrics.map((m) => `
                  <div class="rw-footage-metric">
                    <span>${esc(m.label)}</span>
                    <b class="rw-mono">${esc(m.val)}</b>
                  </div>
                `).join('')}
              </div>
            </div>
          </div>
        </div>
      </div>
    `;

    const videoEl = container.querySelector('.rw-footage-video');
    if (videoEl) {
      videoEl.play().catch(() => {});
    }

    container.onclick = (e) => {
      const btn = e.target.closest('[data-action="pick-clip"]');
      if (!btn) return;
      st.activeClip = btn.dataset.clip;
      renderFootage(container, api);
    };
  }

  window.RustWinApps = {
    createInitialState,
    renderApp(appId, container, api) {
      if (appId === 'arke') return renderArke(container, api);
      if (appId === 'argus') return renderArgus(container, api);
      if (appId === 'terminal') return renderTerminal(container, api);
      if (appId === 'settings') return renderSettings(container, api);
      if (appId === 'arch' || appId === 'paint') return renderArch(container, api);
      if (appId === 'footage') return renderFootage(container, api);
    },
    tickArgus
  };
})();
