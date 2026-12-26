// Shared controls for the three static pages.
(() => {
  'use strict';
  const $ = s => document.querySelector(s);
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  window.PAGE = { $, still };

  const announce = document.createElement('div');
  announce.className = 'sr';
  announce.setAttribute('role', 'status');
  document.body.append(announce);

  for (const b of document.querySelectorAll('[data-copy]')) {
    const title = b.textContent;
    let timer;
    b.addEventListener('click', async () => {
      clearTimeout(timer);
      const target = document.getElementById(b.dataset.copy);
      if (!target) return;
      let ok = true;
      try {
        await navigator.clipboard.writeText(target.textContent.trim());
      } catch {
        const range = document.createRange();
        range.selectNodeContents(target);
        const s = getSelection();
        s.removeAllRanges();
        s.addRange(range);
        ok = document.execCommand('copy');
      }
      if (ok) {
        announce.textContent = b.textContent = b.dataset.done;
        timer = setTimeout(() => { b.textContent = title; }, 2200);
      }
    });
  }

  const menu = $('.tools details');
  if (menu) {
    document.addEventListener('click', e => {
      if (!menu.contains(e.target)) menu.open = false;
    });
    document.addEventListener('keydown', e => {
      if (e.key === 'Escape' && menu.open) {
        menu.open = false;
        menu.querySelector('summary')?.focus();
      }
    });
  }

  // Mount interactive RustWindows11 Web OS if available
  const osMount = $('#os-mount');
  if (osMount && window.RustWinOS?.mount) {
    window.RustWinOS.mount(osMount, osMount.dataset.locale || document.documentElement.lang);
  }

  const pause = $('.pause');
  const loops = new Set();
  let paused = still.matches;

  function sync() {
    if (pause) {
      pause.hidden = still.matches;
      pause.classList.toggle('paused', paused);
      pause.setAttribute('aria-label', paused ? pause.dataset.play : pause.dataset.pause);
    }
    document.dispatchEvent(new CustomEvent('metal-pause', { detail: paused }));
    for (const v of loops) setVideo(v);
    for (const img of document.querySelectorAll('#better img.shot-fallback')) {
      const next = paused ? img.dataset.stillSrc : img.dataset.animSrc;
      if (next && img.getAttribute('src') !== next) img.src = next;
    }
  }

  function setVideo(v) {
    if (paused || !loops.has(v) || document.hidden) return v.pause();
    if (!v.getAttribute('src')) {
      const srcEl = v.querySelector('source');
      if (srcEl && !srcEl.getAttribute('src') && srcEl.dataset.src) {
        srcEl.src = srcEl.dataset.src;
        v.load();
      }
    }
    v.play().catch(() => {});
  }

  function attachVideoFallback(v) {
    const fallbackUrl = v.dataset.fallback;
    if (!fallbackUrl) return;
    const swapToFallback = () => {
      if (!v.isConnected || v.dataset.failed) return;
      v.dataset.failed = '1';
      loops.delete(v);
      const img = document.createElement('img');
      img.className = 'shot-fallback';
      img.dataset.animSrc = fallbackUrl;
      img.dataset.stillSrc = v.poster || fallbackUrl;
      img.src = paused ? img.dataset.stillSrc : img.dataset.animSrc;
      img.alt = v.getAttribute('aria-label') || '';
      img.width = Number(v.getAttribute('width')) || 1280;
      img.height = Number(v.getAttribute('height')) || 720;
      img.loading = 'lazy';
      v.replaceWith(img);
    };
    v.addEventListener('error', swapToFallback);
    const srcEl = v.querySelector('source');
    if (srcEl) srcEl.addEventListener('error', swapToFallback);
  }

  const observer = new IntersectionObserver(entries => {
    for (const { target, isIntersecting } of entries) {
      if (isIntersecting) loops.add(target);
      else loops.delete(target);
      setVideo(target);
    }
  }, { threshold: 0.22 });

  for (const video of document.querySelectorAll('[data-loop]')) {
    if (paused) video.pause();
    attachVideoFallback(video);
    observer.observe(video);
  }

  const film = $('.film');
  if (film) {
    film.addEventListener('toggle', e => {
      if (!e.target.open) e.target.querySelector('video')?.pause();
    });
  }

  if (pause) pause.addEventListener('click', () => { paused = !paused; sync(); });
  still.addEventListener('change', () => { paused = still.matches; sync(); });
  document.addEventListener('visibilitychange', () => {
    for (const v of loops) setVideo(v);
  });
  sync();
})();
