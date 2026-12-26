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
    footage: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="m10 9 5 3-5 3V9Z"/></svg>',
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
    let recoveryRaf = 0;
    let argusTimer = null;
    let clockTimer = null;
    let toastTimer = null;
    let wallpaperRaf = 0;
    let venomUnsub = null;
    let stageObserver = null;
    let isStageVisible = true;

    // Pinned desktop icons (base 8 + user pinned items from Arke)
    const baseDesktopIcons = [
      { id: 'thispc', appId: 'arke', openPath: 'thispc', icon: 'thispc', labelKey: 'thispc' },
      { id: 'arke', appId: 'arke', openPath: 'windows', icon: 'arke', labelKey: 'arke' },
      { id: 'argus', appId: 'argus', icon: 'argus', labelKey: 'argus' },
      { id: 'terminal', appId: 'terminal', icon: 'terminal', labelKey: 'terminal' },
      { id: 'settings', appId: 'settings', icon: 'settings', labelKey: 'settings' },
      { id: 'arch', appId: 'arch', icon: 'arch', labelKey: 'arch' },
      { id: 'footage', appId: 'footage', icon: 'footage', labelKey: 'footage' },
      { id: 'recycle', appId: 'arke', openPath: 'recycle', icon: 'recycle', labelKey: 'recycle' }
    ];
    const pinnedDesktopItems = [];

    // Open windows registry
    const windows = [];
    let activeWinId = null;

    // Default staggered bounds cleanly separated from the left icon column (Column 1 <= 136px)
    const DEFAULT_GEOM = {
      arke: { x: 146, y: 20, w: 780, h: 430 },
      argus: { x: 196, y: 42, w: 740, h: 420 },
      terminal: { x: 224, y: 64, w: 700, h: 400 },
      settings: { x: 172, y: 32, w: 760, h: 440 },
      arch: { x: 208, y: 44, w: 740, h: 440 },
      footage: { x: 164, y: 28, w: 780, h: 445 }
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
          <div class="rw-recovery-copy">
            <div class="rw-recovery-top">
              <b>${esc(r.title)}</b>
              <span class="rw-recovery-ms rw-mono" data-role="recovery-ms">0 ms / 1000 ms</span>
            </div>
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

      const shatterCanvas = root.querySelector('.rw-shatter-canvas');
      const startTs = performance.now();
      const shards = !reducedMotion ? createShatterShards(shatterCanvas) : [];

      cancelAnimationFrame(recoveryRaf);
      const stepRecoveryFx = (now) => {
        const elapsed = Math.min(1000, Math.max(0, Math.round(now - startTs)));
        const msEl = recoveryBanner?.querySelector('[data-role="recovery-ms"]');
        if (msEl) msEl.textContent = `${elapsed} ms / 1000 ms`;
        if (!reducedMotion && shatterCanvas && shards.length) {
          drawShatterFrame(shatterCanvas, shards, elapsed / 1000);
        }
        if (shellStatus === 'recovering' && elapsed < 1000) {
          recoveryRaf = requestAnimationFrame(stepRecoveryFx);
        }
      };
      recoveryRaf = requestAnimationFrame(stepRecoveryFx);

      clearTimeout(recoveryTimer);
      recoveryTimer = setTimeout(() => {
        cancelAnimationFrame(recoveryRaf);
        if (shatterCanvas) {
          const sctx = shatterCanvas.getContext('2d');
          if (sctx) sctx.clearRect(0, 0, shatterCanvas.width, shatterCanvas.height);
        }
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
      getShellStatus: () => shellStatus,
      onMaterialChange: () => {
        wpDrawDirty = true;
        drawWallpaper();
      }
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
        const base = DEFAULT_GEOM[appId] || { x: 164, y: 36, w: 720, h: 420 };
        const w = Math.min(base.w, Math.max(360, stageW - base.x - 16));
        const h = Math.min(base.h, Math.max(260, stageH - 28));
        const x = Math.min(base.x, Math.max(140, stageW - w - 12));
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
            <span class="rw-sim-badge" data-role="bezel-sim"></span>
          </div>
          <div class="rw-bezel-actions">
            <button type="button" class="rw-bezel-btn is-ember" data-bezel="crash"></button>
            <button type="button" class="rw-bezel-btn is-primary" data-bezel="fullscreen"></button>
          </div>
        </div>

        <div class="rw-os-viewport">
          <div class="rw-desktop-stage" data-wallpaper="venom">
            <canvas class="rw-wallpaper-canvas" aria-hidden="true"></canvas>
            <div class="rw-desktop-icons" role="list"></div>
            <div class="rw-windows-layer"></div>
            <canvas class="rw-shatter-canvas" aria-hidden="true"></canvas>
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
      root.querySelector('[data-role="bezel-sim"]').textContent = tt.simBadge;
      root.querySelector('[data-bezel="crash"]').textContent = tt.crashTest;
      root.querySelector('[data-bezel="fullscreen"]').textContent = isFs ? tt.exitFullscreen : tt.fullscreen;
      root.querySelector('.rw-bezel-status').textContent = shellStatus === 'recovering' ? tt.statusRecovering : tt.statusRunning;
      root.querySelector('.rw-bezel-hint').textContent = tt.shortcutHint;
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
          if (stage) {
            const sr = stage.getBoundingClientRect();
            pushWake((ev.clientX - sr.left) / Math.max(1, sr.width), (ev.clientY - sr.top) / Math.max(1, sr.height), 0.72);
          }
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
      const pinnedIds = ['arke', 'argus', 'terminal', 'settings', 'arch', 'footage'];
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
            const shortLabel = appId === 'footage'
              ? (locale === 'zh-CN' ? '实录' : locale === 'ko' ? '녹화' : 'Footage')
              : label.split(' ')[0];
            return `
              <button type="button" class="rw-tb-app ${isOpen ? 'is-open' : ''} ${isActive ? 'is-active' : ''}" data-tb-app="${appId}" title="${esc(label)}">
                ${ICONS[appId === 'arch' && state.arch.tab === 'paint' ? 'paint' : appId]}
                <span class="rw-tb-app-txt">${esc(shortLabel)}</span>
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
        { id: 'footage', icon: 'footage', ...items.footage },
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
      const bezelBtn = e.target.closest('[data-bezel]');
      if (!bezelBtn) return;
      const act = bezelBtn.dataset.bezel;
      if (act === 'crash') {
        triggerRecovery();
      } else if (act === 'fullscreen') {
        toggleFullscreen();
      }
    };

    const stageEl = root.querySelector('.rw-desktop-stage');
    stageEl.onpointermove = (e) => {
      const sr = stageEl.getBoundingClientRect();
      if (!sr.width || !sr.height) return;
      const nx = (e.clientX - sr.left) / sr.width;
      const ny = (e.clientY - sr.top) / sr.height;
      updatePointerWake(nx, ny);

      // Cursor-tracking 1px metallic rim highlight on active window
      const activeEl = root.querySelector('.rw-win.is-active');
      if (activeEl) {
        const wr = activeEl.getBoundingClientRect();
        if (wr.width && wr.height) {
          const rx = ((e.clientX - wr.left) / wr.width) * 100;
          const ry = ((e.clientY - wr.top) / wr.height) * 100;
          activeEl.style.setProperty('--mx', `${rx.toFixed(1)}%`);
          activeEl.style.setProperty('--my', `${ry.toFixed(1)}%`);
        }
      }
    };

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
       Reactive Non-Newtonian Liquid-Metal Wallpaper + Shatter FX
       ----------------------------------------------------------- */
    const wpCanvas = root.querySelector('.rw-wallpaper-canvas');
    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    const WP_W = 480;
    const WP_H = 270;
    let wpTime = 0;
    let lastWpFrameTs = 0;
    let wpDrawDirty = true;
    let lastPtrX = 0.62;
    let lastPtrY = 0.44;
    let ptrVel = 0;
    const wakes = [];

    function pushWake(nx, ny, strength) {
      if (reducedMotion) return;
      wakes.push({ x: nx, y: ny, r: 0.02, alpha: Math.min(1, strength), speed: 0.28 + strength * 0.22 });
      if (wakes.length > 8) wakes.shift();
      wpDrawDirty = true;
    }

    function updatePointerWake(nx, ny) {
      const dx = nx - lastPtrX;
      const dy = ny - lastPtrY;
      const dist = Math.hypot(dx, dy);
      lastPtrX = nx;
      lastPtrY = ny;
      ptrVel = Math.min(1.5, ptrVel * 0.6 + dist * 14);
      if (dist > 0.028) {
        pushWake(nx, ny, Math.min(0.65, dist * 9));
      }
    }

    function paletteForPreset(preset) {
      if (preset === 'liquid-titanium') {
        return { bg0: '#04060a', bg1: '#0c121d', metal: [220, 232, 250], rim: [175, 199, 239], ember: [255, 118, 64] };
      }
      if (preset === 'palladium-ember') {
        return { bg0: '#060507', bg1: '#141118', metal: [212, 206, 200], rim: [188, 174, 165], ember: [255, 92, 32] };
      }
      if (preset === 'iridium-obsidian') {
        return { bg0: '#030408', bg1: '#0a0f1c', metal: [164, 192, 235], rim: [128, 158, 212], ember: [245, 98, 42] };
      }
      return { bg0: '#040507', bg1: '#0b0f18', metal: [196, 214, 240], rim: [148, 174, 214], ember: [255, 90, 31] };
    }

    function drawWallpaper() {
      if (!wpCanvas || !wpCanvas.isConnected) return;
      if (wpCanvas.width !== WP_W || wpCanvas.height !== WP_H) {
        wpCanvas.width = WP_W;
        wpCanvas.height = WP_H;
      }
      const ctx = wpCanvas.getContext('2d');
      if (!ctx) return;

      const mat = state.material;
      const phys = mat.physics;
      const pal = paletteForPreset(wallpaperMode === 'classic' ? 'iridium-obsidian' : mat.preset);
      const isClassic = wallpaperMode === 'classic';
      const visc = phys.viscosity ?? 0.56;
      const shear = phys.shearThreshold ?? 0.36;
      const tension = phys.tension ?? 0.64;
      const ember = isClassic ? 0.08 : (phys.emberGlow ?? 0.52);

      // Deep obsidian base
      const bg = ctx.createLinearGradient(0, 0, WP_W, WP_H);
      bg.addColorStop(0, pal.bg0);
      bg.addColorStop(0.52, pal.bg1);
      bg.addColorStop(1, '#030406');
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, WP_W, WP_H);

      const flowSpeed = 1.25 - visc * 0.72;
      const t = wpTime * flowSpeed;
      const [mr, mg, mb] = pal.metal;
      const [rr, rg, rb] = pal.rim;
      const [er, eg, eb] = pal.ember;

      // Primary meniscus-draped liquid metal glow
      const cx = WP_W * (0.64 + (lastPtrX - 0.5) * 0.08 + Math.sin(t * 0.55) * 0.05);
      const cy = WP_H * (0.42 + (lastPtrY - 0.5) * 0.08 + Math.cos(t * 0.45) * 0.05);
      const rad = WP_W * (0.38 + (1.0 - tension) * 0.14);
      const g1 = ctx.createRadialGradient(cx, cy, WP_W * 0.03, cx, cy, rad);
      g1.addColorStop(0, `rgba(${mr}, ${mg}, ${mb}, ${(0.16 + ptrVel * 0.06).toFixed(3)})`);
      g1.addColorStop(0.45, `rgba(${rr}, ${rg}, ${rb}, 0.10)`);
      g1.addColorStop(1, 'rgba(0, 0, 0, 0)');
      ctx.fillStyle = g1;
      ctx.fillRect(0, 0, WP_W, WP_H);

      // Razor metallic shear ribbons
      const ribbonCount = 5;
      const ridgeAmp = 14 + (1.0 - shear) * 18 + ptrVel * 12;
      for (let i = 0; i < ribbonCount; i++) {
        const frac = i / (ribbonCount - 1);
        const yBase = WP_H * (0.24 + frac * 0.56);
        const phase = t * (0.65 + i * 0.14) + i * 1.15;
        ctx.beginPath();
        ctx.moveTo(-20, yBase);
        for (let sx = 0; sx <= WP_W + 24; sx += 32) {
          const nx = sx / WP_W;
          const wave = Math.sin(nx * (4.2 + tension * 2.5) + phase) * ridgeAmp * (0.6 + 0.4 * Math.cos(nx * 3.0 - t * 0.4));
          const ptrPull = Math.exp(-Math.pow(nx - lastPtrX, 2) * 12) * (lastPtrY * WP_H - yBase) * (0.18 + (1 - visc) * 0.14);
          ctx.lineTo(sx, yBase + wave + ptrPull);
        }
        ctx.strokeStyle = i % 2 === 0
          ? `rgba(${mr}, ${mg}, ${mb}, ${(0.11 + tension * 0.08).toFixed(3)})`
          : `rgba(${rr}, ${rg}, ${rb}, 0.075)`;
        ctx.lineWidth = 1.1 + tension * 1.2;
        ctx.stroke();
      }

      // Subtle Rust-ember crevice highlight
      if (ember > 0.03) {
        const ex = WP_W * (0.28 + Math.cos(t * 0.35) * 0.05);
        const ey = WP_H * (0.74 + Math.sin(t * 0.3) * 0.04);
        const g2 = ctx.createRadialGradient(ex, ey, 4, ex, ey, WP_W * 0.38);
        g2.addColorStop(0, `rgba(${er}, ${eg}, ${eb}, ${(ember * 0.22).toFixed(3)})`);
        g2.addColorStop(1, 'rgba(0, 0, 0, 0)');
        ctx.fillStyle = g2;
        ctx.fillRect(0, 0, WP_W, WP_H);
      }

      // Non-Newtonian wake ripples from pointer velocity & window drags
      for (let i = wakes.length - 1; i >= 0; i--) {
        const w = wakes[i];
        if (w.alpha <= 0.015) {
          wakes.splice(i, 1);
          continue;
        }
        ctx.beginPath();
        ctx.ellipse(w.x * WP_W, w.y * WP_H, w.r * WP_W, w.r * WP_W * 0.72, 0, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(${mr}, ${mg}, ${mb}, ${(w.alpha * 0.26).toFixed(3)})`;
        ctx.lineWidth = 1.25;
        ctx.stroke();
      }
      wpDrawDirty = false;
    }

    function createShatterShards(canvas) {
      if (!canvas) return [];
      const w = Math.max(320, Math.min(960, canvas.clientWidth || 800));
      const h = Math.max(200, Math.min(540, canvas.clientHeight || 480));
      canvas.width = w;
      canvas.height = h;
      const list = [];
      const count = 42;
      for (let i = 0; i < count; i++) {
        const sx = ((i + 0.5) / count) * w + (Math.random() - 0.5) * 28;
        const sy = h - 18 - Math.random() * 52;
        const angle = -Math.PI * (0.18 + Math.random() * 0.64);
        const speed = 110 + Math.random() * 210;
        list.push({
          ox: sx,
          oy: sy,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * speed,
          size: 5 + Math.random() * 11,
          rot: Math.random() * Math.PI * 2,
          vrot: (Math.random() - 0.5) * 8,
          isEmber: i % 5 === 0
        });
      }
      return list;
    }

    function drawShatterFrame(canvas, shards, p) {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      // Phase 1 (0..0.42): shatter burst; Phase 2 (0.42..1): non-Newtonian re-coalesce back to shell edge
      const burst = p < 0.42 ? p / 0.42 : 1 - (p - 0.42) / 0.58;
      const ease = Math.sin(Math.min(1, Math.max(0, burst)) * Math.PI * 0.5);
      const alpha = p < 0.85 ? 1 : (1 - p) / 0.15;

      // Coalescing metallic meniscus band at shell taskbar edge
      const bandGrad = ctx.createLinearGradient(0, h - 56, 0, h);
      bandGrad.addColorStop(0, 'rgba(175, 199, 239, 0)');
      bandGrad.addColorStop(0.65, `rgba(175, 199, 239, ${(0.18 * alpha).toFixed(3)})`);
      bandGrad.addColorStop(1, `rgba(255, 90, 31, ${(0.28 * alpha).toFixed(3)})`);
      ctx.fillStyle = bandGrad;
      ctx.fillRect(0, h - 56, w, 56);

      for (const s of shards) {
        const x = s.ox + s.vx * ease * 0.65;
        const y = s.oy + s.vy * ease * 0.65 + (p > 0.42 ? Math.pow((p - 0.42) / 0.58, 2) * 26 : 0);
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(s.rot + s.vrot * p);
        ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
        ctx.beginPath();
        ctx.moveTo(-s.size * 0.6, 0);
        ctx.lineTo(0, -s.size * 0.42);
        ctx.lineTo(s.size * 0.65, 0);
        ctx.lineTo(0, s.size * 0.35);
        ctx.closePath();
        ctx.fillStyle = s.isEmber ? '#ff5a1f' : '#c6d6f0';
        ctx.fill();
        ctx.strokeStyle = s.isEmber ? '#ffb088' : '#ffffff';
        ctx.lineWidth = 0.8;
        ctx.stroke();
        ctx.restore();
      }
    }

    function stepWallpaper(now) {
      if (!root.isConnected) return;
      wallpaperRaf = requestAnimationFrame(stepWallpaper);
      if (document.hidden || !isStageVisible || reducedMotion) return;
      if (now - lastWpFrameTs < 33.3) return; // Cap at 30 fps
      const dt = lastWpFrameTs ? Math.min(0.08, (now - lastWpFrameTs) / 1000) : 0.033;
      lastWpFrameTs = now;
      wpTime += dt;
      ptrVel *= 0.88;
      for (let i = 0; i < wakes.length; i++) {
        wakes[i].r += wakes[i].speed * dt;
        wakes[i].alpha *= 0.91;
      }
      drawWallpaper();
    }

    // Sync optionally with VenomEngine if available (external Material Lab or hero calls)
    if (typeof window.VenomEngine?.subscribe === 'function') {
      venomUnsub = window.VenomEngine.subscribe((eng) => {
        if (!eng) return;
        if (eng.preset) state.material.preset = eng.preset;
        if (eng.physics) {
          state.material.physics = {
            viscosity: eng.physics.viscosity ?? state.material.physics.viscosity,
            shearThreshold: eng.physics.shearThreshold ?? state.material.physics.shearThreshold,
            tension: eng.physics.tension ?? state.material.physics.tension,
            emberGlow: eng.physics.emberGlow ?? state.material.physics.emberGlow
          };
        }
        wpDrawDirty = true;
        drawWallpaper();
      });
    }

    if ('IntersectionObserver' in window) {
      const targetObs = root.closest('#desktop-os') || root;
      stageObserver = new IntersectionObserver((entries) => {
        isStageVisible = entries.some((en) => en.isIntersecting);
      }, { threshold: 0.05 });
      stageObserver.observe(targetObs);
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
      cancelAnimationFrame(recoveryRaf);
      if (typeof venomUnsub === 'function') {
        try { venomUnsub(); } catch {}
        venomUnsub = null;
      }
      if (stageObserver) {
        try { stageObserver.disconnect(); } catch {}
        stageObserver = null;
      }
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
