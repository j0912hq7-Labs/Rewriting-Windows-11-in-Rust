/* page.js: small things every page here does. Copy buttons, headings that condense out of a blob, buttons that lean toward the mouse. The same file in both sites. */
(() => {
'use strict';
const $ = (q, r = document) => r.querySelector(q), $$ = (q, r = document) => [...r.querySelectorAll(q)], root = document.documentElement;
root.classList.add('js');
const still = matchMedia('(prefers-reduced-motion:reduce)'), fine = matchMedia('(hover:hover) and (pointer:fine)');

/* ---- page: copy button, headings that condense out of a blob, buttons that lean */
const told = document.createElement('div'); told.className = 'sr'; told.setAttribute('role', 'status'); document.body.append(told);
$$('[data-copy]').forEach((b) => { const label = b.textContent; let t; b.addEventListener('click', async () => {
  clearTimeout(t); const src = document.getElementById(b.dataset.copy); let ok = true; try { await navigator.clipboard.writeText(src.textContent.trim()); } catch { const r = document.createRange(); r.selectNodeContents(src); const s = getSelection(); s.removeAllRanges(); s.addRange(r); ok = document.execCommand('copy'); }
  if (ok) { b.textContent = told.textContent = b.dataset.done; t = setTimeout(() => { b.textContent = label; told.textContent = ''; }, 2200); } }); });
const NS = 'http://www.w3.org/2000/svg', defs = document.createElementNS(NS, 'svg'); defs.setAttribute('width', 0); defs.setAttribute('height', 0); defs.setAttribute('aria-hidden', 'true'); defs.style.position = 'absolute'; document.body.append(defs); let fid = 0;
const melt = (h) => {
  const f = document.createElementNS(NS, 'filter'), b = document.createElementNS(NS, 'feGaussianBlur'), m = document.createElementNS(NS, 'feColorMatrix'); f.id = 'melt' + fid++; for (const [k, v] of [['x', '-10%'], ['width', '120%'], ['y', '-30%'], ['height', '160%'], ['color-interpolation-filters', 'sRGB']]) f.setAttribute(k, v); m.setAttribute('type', 'matrix'); f.append(b, m); defs.append(f); h.style.filter = `url(#${f.id})`;
  const big = parseFloat(getComputedStyle(h).fontSize) * .17, t0 = performance.now(), done = () => { h.style.filter = ''; f.remove(); };
  const step = (t) => { const p = Math.min(1, Math.max(0, (t - t0) / 1200)), e = 1 - (1 - p) ** 3, k = 1 + 17 * (1 - e) ** .5; b.setAttribute('stdDeviation', Math.max(.01, big * (1 - e)).toFixed(2)); m.setAttribute('values', `1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 0 0 0 ${k.toFixed(2)} ${(-(k - 1) * .42).toFixed(3)}`); if (p < 1) requestAnimationFrame(step); else done(); };
  setTimeout(done, 1700); requestAnimationFrame(step);                    // a slow tab must never leave a heading blurred
};
const arrive = (e) => { if (e.classList.contains('in')) return; e.classList.add('in'); if (!still.matches) $$('h1,h2', e).forEach(melt); };
if (fine.matches && !still.matches) $$('.btn').forEach((b) => { b.addEventListener('pointermove', (e) => { const r = b.getBoundingClientRect(); b.style.transform = `translate(${(e.clientX - r.left - r.width / 2) * .16}px,${(e.clientY - r.top - r.height / 2) * .28}px)`; }); b.addEventListener('pointerleave', () => { b.style.transform = ''; }); });
window.PAGE = {$, $$, root, still, fine, arrive};
})();
