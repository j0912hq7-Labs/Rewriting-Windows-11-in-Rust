/* os-shell.js — Interactive RustWindows11 Web OS shell, window manager, taskbar & 1s lifeline recovery */
(() => {
  'use strict';

  const ICONS = {
    thispc: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>',
    arke: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/></svg>',
    argus: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12h4l2.5-6 4 12 2.5-6H21"/></svg>',
    terminal: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M12 15h5"/></svg>',
    settings: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M12 3v2m0 14v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M3 12h2m14 0h2M4.9 19.1l1.4-1.4m11.4-11.4 1.4-1.4"/></svg>',
    arch: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 3 8l9 5 9-5-9-5ZM3 13l9 5 9-5M3 18l9 5 9-5"/></svg>',
    paint: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3a9 9 0 0 0 0 18c1.7 0 2.5-1 2.5-2.2 0-.6-.2-1.1-.6-1.5-.4-.4-.2-1.1.4-1.1H16a5 5 0 0 0 5-5c0-4.4-4-8.2-9-8.2Z"/><circle cx="7.5" cy="11.5" r="1"/><circle cx="10.5" cy="7.5" r="1"/><circle cx="14.5" cy="7.5" r="1"/></svg>',
    recycle: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13"/></svg>',
    shield: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-3Z"/></svg>',
    file: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h8l4 4v14H6Z"/><path d="M14 3v4h4"/></svg>',
    win: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2.5" y="2.5" width="6.5" height="6.5" rx="1"/><rect x="11" y="2.5" width="6.5" height="6.5" rx="1"/><rect x="2.5" y="11" width="6.5" height="6.5" rx="1"/><rect x="11" y="11" width="6.5" height="6.5" rx="1"/></svg>'
  };

  function esc(str) {
    return String(str ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function isMobileWidth(root) {
    const w = root?.clientWidth || window.innerWidth;
    return w < 768 || window.innerWidth < 768;
  }

  function createOSInstance(hostContainer, initialLocale) {
    const i18n = window.RustWinI18n;
    const appsMod = window.RustWinApps;
    if (!i18n || !appsMod) {
      throw new Error('RustWinI18n and RustWinApps must be loaded before os-shell.js');
    }

    let locale = i18n.resolveLocale(initialLocale || document.documentElement.lang);
    const t = () => i18n.get(locale);
    const state = appsMod.createInitialState();

    let shellStatus = 'running'; // 'running' | 'recovering'
    let wallpaperMode = 'venom'; // 'venom' | 'classic'
    let startOpen = false;
    let quickOpen = false;
    let switcherOpen = false;
    let contextMenu = null; // { x, y }
    let mobileWinPickerOpen = false;
    let cssFullscreen = false;
    let selectedDesktopId = null;
    let nextZ = 20;
    let recoveryTimer = null;
    let argusTimer = null;
    let clockTimer = null;
    let toastTimer = null;
    let wallpaperRaf = 0;

    // Pinned desktop icons (base 7 + user pinned items from Arke)
    const baseDesktopIcons = [
      { id: 'thispc', appId: 'arke', openPath: 'thispc', icon: 'thispc', labelKey: 'thispc' },
      { id: 'arke', appId: 'arke', openPath: 'windows', icon: 'arke', labelKey: 'arke' },
      { id: 'argus', appId: 'argus', icon: 'argus', labelKey: 'argus' },
      { id: 'terminal', appId: 'terminal', icon: 'terminal', labelKey: 'terminal' },
      { id: 'settings', appId: 'settings', icon: 'settings', labelKey: 'settings' },
      { id: 'arch', appId: 'arch', icon: 'arch', labelKey: 'arch' },
      { id: 'recycle', appId: 'arke', openPath: 'recycle', icon: 'recycle', labelKey: 'recycle' }
    ];
    const pinnedDesktopItems = [];

    // Open windows registry
    const windows = [];
    let activeWinId = null;

    // Default staggered bounds for desktop windows
    const DEFAULT_GEOM = {
      arke: { x: 46, y: 28, w: 690, h: 430 },
      argus: { x: 112, y: 54, w: 660, h: 420 },
      terminal: { x: 158, y: 78, w: 640, h: 390 },
      settings: { x: 90, y: 40, w: 680, h: 440 },
      arch: { x: 135, y: 46, w: 670, h: 440 }
    };

    hostContainer.innerHTML = '';
    const root = document.createElement('div');
    root.className = 'rw-os-root';
    root.tabIndex = 0;
    root.setAttribute('role', 'region');
    root.setAttribute('aria-label', 'RustWindows11 Web OS');
    hostContainer.appendChild(root);

    function getAppTitle(win) {
      const tt = t();
      if (win.appId === 'arch' && state.arch.tab === 'paint') {
        return tt.startMenu.items.paint.name;
      }
      return tt.apps[win.appId]?.title || win.appId;
    }

    function showToast(msg, sub, isAlert) {
      const toastEl = root.querySelector('.rw-toast');
      if (!toastEl) return;
      clearTimeout(toastTimer);
      toastEl.className = `rw-toast is-visible ${isAlert ? 'is-alert' : ''}`;
      toastEl.innerHTML = `<b>${esc(msg)}</b>${sub ? `<span>${esc(sub)}</span>` : ''}`;
      toastTimer = setTimeout(() => {
        toastEl.classList.remove('is-visible');
      }, 3200);
    }

    function setFirewall(on) {
      state.security.firewallOn = Boolean(on);
      renderTaskbar();
      renderQuickSettings();
      const settingsWin = windows.find((w) => w.appId === 'settings');
      if (settingsWin) {
        const body = root.querySelector(`.rw-win[data-win-id="${settingsWin.id}"] .rw-win-body`);
        if (body) appsMod.renderApp('settings', body, appApi);
      }
    }

    function pinDesktopItem(item) {
      if (pinnedDesktopItems.some((x) => x.id === item.id)) return false;
      pinnedDesktopItems.push(item);
      renderDesktopIcons();
      return true;
    }

    function triggerRecovery() {
      // Idempotency lock: repeated triggers during recovery window are no-ops
      if (shellStatus === 'recovering') return false;
      shellStatus = 'recovering';
      startOpen = false;
      quickOpen = false;
      switcherOpen = false;
      contextMenu = null;
      mobileWinPickerOpen = false;

      renderBezel();
      renderPopovers();
      const stage = root.querySelector('.rw-desktop-stage');
      const taskbar = root.querySelector('.rw-taskbar');
      const iconsLayer = root.querySelector('.rw-desktop-icons');
      const recoveryBanner = root.querySelector('.rw-recovery-banner');

      if (stage) stage.classList.add('is-recovering');
      if (taskbar) taskbar.classList.add('is-shell-hidden');
      if (iconsLayer) iconsLayer.classList.add('is-shell-hidden');
      if (recoveryBanner) {
        const r = t().recovery;
        recoveryBanner.innerHTML = `
          <div class="rw-recovery-pulse"></div>
          <div>
            <b>${esc(r.title)}</b>
            <span>${esc(r.desc)}</span>
          </div>
        `;
        recoveryBanner.hidden = false;
      }

      // Refresh Argus button disabled state if open
      const argusWin = windows.find((w) => w.appId === 'argus');
      if (argusWin) {
        const body = root.querySelector(`.rw-win[data-win-id="${argusWin.id}"] .rw-win-body`);
        if (body) appsMod.renderApp('argus', body, appApi);
      }

      clearTimeout(recoveryTimer);
      recoveryTimer = setTimeout(() => {
        shellStatus = 'running';
        if (stage) stage.classList.remove('is-recovering');
        if (taskbar) taskbar.classList.remove('is-shell-hidden');
        if (iconsLayer) iconsLayer.classList.remove('is-shell-hidden');
        if (recoveryBanner) recoveryBanner.hidden = true;

        renderBezel();
        const r = t().recovery;
        showToast(r.doneTitle, r.doneDesc, false);

        const argusW = windows.find((w) => w.appId === 'argus');
        if (argusW) {
          const body = root.querySelector(`.rw-win[data-win-id="${argusW.id}"] .rw-win-body`);
          if (body) appsMod.renderApp('argus', body, appApi);
        }
      }, 1000);

      return true;
    }

    const appApi = {
      t,
      state,
      toast: (msg) => showToast(msg),
      setFirewall,
      pinDesktopItem,
      triggerRecovery,
      getShellStatus: () => shellStatus
    };

    /* -----------------------------------------------------------
       Window Management
       ----------------------------------------------------------- */
    function openApp(appId, opts = {}) {
      startOpen = false;
      quickOpen = false;
      switcherOpen = false;
      contextMenu = null;
      mobileWinPickerOpen = false;

      let needsRerender = false;
      if (appId === 'paint') {
        state.arch.tab = 'paint';
        appId = 'arch';
        needsRerender = true;
      } else if (appId === 'arch' && opts.subtab) {
        state.arch.tab = opts.subtab;
        needsRerender = true;
      }

      if (appId === 'arke' && opts.path) {
        const activeTab = state.arke.tabs.find((tb) => tb.id === state.arke.activeTabId) || state.arke.tabs[0];
        if (activeTab) {
          activeTab.path = opts.path;
          activeTab.selectedId = state.arke.fs[opts.path]?.[0]?.id || null;
          needsRerender = true;
        }
      }

      let win = windows.find((w) => w.appId === appId);
      if (!win) {
        const stage = root.querySelector('.rw-desktop-stage');
        const stageW = stage?.clientWidth || 1000;
        const stageH = stage?.clientHeight || 580;
        const base = DEFAULT_GEOM[appId] || { x: 80, y: 40, w: 660, h: 420 };
        const w = Math.min(base.w, Math.max(360, stageW - 32));
        const h = Math.min(base.h, Math.max(260, stageH - 28));
        const x = Math.max(12, Math.min(base.x, Math.max(12, stageW - w - 12)));
        const y = Math.max(10, Math.min(base.y, Math.max(10, stageH - h - 10)));
        win = {
          id: 'win-' + appId,
          appId,
          x,
          y,
          w,
          h,
          minimized: false,
          maximized: false,
          z: ++nextZ
        };
        windows.push(win);
      } else {
        win.minimized = false;
        win.z = ++nextZ;
        if (needsRerender) win.needsRender = true;
      }

      // On mobile (< 768px), single-focus snapped workspace: minimize other windows cleanly
      if (isMobileWidth(root)) {
        windows.forEach((w) => {
          if (w.id !== win.id) w.minimized = true;
        });
      }

      activeWinId = win.id;
      renderWindows();
      renderTaskbar();
      renderPopovers();
      renderMobileDock();

      if (appId === 'terminal') {
        const inp = root.querySelector(`.rw-win[data-win-id="${win.id}"] .rw-term-input`);
        if (inp) setTimeout(() => inp.focus(), 20);
      }
      return win;
    }

    function focusWindow(winId) {
      const win = windows.find((w) => w.id === winId);
      if (!win) return;
      win.minimized = false;
      win.z = ++nextZ;
      if (isMobileWidth(root)) {
        windows.forEach((w) => {
          if (w.id !== win.id) w.minimized = true;
        });
      }
      activeWinId = win.id;
      switcherOpen = false;
      mobileWinPickerOpen = false;
      renderWindows();
      renderTaskbar();
      renderPopovers();
      renderMobileDock();
    }

    function minimizeWindow(winId) {
      const win = windows.find((w) => w.id === winId);
      if (!win) return;
      win.minimized = true;
      if (activeWinId === winId) {
        const top = windows.filter((w) => !w.minimized).sort((a, b) => b.z - a.z)[0];
        activeWinId = top ? top.id : null;
      }
      renderWindows();
      renderTaskbar();
      renderMobileDock();
    }

    function toggleMaximizeWindow(winId) {
      const win = windows.find((w) => w.id === winId);
      if (!win) return;
      win.maximized = !win.maximized;
      win.minimized = false;
      win.z = ++nextZ;
      activeWinId = win.id;
      renderWindows();
      renderTaskbar();
    }

    function closeWindow(winId) {
      const idx = windows.findIndex((w) => w.id === winId);
      if (idx === -1) return;
      windows.splice(idx, 1);
      if (activeWinId === winId) {
        const top = windows.filter((w) => !w.minimized).sort((a, b) => b.z - a.z)[0];
        activeWinId = top ? top.id : null;
      }
      renderWindows();
      renderTaskbar();
      renderMobileDock();
    }

    function toggleTaskbarApp(appId) {
      const existing = windows.find((w) => w.appId === appId);
      if (!existing) {
        openApp(appId);
        return;
      }
      if (existing.minimized) {
        focusWindow(existing.id);
      } else if (activeWinId === existing.id && !isMobileWidth(root)) {
        minimizeWindow(existing.id);
      } else {
        focusWindow(existing.id);
      }
    }

    /* -----------------------------------------------------------
       Render Shell Frame
       ----------------------------------------------------------- */
    root.innerHTML = `
      <div class="rw-bezel">
        <div class="rw-bezel-bar">
          <div class="rw-bezel-left">
            <span class="rw-bezel-led"></span>
            <strong class="rw-bezel-title"></strong>
            <span class="rw-bezel-badge"></span>
          </div>
          <div class="rw-bezel-actions">
            <div class="rw-bezel-pills" data-role="bezel-pills"></div>
            <button type="button" class="rw-bezel-btn" data-bezel="win"></button>
            <button type="button" class="rw-bezel-btn" data-bezel="alttab"></button>
            <button type="button" class="rw-bezel-btn is-ember" data-bezel="crash"></button>
            <button type="button" class="rw-bezel-btn is-primary" data-bezel="fullscreen"></button>
          </div>
        </div>

        <div class="rw-os-viewport">
          <div class="rw-desktop-stage" data-wallpaper="venom">
            <canvas class="rw-wallpaper-canvas" aria-hidden="true"></canvas>
            <div class="rw-desktop-icons" role="list"></div>
            <div class="rw-windows-layer"></div>
            <div class="rw-recovery-banner" hidden role="status" aria-live="assertive"></div>
            <div class="rw-toast" role="status" aria-live="polite"></div>
            <div class="rw-start-popover" hidden></div>
            <div class="rw-quick-popover" hidden></div>
            <div class="rw-switcher-overlay" hidden></div>
            <div class="rw-context-menu" hidden></div>
            <div class="rw-mobile-winpicker" hidden></div>
          </div>

          <div class="rw-taskbar"></div>
          <div class="rw-mobile-dock"></div>
        </div>

        <div class="rw-bezel-foot">
          <span class="rw-bezel-status"></span>
          <span class="rw-bezel-hint"></span>
        </div>
      </div>
    `;

    function renderBezel() {
      const tt = t().bezel;
      const isFs = cssFullscreen || Boolean(document.fullscreenElement && root.contains(document.fullscreenElement));
      root.classList.toggle('os-fullscreen', cssFullscreen);

      root.querySelector('.rw-bezel-title').textContent = tt.brand;
      root.querySelector('.rw-bezel-badge').textContent = tt.buildBadge;
      root.querySelector('[data-bezel="win"]').textContent = tt.winKey;
      root.querySelector('[data-bezel="alttab"]').textContent = tt.altTab;
      root.querySelector('[data-bezel="crash"]').textContent = tt.crashTest;
      root.querySelector('[data-bezel="fullscreen"]').textContent = isFs ? tt.exitFullscreen : tt.fullscreen;
      root.querySelector('.rw-bezel-status').textContent = shellStatus === 'recovering' ? tt.statusRecovering : tt.statusRunning;
      root.querySelector('.rw-bezel-hint').textContent = tt.shortcutHint;

      const pillsHost = root.querySelector('[data-role="bezel-pills"]');
      const quickApps = [
        { id: 'arke', label: 'Arke' },
        { id: 'argus', label: 'Argus' },
        { id: 'terminal', label: 'PS7' },
        { id: 'settings', label: 'Lab' },
        { id: 'paint', label: locale === 'zh-CN' ? '画图' : locale === 'ko' ? '그림판' : 'Paint' }
      ];
      pillsHost.innerHTML = quickApps.map((a) => `
        <button type="button" class="rw-bezel-pill" data-launch="${a.id}">${esc(a.label)}</button>
      `).join('');
    }

    function renderDesktopIcons() {
      const tt = t().desktop.icons;
      const layer = root.querySelector('.rw-desktop-icons');
      const allIcons = [
        ...baseDesktopIcons.map((ic) => ({ ...ic, label: tt[ic.labelKey] })),
        ...pinnedDesktopItems.map((p) => ({
          id: p.id,
          appId: p.openApp || 'arke',
          openPath: p.openPath,
          icon: p.kind === 'pulse' ? 'argus' : p.kind === 'folder' ? 'arke' : 'file',
          label: p.label,
          pinned: true
        }))
      ];

      layer.innerHTML = allIcons.map((ic) => `
        <button type="button" class="rw-desk-icon ${selectedDesktopId === ic.id ? 'is-selected' : ''}" role="listitem" data-icon-id="${esc(ic.id)}" data-app-id="${esc(ic.appId)}" data-open-path="${esc(ic.openPath || '')}">
          <span class="rw-desk-glyph">${ICONS[ic.icon] || ICONS.file}</span>
          <span class="rw-desk-label">${esc(ic.label)}</span>
        </button>
      `).join('');

      layer.querySelectorAll('.rw-desk-icon').forEach((btn) => {
        btn.onclick = (e) => {
          e.stopPropagation();
          selectedDesktopId = btn.dataset.iconId;
          layer.querySelectorAll('.rw-desk-icon').forEach((b) => b.classList.toggle('is-selected', b.dataset.iconId === selectedDesktopId));
          // Single-tap opens immediately on mobile / touch
          if (isMobileWidth(root) || e.pointerType === 'touch') {
            openApp(btn.dataset.appId, { path: btn.dataset.openPath || undefined });
          }
        };
        btn.ondblclick = (e) => {
          e.stopPropagation();
          openApp(btn.dataset.appId, { path: btn.dataset.openPath || undefined });
        };
        btn.onkeydown = (e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            openApp(btn.dataset.appId, { path: btn.dataset.openPath || undefined });
          }
        };
      });
    }

    function renderWindows() {
      const layer = root.querySelector('.rw-windows-layer');
      const wc = t().winControls;
      const existingEls = new Map();
      layer.querySelectorAll('.rw-win').forEach((el) => existingEls.set(el.dataset.winId, el));

      // Remove closed windows
      for (const [id, el] of existingEls.entries()) {
        if (!windows.some((w) => w.id === id)) el.remove();
      }

      windows.forEach((win) => {
        let el = existingEls.get(win.id);
        const isNew = !el;
        if (!el) {
          el = document.createElement('section');
          el.className = 'rw-win';
          el.dataset.winId = win.id;
          el.dataset.appId = win.appId;
          el.setAttribute('role', 'dialog');
          el.innerHTML = `
            <div class="rw-win-bar">
              <div class="rw-win-title">
                <span class="rw-win-glyph"></span>
                <span class="rw-win-name"></span>
              </div>
              <div class="rw-win-btns">
                <button type="button" class="rw-wc-btn" data-wc="min"></button>
                <button type="button" class="rw-wc-btn" data-wc="max"></button>
                <button type="button" class="rw-wc-btn is-close" data-wc="close"></button>
              </div>
            </div>
            <div class="rw-win-body"></div>
            <div class="rw-rh rw-rh-n" data-resize="n"></div>
            <div class="rw-rh rw-rh-s" data-resize="s"></div>
            <div class="rw-rh rw-rh-e" data-resize="e"></div>
            <div class="rw-rh rw-rh-w" data-resize="w"></div>
            <div class="rw-rh rw-rh-ne" data-resize="ne"></div>
            <div class="rw-rh rw-rh-nw" data-resize="nw"></div>
            <div class="rw-rh rw-rh-se" data-resize="se"></div>
            <div class="rw-rh rw-rh-sw" data-resize="sw"></div>
          `;
          layer.appendChild(el);
          bindWindowInteractions(el, win);
        }

        const title = getAppTitle(win);
        el.setAttribute('aria-label', title);
        el.classList.toggle('is-active', activeWinId === win.id && !win.minimized);
        el.classList.toggle('is-minimized', win.minimized);
        el.classList.toggle('is-maximized', win.maximized);
        el.style.zIndex = String(win.z);
        if (!win.maximized) {
          el.style.left = `${win.x}px`;
          el.style.top = `${win.y}px`;
          el.style.width = `${win.w}px`;
          el.style.height = `${win.h}px`;
        } else {
          el.style.left = '';
          el.style.top = '';
          el.style.width = '';
          el.style.height = '';
        }

        el.querySelector('.rw-win-glyph').innerHTML = ICONS[win.appId === 'arch' && state.arch.tab === 'paint' ? 'paint' : win.appId] || ICONS.arke;
        el.querySelector('.rw-win-name').textContent = title;
        const minBtn = el.querySelector('[data-wc="min"]');
        const maxBtn = el.querySelector('[data-wc="max"]');
        const closeBtn = el.querySelector('[data-wc="close"]');
        minBtn.setAttribute('aria-label', wc.minimize);
        minBtn.title = wc.minimize;
        minBtn.textContent = '─';
        maxBtn.setAttribute('aria-label', win.maximized ? wc.restore : wc.maximize);
        maxBtn.title = win.maximized ? wc.restore : wc.maximize;
        maxBtn.textContent = win.maximized ? '❐' : '□';
        closeBtn.setAttribute('aria-label', wc.close);
        closeBtn.title = wc.close;
        closeBtn.textContent = '✕';

        if (isNew || win.needsRender) {
          win.needsRender = false;
          appsMod.renderApp(win.appId, el.querySelector('.rw-win-body'), appApi);
        }
      });
    }

    function bindWindowInteractions(el, win) {
      el.onpointerdown = () => {
        if (activeWinId !== win.id) {
          focusWindow(win.id);
        }
      };

      el.querySelectorAll('[data-wc]').forEach((btn) => {
        btn.onclick = (e) => {
          e.stopPropagation();
          const act = btn.dataset.wc;
          if (act === 'min') minimizeWindow(win.id);
          else if (act === 'max') toggleMaximizeWindow(win.id);
          else if (act === 'close') closeWindow(win.id);
        };
      });

      const bar = el.querySelector('.rw-win-bar');
      bar.ondblclick = (e) => {
        if (e.target.closest('button')) return;
        toggleMaximizeWindow(win.id);
      };

      bar.onpointerdown = (e) => {
        if (e.target.closest('button') || win.maximized || isMobileWidth(root)) return;
        e.preventDefault();
        focusWindow(win.id);
        const stage = root.querySelector('.rw-desktop-stage');
        const startX = e.clientX;
        const startY = e.clientY;
        const origX = win.x;
        const origY = win.y;

        const onMove = (ev) => {
          const sw = stage?.clientWidth || 1000;
          const sh = stage?.clientHeight || 580;
          const maxX = Math.max(0, sw - win.w);
          const maxY = Math.max(0, sh - 44);
          win.x = Math.max(0, Math.min(maxX, origX + (ev.clientX - startX)));
          win.y = Math.max(0, Math.min(maxY, origY + (ev.clientY - startY)));
          el.style.left = `${win.x}px`;
          el.style.top = `${win.y}px`;
        };
        const onUp = () => {
          window.removeEventListener('pointermove', onMove);
          window.removeEventListener('pointerup', onUp);
        };
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
      };

      el.querySelectorAll('[data-resize]').forEach((handle) => {
        handle.onpointerdown = (e) => {
          if (win.maximized || isMobileWidth(root)) return;
          e.preventDefault();
          e.stopPropagation();
          focusWindow(win.id);
          const dir = handle.dataset.resize;
          const stage = root.querySelector('.rw-desktop-stage');
          const sw = stage?.clientWidth || 1000;
          const sh = stage?.clientHeight || 580;
          const startX = e.clientX;
          const startY = e.clientY;
          const ox = win.x;
          const oy = win.y;
          const ow = win.w;
          const oh = win.h;
          const minW = 360;
          const minH = 260;

          const onMove = (ev) => {
            const dx = ev.clientX - startX;
            const dy = ev.clientY - startY;
            let nx = ox;
            let ny = oy;
            let nw = ow;
            let nh = oh;

            if (dir.includes('e')) nw = Math.max(minW, Math.min(sw - ox, ow + dx));
            if (dir.includes('s')) nh = Math.max(minH, Math.min(sh - oy, oh + dy));
            if (dir.includes('w')) {
              const clampedDx = Math.min(ow - minW, Math.max(-ox, dx));
              nx = ox + clampedDx;
              nw = ow - clampedDx;
            }
            if (dir.includes('n')) {
              const clampedDy = Math.min(oh - minH, Math.max(-oy, dy));
              ny = oy + clampedDy;
              nh = oh - clampedDy;
            }
            win.x = nx;
            win.y = ny;
            win.w = nw;
            win.h = nh;
            el.style.left = `${nx}px`;
            el.style.top = `${ny}px`;
            el.style.width = `${nw}px`;
            el.style.height = `${nh}px`;
          };
          const onUp = () => {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onUp);
          };
          window.addEventListener('pointermove', onMove);
          window.addEventListener('pointerup', onUp);
        };
      });
    }

    function renderTaskbar() {
      const tt = t();
      const tb = root.querySelector('.rw-taskbar');
      const pinnedIds = ['arke', 'argus', 'terminal', 'settings', 'arch'];
      const fwOn = state.security.firewallOn;
      const now = new Date();
      const timeStr = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
      const dateStr = `${now.getFullYear()}/${String(now.getMonth() + 1).padStart(2, '0')}/${String(now.getDate()).padStart(2, '0')}`;

      tb.innerHTML = `
        <div class="rw-tb-left">
          <button type="button" class="rw-tb-start ${startOpen ? 'is-open' : ''}" data-tb="start" aria-label="${esc(tt.taskbar.start)}" aria-expanded="${startOpen}">
            ${ICONS.win}<span>${esc(tt.taskbar.start)}</span>
          </button>
          <button type="button" class="rw-tb-search" data-tb="search">
            <span>⌕</span><span>${esc(tt.taskbar.searchPlaceholder)}</span>
          </button>
        </div>

        <div class="rw-tb-apps">
          ${pinnedIds.map((appId) => {
            const win = windows.find((w) => w.appId === appId);
            const isActive = win && activeWinId === win.id && !win.minimized;
            const isOpen = Boolean(win);
            const label = appId === 'arch' && state.arch.tab === 'paint' ? tt.startMenu.items.paint.name : tt.apps[appId].title;
            return `
              <button type="button" class="rw-tb-app ${isOpen ? 'is-open' : ''} ${isActive ? 'is-active' : ''}" data-tb-app="${appId}" title="${esc(label)}">
                ${ICONS[appId === 'arch' && state.arch.tab === 'paint' ? 'paint' : appId]}
                <span class="rw-tb-app-txt">${esc(label.split(' ')[0])}</span>
                <i class="rw-tb-pill"></i>
              </button>
            `;
          }).join('')}
        </div>

        <div class="rw-tb-tray">
          <button type="button" class="rw-tray-btn rw-fw-badge ${fwOn ? 'is-safe' : 'is-risk'}" data-tb="firewall" title="${esc(fwOn ? tt.taskbar.trayFirewallOn : tt.taskbar.trayFirewallOff)}">
            ${ICONS.shield}
          </button>
          <button type="button" class="rw-tray-btn rw-ime-btn" data-tb="ime" title="${esc(tt.taskbar.trayIme)}">${esc(tt.langLabel)}</button>
          <button type="button" class="rw-tray-btn ${quickOpen ? 'is-open' : ''}" data-tb="quick" title="${esc(tt.taskbar.trayQuick)}" aria-expanded="${quickOpen}">⚙</button>
          <div class="rw-tray-clock" title="${esc(tt.taskbar.trayClockTitle)}">
            <b>${esc(timeStr)}</b>
            <span>${esc(dateStr)}</span>
          </div>
        </div>
      `;

      tb.onclick = (e) => {
        const appBtn = e.target.closest('[data-tb-app]');
        if (appBtn) {
          toggleTaskbarApp(appBtn.dataset.tbApp);
          return;
        }
        const actBtn = e.target.closest('[data-tb]');
        if (!actBtn) return;
        const act = actBtn.dataset.tb;
        if (act === 'start') {
          startOpen = !startOpen;
          quickOpen = false;
          switcherOpen = false;
          renderPopovers();
          renderTaskbar();
        } else if (act === 'search') {
          startOpen = true;
          quickOpen = false;
          switcherOpen = false;
          renderPopovers();
          renderTaskbar();
          const inp = root.querySelector('.rw-start-search');
          if (inp) setTimeout(() => inp.focus(), 10);
        } else if (act === 'firewall') {
          openApp('settings');
        } else if (act === 'ime') {
          const order = ['zh-CN', 'en', 'ko'];
          const next = order[(order.indexOf(locale) + 1) % order.length];
          setLocale(next);
        } else if (act === 'quick') {
          quickOpen = !quickOpen;
          startOpen = false;
          switcherOpen = false;
          renderPopovers();
          renderTaskbar();
        }
      };
    }

    function renderMobileDock() {
      const tt = t().mobileDock;
      const dock = root.querySelector('.rw-mobile-dock');
      const hasOpen = windows.length > 0;
      const anyVisible = windows.some((w) => !w.minimized);

      dock.innerHTML = `
        <button type="button" class="rw-dock-btn ${!anyVisible && !startOpen && !quickOpen ? 'is-active' : ''}" data-dock="desktop">
          ${ICONS.thispc}<span>${esc(tt.desktop)}</span>
        </button>
        <button type="button" class="rw-dock-btn ${startOpen ? 'is-active' : ''}" data-dock="start">
          ${ICONS.win}<span>${esc(tt.start)}</span>
        </button>
        <button type="button" class="rw-dock-btn ${anyVisible ? 'is-active' : ''}" data-dock="windows">
          ${ICONS.arch}<span>${esc(tt.windows)}${hasOpen ? ` (${windows.length})` : ''}</span>
        </button>
        <button type="button" class="rw-dock-btn ${quickOpen ? 'is-active' : ''}" data-dock="quick">
          ${ICONS.shield}<span>${esc(tt.quick)}</span>
        </button>
      `;

      dock.onclick = (e) => {
        const btn = e.target.closest('[data-dock]');
        if (!btn) return;
        const mode = btn.dataset.dock;
        if (mode === 'desktop') {
          startOpen = false;
          quickOpen = false;
          mobileWinPickerOpen = false;
          windows.forEach((w) => { w.minimized = true; });
          renderWindows();
          renderPopovers();
          renderTaskbar();
          renderMobileDock();
        } else if (mode === 'start') {
          startOpen = !startOpen;
          quickOpen = false;
          mobileWinPickerOpen = false;
          renderPopovers();
          renderTaskbar();
          renderMobileDock();
        } else if (mode === 'quick') {
          quickOpen = !quickOpen;
          startOpen = false;
          mobileWinPickerOpen = false;
          renderPopovers();
          renderTaskbar();
          renderMobileDock();
        } else if (mode === 'windows') {
          startOpen = false;
          quickOpen = false;
          if (!windows.length) {
            renderPopovers();
            renderTaskbar();
            renderMobileDock();
            showToast(tt.noWindows);
            return;
          }
          if (windows.length === 1) {
            focusWindow(windows[0].id);
          } else {
            mobileWinPickerOpen = !mobileWinPickerOpen;
            renderPopovers();
            renderTaskbar();
            renderMobileDock();
          }
        }
      };
    }

    /* -----------------------------------------------------------
       Popovers: Start Menu, Quick Settings, Switcher, Context Menu
       ----------------------------------------------------------- */
    let startQuery = '';

    function getStartCatalog() {
      const items = t().startMenu.items;
      return [
        { id: 'arke', icon: 'arke', ...items.arke },
        { id: 'argus', icon: 'argus', ...items.argus },
        { id: 'terminal', icon: 'terminal', ...items.terminal },
        { id: 'settings', icon: 'settings', ...items.settings },
        { id: 'arch', icon: 'arch', ...items.arch },
        { id: 'paint', icon: 'paint', ...items.paint }
      ];
    }

    function getStartMatches(q) {
      const catalog = getStartCatalog();
      const norm = q.trim().toLowerCase();
      return norm
        ? catalog.filter((item) =>
            item.name.toLowerCase().includes(norm) ||
            item.desc.toLowerCase().includes(norm) ||
            item.keywords.toLowerCase().includes(norm) ||
            item.id.includes(norm)
          )
        : catalog;
    }

    function renderStartResults(pop) {
      const host = pop.querySelector('.rw-start-results-host');
      if (!host) return;
      const sm = t().startMenu;
      const q = startQuery.trim();
      const matches = getStartMatches(startQuery);
      host.innerHTML = `
        <div class="rw-start-section-title">${esc(q ? sm.resultsTitle : sm.pinnedTitle)}</div>
        ${matches.length ? `
          <div class="${q ? 'rw-start-results' : 'rw-start-grid'}">
            ${matches.map((item, idx) => `
              <button type="button" class="rw-start-item ${q && idx === 0 ? 'is-top-hit' : ''}" data-start-launch="${item.id}">
                <span class="rw-start-glyph">${ICONS[item.icon]}</span>
                <span class="rw-start-meta">
                  <b>${esc(item.name)}</b>
                  ${q ? `<small>${esc(item.desc)}</small>` : ''}
                </span>
                ${q ? `<span class="rw-start-open-hint">${esc(sm.launchHint)}</span>` : ''}
              </button>
            `).join('')}
          </div>
        ` : `<div class="rw-start-empty">${esc(sm.noResults)}</div>`}
      `;
      host.querySelectorAll('[data-start-launch]').forEach((btn) => {
        btn.onclick = () => {
          const id = btn.dataset.startLaunch;
          startQuery = '';
          openApp(id, id === 'arch' ? { subtab: 'arch' } : {});
        };
      });
    }

    function renderStartMenu() {
      const pop = root.querySelector('.rw-start-popover');
      pop.hidden = !startOpen;
      if (!startOpen) return;

      const sm = t().startMenu;
      pop.innerHTML = `
        <div class="rw-start-head">
          <input type="search" class="rw-input rw-start-search" value="${esc(startQuery)}" placeholder="${esc(sm.searchPlaceholder)}" />
        </div>
        <div class="rw-start-results-host"></div>
        <div class="rw-start-foot">
          <span>${esc(sm.footerBadge)}</span>
        </div>
      `;

      renderStartResults(pop);

      const searchInp = pop.querySelector('.rw-start-search');
      if (searchInp) {
        searchInp.oninput = (e) => {
          startQuery = e.target.value;
          renderStartResults(pop);
        };
        searchInp.onkeydown = (e) => {
          if (e.key === 'Enter') {
            const matches = getStartMatches(startQuery);
            if (matches.length) {
              e.preventDefault();
              const topId = matches[0].id;
              startQuery = '';
              openApp(topId, topId === 'arch' ? { subtab: 'arch' } : {});
            }
          }
        };
      }
    }

    function renderQuickSettings() {
      const pop = root.querySelector('.rw-quick-popover');
      pop.hidden = !quickOpen;
      if (!quickOpen) return;
      const qs = t().quickSettings;
      const fwOn = state.security.firewallOn;

      pop.innerHTML = `
        <div class="rw-quick-hd">
          <b>${esc(qs.title)}</b>
          <span class="rw-mono rw-muted">${esc(t().langLabel)}</span>
        </div>
        <div class="rw-quick-toggles">
          <button type="button" class="rw-qtile ${state.quick.wifi ? 'is-on' : ''}" data-qs="wifi">
            <span>📶</span><b>${esc(qs.wifi)}</b>
          </button>
          <button type="button" class="rw-qtile ${state.quick.bluetooth ? 'is-on' : ''}" data-qs="bt">
            <span>ᛒ</span><b>${esc(qs.bluetooth)}</b>
          </button>
          <button type="button" class="rw-qtile is-full ${fwOn ? 'is-safe' : 'is-risk'}" data-qs="fw">
            ${ICONS.shield}
            <div>
              <b>${esc(qs.firewall)}</b>
              <small>${esc(fwOn ? qs.firewallOn : qs.firewallOff)}</small>
            </div>
          </button>
        </div>
        <label class="rw-quick-vol">
          <span>🔊 ${esc(qs.volume)} (${state.quick.volume}%)</span>
          <input type="range" min="0" max="100" value="${state.quick.volume}" data-qs-vol />
        </label>
        <button type="button" class="rw-btn-sm is-accent rw-wfull" data-qs="open-settings">${esc(qs.openSettings)}</button>
      `;

      pop.querySelectorAll('[data-qs]').forEach((btn) => {
        btn.onclick = () => {
          const act = btn.dataset.qs;
          if (act === 'wifi') { state.quick.wifi = !state.quick.wifi; renderQuickSettings(); }
          else if (act === 'bt') { state.quick.bluetooth = !state.quick.bluetooth; renderQuickSettings(); }
          else if (act === 'fw') { setFirewall(!state.security.firewallOn); }
          else if (act === 'open-settings') { openApp('settings'); }
        };
      });

      const volInp = pop.querySelector('[data-qs-vol]');
      if (volInp) {
        volInp.oninput = (e) => {
          state.quick.volume = Number(e.target.value);
          const lbl = pop.querySelector('.rw-quick-vol span');
          if (lbl) lbl.textContent = `🔊 ${qs.volume} (${state.quick.volume}%)`;
        };
      }
    }

    function renderSwitcher() {
      const ov = root.querySelector('.rw-switcher-overlay');
      ov.hidden = !switcherOpen;
      if (!switcherOpen) return;
      const sw = t().switcher;
      const sorted = [...windows].sort((a, b) => b.z - a.z);

      ov.innerHTML = `
        <div class="rw-switcher-card">
          <div class="rw-switcher-hd">
            <b>${esc(sw.title)}</b>
            <span>${esc(sw.closeHint)}</span>
          </div>
          ${sorted.length ? `
            <div class="rw-switcher-grid">
              ${sorted.map((win) => `
                <button type="button" class="rw-switcher-item ${activeWinId === win.id && !win.minimized ? 'is-active' : ''}" data-sw-win="${esc(win.id)}">
                  <span class="rw-switcher-glyph">${ICONS[win.appId === 'arch' && state.arch.tab === 'paint' ? 'paint' : win.appId]}</span>
                  <b>${esc(getAppTitle(win))}</b>
                  <small>${esc(win.minimized ? sw.minimized : sw.active)}</small>
                </button>
              `).join('')}
            </div>
          ` : `<p class="rw-muted rw-pad-sm">${esc(sw.empty)}</p>`}
        </div>
      `;

      ov.querySelectorAll('[data-sw-win]').forEach((btn) => {
        btn.onclick = () => focusWindow(btn.dataset.swWin);
      });
    }

    function renderMobileWinPicker() {
      const el = root.querySelector('.rw-mobile-winpicker');
      el.hidden = !mobileWinPickerOpen;
      if (!mobileWinPickerOpen) return;
      const sw = t().switcher;
      el.innerHTML = `
        <div class="rw-switcher-hd"><b>${esc(t().mobileDock.windows)}</b></div>
        <div class="rw-mobile-winlist">
          ${windows.map((w) => `
            <button type="button" class="rw-btn-sm ${activeWinId === w.id && !w.minimized ? 'is-accent' : ''}" data-mp-win="${esc(w.id)}">
              ${esc(getAppTitle(w))} (${esc(w.minimized ? sw.minimized : sw.active)})
            </button>
          `).join('')}
        </div>
      `;
      el.querySelectorAll('[data-mp-win]').forEach((b) => {
        b.onclick = () => focusWindow(b.dataset.mpWin);
      });
    }

    function renderContextMenu() {
      const el = root.querySelector('.rw-context-menu');
      el.hidden = !contextMenu;
      if (!contextMenu) return;
      const ctx = t().desktop.context;
      el.style.left = `${contextMenu.x}px`;
      el.style.top = `${contextMenu.y}px`;
      el.innerHTML = `
        <button type="button" data-ctx="refresh">${esc(ctx.refresh)}</button>
        <button type="button" data-ctx="folder">${esc(ctx.newFolder)}</button>
        <button type="button" data-ctx="term">${esc(ctx.openTerminal)}</button>
        <button type="button" data-ctx="argus">${esc(ctx.openTaskmgr)}</button>
        <button type="button" data-ctx="wallpaper">${esc(ctx.toggleWallpaper)}</button>
        <button type="button" class="is-danger" data-ctx="crash">${esc(ctx.crashShell)}</button>
      `;

      el.onclick = (e) => {
        const btn = e.target.closest('[data-ctx]');
        if (!btn) return;
        const act = btn.dataset.ctx;
        contextMenu = null;
        renderContextMenu();
        if (act === 'refresh') {
          renderDesktopIcons();
        } else if (act === 'folder') {
          const seq = state.arke.nextFolderSeq++;
          const name = `${t().desktop.newFolderName} (${seq})`;
          state.arke.fs.desktop.unshift({
            id: 'desk_dir_' + seq,
            name,
            typeKey: 'folder',
            size: '0 KB',
            meta: 'Desktop Folder',
            icon: 'folder'
          });
          pinDesktopItem({ id: 'pin_desk_' + seq, label: name, kind: 'folder', openApp: 'arke', openPath: 'desktop' });
          const arkeWin = windows.find((w) => w.appId === 'arke');
          const activeArkeTab = state.arke.tabs.find((tb) => tb.id === state.arke.activeTabId);
          if (arkeWin && activeArkeTab && activeArkeTab.path === 'desktop') {
            arkeWin.needsRender = true;
            renderWindows();
          }
        } else if (act === 'term') {
          openApp('terminal');
        } else if (act === 'argus') {
          openApp('argus');
        } else if (act === 'wallpaper') {
          wallpaperMode = wallpaperMode === 'venom' ? 'classic' : 'venom';
          root.querySelector('.rw-desktop-stage').dataset.wallpaper = wallpaperMode;
          showToast(wallpaperMode === 'venom' ? t().desktop.wallpaperVenom : t().desktop.wallpaperClassic);
        } else if (act === 'crash') {
          triggerRecovery();
        }
      };
    }

    function renderPopovers() {
      renderStartMenu();
      renderQuickSettings();
      renderSwitcher();
      renderContextMenu();
      renderMobileWinPicker();
    }

    /* -----------------------------------------------------------
       Locale Switcher (Live, Preserves Open Windows & App State)
       ----------------------------------------------------------- */
    function setLocale(nextLoc) {
      locale = i18n.resolveLocale(nextLoc);
      windows.forEach((w) => { w.needsRender = true; });
      renderBezel();
      renderDesktopIcons();
      renderWindows();
      renderTaskbar();
      renderPopovers();
      renderMobileDock();
    }

    /* -----------------------------------------------------------
       Fullscreen Toggle (Native + CSS Fixed-Viewport Fallback)
       ----------------------------------------------------------- */
    async function toggleFullscreen() {
      const bezel = root.querySelector('.rw-bezel');
      const nativeActive = Boolean(document.fullscreenElement && root.contains(document.fullscreenElement));
      if (nativeActive) {
        try { await document.exitFullscreen(); } catch {}
        cssFullscreen = false;
        renderBezel();
        return;
      }
      if (cssFullscreen) {
        cssFullscreen = false;
        renderBezel();
        return;
      }
      if (bezel && typeof bezel.requestFullscreen === 'function') {
        try {
          await bezel.requestFullscreen();
          renderBezel();
          return;
        } catch {
          // Fall back cleanly to CSS fixed-viewport fullscreen
        }
      }
      cssFullscreen = true;
      renderBezel();
    }

    /* -----------------------------------------------------------
       Stage Events, Bezel Actions & Scoped Keyboard Shortcuts
       ----------------------------------------------------------- */
    root.querySelector('.rw-bezel-bar').onclick = (e) => {
      const launchBtn = e.target.closest('[data-launch]');
      if (launchBtn) {
        openApp(launchBtn.dataset.launch, launchBtn.dataset.launch === 'arch' ? { subtab: 'arch' } : {});
        return;
      }
      const bezelBtn = e.target.closest('[data-bezel]');
      if (!bezelBtn) return;
      const act = bezelBtn.dataset.bezel;
      if (act === 'win') {
        startOpen = !startOpen;
        quickOpen = false;
        switcherOpen = false;
        renderPopovers();
        renderTaskbar();
        renderMobileDock();
      } else if (act === 'alttab') {
        switcherOpen = !switcherOpen;
        startOpen = false;
        quickOpen = false;
        renderPopovers();
        renderTaskbar();
        renderMobileDock();
      } else if (act === 'crash') {
        triggerRecovery();
      } else if (act === 'fullscreen') {
        toggleFullscreen();
      }
    };

    const stageEl = root.querySelector('.rw-desktop-stage');
    stageEl.onpointerdown = (e) => {
      if (!e.target.closest('.rw-start-popover') && !e.target.closest('.rw-tb-start') && !e.target.closest('.rw-tb-search')) {
        if (startOpen) { startOpen = false; renderStartMenu(); renderTaskbar(); renderMobileDock(); }
      }
      if (!e.target.closest('.rw-quick-popover') && !e.target.closest('[data-tb="quick"]')) {
        if (quickOpen) { quickOpen = false; renderQuickSettings(); renderTaskbar(); renderMobileDock(); }
      }
      if (!e.target.closest('.rw-switcher-card')) {
        if (switcherOpen) { switcherOpen = false; renderSwitcher(); }
      }
      if (!e.target.closest('.rw-context-menu')) {
        if (contextMenu) { contextMenu = null; renderContextMenu(); }
      }
      if (!e.target.closest('.rw-mobile-winpicker') && !e.target.closest('[data-dock="windows"]')) {
        if (mobileWinPickerOpen) { mobileWinPickerOpen = false; renderMobileWinPicker(); }
      }
      if (e.target === stageEl || e.target.classList.contains('rw-wallpaper-canvas') || e.target.classList.contains('rw-desktop-icons')) {
        selectedDesktopId = null;
        root.querySelectorAll('.rw-desk-icon').forEach((b) => b.classList.remove('is-selected'));
      }
    };

    stageEl.oncontextmenu = (e) => {
      if (e.target.closest('.rw-win') || e.target.closest('.rw-start-popover') || e.target.closest('.rw-quick-popover')) return;
      e.preventDefault();
      const rect = stageEl.getBoundingClientRect();
      const x = Math.min(Math.max(8, e.clientX - rect.left), Math.max(8, rect.width - 210));
      const y = Math.min(Math.max(8, e.clientY - rect.top), Math.max(8, rect.height - 230));
      contextMenu = { x, y };
      renderContextMenu();
    };

    // Keep keyboard focus inside #desktop-os after clicks or inner app re-renders
    root.addEventListener('click', () => {
      if (!root.contains(document.activeElement)) {
        root.focus({ preventScroll: true });
      }
    });

    // Focus-scoped keyboard shortcuts on #desktop-os / rw-os-root (never hijacks global page scroll)
    const onRootKeydown = (e) => {
      const hasFocus = root.contains(document.activeElement) || document.activeElement === root || cssFullscreen;
      if (!hasFocus) return;

      if ((e.ctrlKey && e.code === 'Space') || (e.altKey && (e.code === 'KeyS' || e.key.toLowerCase() === 's'))) {
        e.preventDefault();
        startOpen = !startOpen;
        quickOpen = false;
        switcherOpen = false;
        renderPopovers();
        renderTaskbar();
        renderMobileDock();
        if (startOpen) {
          const inp = root.querySelector('.rw-start-search');
          if (inp) setTimeout(() => inp.focus(), 10);
        }
        return;
      }

      if (e.altKey && (e.code === 'KeyQ' || e.key.toLowerCase() === 'q')) {
        e.preventDefault();
        switcherOpen = !switcherOpen;
        startOpen = false;
        quickOpen = false;
        renderPopovers();
        renderTaskbar();
        renderMobileDock();
        return;
      }

      if (e.key === 'Escape') {
        if (switcherOpen || startOpen || quickOpen || contextMenu || mobileWinPickerOpen) {
          e.preventDefault();
          e.stopPropagation();
          switcherOpen = false;
          startOpen = false;
          quickOpen = false;
          contextMenu = null;
          mobileWinPickerOpen = false;
          renderPopovers();
          renderTaskbar();
          renderMobileDock();
        } else if (cssFullscreen) {
          e.preventDefault();
          e.stopPropagation();
          cssFullscreen = false;
          renderBezel();
        }
      }
    };
    root.addEventListener('keydown', onRootKeydown);

    const onDocEscapeForCssFs = (e) => {
      if (e.defaultPrevented) return;
      if (e.key === 'Escape' && cssFullscreen) {
        cssFullscreen = false;
        renderBezel();
      }
    };
    document.addEventListener('keydown', onDocEscapeForCssFs);

    const onFsChange = () => renderBezel();
    document.addEventListener('fullscreenchange', onFsChange);

    /* -----------------------------------------------------------
       Subtle Obsidian Symbiote Wallpaper Canvas + Argus/Clock Loops
       ----------------------------------------------------------- */
    const wpCanvas = root.querySelector('.rw-wallpaper-canvas');
    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    let wpTime = 0;

    function drawWallpaper() {
      if (!wpCanvas || !wpCanvas.isConnected) return;
      const w = Math.max(320, wpCanvas.clientWidth || 800);
      const h = Math.max(200, wpCanvas.clientHeight || 500);
      if (wpCanvas.width !== w || wpCanvas.height !== h) {
        wpCanvas.width = w;
        wpCanvas.height = h;
      }
      const ctx = wpCanvas.getContext('2d');
      if (!ctx) return;

      ctx.clearRect(0, 0, w, h);
      const isVenom = wallpaperMode === 'venom';

      // Deep abyssal liquid gradients
      const g1 = ctx.createRadialGradient(
        w * (0.68 + Math.sin(wpTime * 0.4) * 0.06),
        h * (0.42 + Math.cos(wpTime * 0.35) * 0.06),
        w * 0.04,
        w * 0.65,
        h * 0.45,
        w * 0.65
      );
      if (isVenom) {
        g1.addColorStop(0, 'rgba(175, 199, 239, 0.16)');
        g1.addColorStop(0.45, 'rgba(26, 36, 54, 0.35)');
        g1.addColorStop(1, 'rgba(5, 6, 8, 0.0)');
      } else {
        g1.addColorStop(0, 'rgba(110, 165, 235, 0.18)');
        g1.addColorStop(0.5, 'rgba(20, 34, 52, 0.28)');
        g1.addColorStop(1, 'rgba(7, 9, 13, 0.0)');
      }
      ctx.fillStyle = g1;
      ctx.fillRect(0, 0, w, h);

      // Subtle Rust-ember hairline fold
      const g2 = ctx.createRadialGradient(
        w * (0.28 + Math.cos(wpTime * 0.3) * 0.04),
        h * (0.76 + Math.sin(wpTime * 0.25) * 0.04),
        10,
        w * 0.3,
        h * 0.75,
        w * 0.45
      );
      g2.addColorStop(0, isVenom ? 'rgba(255, 90, 31, 0.12)' : 'rgba(175, 199, 239, 0.1)');
      g2.addColorStop(1, 'rgba(0, 0, 0, 0)');
      ctx.fillStyle = g2;
      ctx.fillRect(0, 0, w, h);
    }

    function stepWallpaper() {
      if (!root.isConnected) return;
      if (!document.hidden && !reducedMotion) {
        wpTime += 0.016;
        drawWallpaper();
      }
      wallpaperRaf = requestAnimationFrame(stepWallpaper);
    }

    drawWallpaper();
    if (!reducedMotion) {
      wallpaperRaf = requestAnimationFrame(stepWallpaper);
    }

    argusTimer = setInterval(() => {
      if (document.hidden) return;
      const argusWin = windows.find((w) => w.appId === 'argus' && !w.minimized);
      if (argusWin) {
        const body = root.querySelector(`.rw-win[data-win-id="${argusWin.id}"] .rw-win-body`);
        if (body) appsMod.tickArgus(body, appApi);
      }
    }, 850);

    clockTimer = setInterval(() => {
      const clk = root.querySelector('.rw-tray-clock b');
      if (clk) {
        clk.textContent = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
      }
    }, 15000);

    // Initial render + pre-open Arke Files on desktop so the showcase feels immediately alive
    renderBezel();
    renderDesktopIcons();
    renderTaskbar();
    renderMobileDock();
    if (!isMobileWidth(root)) {
      openApp('arke', { path: 'windows' });
    }

    function destroy() {
      clearTimeout(recoveryTimer);
      clearTimeout(toastTimer);
      clearInterval(argusTimer);
      clearInterval(clockTimer);
      cancelAnimationFrame(wallpaperRaf);
      root.removeEventListener('keydown', onRootKeydown);
      document.removeEventListener('keydown', onDocEscapeForCssFs);
      document.removeEventListener('fullscreenchange', onFsChange);
      hostContainer.innerHTML = '';
    }

    return {
      setLocale,
      openApp,
      triggerRecovery,
      setFirewall,
      destroy
    };
  }

  let activeInstance = null;

  window.RustWinOS = {
    mount(container, locale) {
      const target = typeof container === 'string' ? document.querySelector(container) : container;
      if (!target) return null;
      if (activeInstance) {
        try { activeInstance.destroy(); } catch {}
      }
      activeInstance = createOSInstance(target, locale);
      return activeInstance;
    }
  };
})();
