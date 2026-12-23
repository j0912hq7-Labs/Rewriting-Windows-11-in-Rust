/* win.js: the drop that becomes the desktop's frame, and the desktop taken apart.
   One number, how far the page is scrolled, decides every picture here, so scrolling back plays it backwards.
   The panes are real screenshots moved in 3D by the page; the metal around the top one is drawn by metal.js with the same projection. */
(() => {
'use strict';
const {$, $$, root, still, arrive} = PAGE, C = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const pause = $('.nav button'), links = $$('.nav .far'), film = $('video[data-film]'), loops = $$('video[data-loop]');
const top_ = $('.top'), how = $('#how'), end = $('#contact'), join = $('.join'), topSay = $('.top .say'), caps = $$('.how .cp'), upper = $('.deck.hi'), under = $('.deck.lo'), desk = $('.desk'), slabs = $$('.slab').reverse(), kbd = $('.winkey');
const PIECE = {menu: [19, 221, 1132, 1314], files: [495, 42, 2234, 1246], tasks: [319, 135, 2401, 1289]}, bits = Object.keys(PIECE).map((k) => ({k, e: $('.bit.' + k), r: PIECE[k]}));
const press = (on) => { pause.setAttribute('aria-label', on ? pause.dataset.play : pause.dataset.pause); root.classList.toggle('paused', on); document.dispatchEvent(new CustomEvent('metal-pause', {detail: on})); };

/* the short recordings play while they are on screen */
let quiet = false; const get = (v) => { if (!v.dataset.ready) { v.dataset.ready = 1; for (const s of v.querySelectorAll('source')) s.src = s.dataset.src; v.load(); } };
const all = [...loops], sync = () => all.forEach((v) => { if (v.dataset.seen === '1' && !quiet && !document.hidden && !still.matches) { get(v); v.play().catch(() => 0); } else v.pause(); });
const eye = new IntersectionObserver((es) => { es.forEach((e) => { e.target.dataset.seen = e.isIntersecting ? '1' : '0'; }); sync(); }, {threshold: .2}); loops.forEach((v) => eye.observe(v)); document.addEventListener('visibilitychange', sync); still.addEventListener('change', sync);
const byHand = () => loops.forEach((v) => { v.controls = still.matches; if (still.matches) get(v); }); byHand(); still.addEventListener('change', byHand);
const come = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { arrive(e.target); come.unobserve(e.target); } }), {threshold: .12, rootMargin: '0px 0px -8% 0px'}); $$('.sec .rise,.join .rise').forEach((e) => come.observe(e));

let column = false;
const plain = (H) => { if (column) return; column = true; upper.style.visibility = under.style.visibility = ''; [topSay, ...caps].forEach((e) => { e.style.opacity = e.style.pointerEvents = e.style.transform = ''; }); $$('.say').forEach(arrive); all.push(film); eye.observe(film); quiet = H ? H.paused : false; pause.onclick = () => { quiet = !quiet; press(quiet); sync(); }; };

/* ---- geometry */
const LEN = 5.6, TILT = 56, TURN = -28, Z = {top: .225, slab: [.075, -.055, -.185]}; let R1, R2, R5, j0, jl, A, W, Hh, D, m, a0, st, stop_, pool, small;
const mixR = (H, a, b, t) => { const r = {m}; for (const k of ['cx', 'cy', 'hw', 'hh', 'tube', 'corner', 'floor']) r[k] = H.L(a[k], b[k], t); r.L = 2 * (r.hw + r.hh - 2 * r.corner) + Math.PI * r.corner; return r; };
function layout(H) {
  const {VW, VH, wide, frameOf} = H; m = H.m = C(Math.min(VW / 1500, VH / 880), .5, 1.25); small = !wide;
  const h1 = wide ? Math.min(VH * .238, VW * .18) : Math.min(VW * .435 * .5625, VH * .16), w1 = h1 / .5625, t1 = Math.max(6.5, w1 * .032); R1 = frameOf(VW / 2, (wide ? 70 : Math.max(74, VH * .125)) + h1 + t1, w1, h1, t1, m);
  const w2 = wide ? Math.min(VW * .28, VH * .52) : VW * .425, t2 = Math.max(6.5, w2 * .030); R2 = frameOf(wide ? VW * .655 : VW / 2, wide ? VH * .50 : VH * .385, w2, w2 * .5625, t2, m);
  const e = t2 * .9; W = 2 * (w2 - e); Hh = 2 * (w2 * .5625 - e); D = W * 2.5; A = Math.min(120 * m, w1 * .30); st = {x: R2.cx, y: R2.cy + (wide ? VH * .035 : VH * .02), s: wide ? .88 : .90};
  desk.style.width = W + 'px'; desk.style.height = Hh + 'px'; desk.style.borderRadius = (R2.corner - e) + 'px'; for (const s of slabs) { s.style.width = W + 'px'; s.style.height = Hh + 'px'; s.style.borderRadius = (R2.corner - e) + 'px'; s.style.fontSize = (small ? Math.max(13, Math.min(20, W * .9 / (s.textContent.length * (document.documentElement.lang === 'en' ? .53 : .92)))) : Math.max(13, W * .034)) + 'px'; }
  for (const b of bits) { const [x0, y0, x1, y1] = b.r; b.w = (x1 - x0) / 2560 * W; b.h = (y1 - y0) / 1440 * Hh; b.ox = ((x0 + x1) / 5120 - .5) * W; b.oy = ((y0 + y1) / 2880 - .5) * Hh; b.e.style.width = b.w + 'px'; b.e.style.height = b.h + 'px'; const k = wide ? {menu: 1.12, files: .98, tasks: .92}[b.k] : {menu: 1.05, files: 1.12, tasks: 1.04}[b.k]; b.to = {x: st.x + (wide ? {menu: -.06, files: .02, tasks: .01}[b.k] * W : 0), y: st.y - (wide ? .06 : .03) * VH, a: 9, b: -4, s: k}; }
  const h5 = wide ? Math.min(VH * .27, VW * .17) : Math.min(VW * .33, VH * .19); R5 = frameOf(wide ? VW * .69 : VW / 2, wide ? VH * .47 : VH * .33, h5, h5, Math.max(6.5, h5 * .062), m); R5.corner = h5 - .5; R5.L = 2 * Math.PI * h5; j0 = join.offsetTop / VH; jl = (join.offsetHeight - VH) / VH;
  a0 = how.offsetTop / VH; stop_ = end.offsetTop; pool = {h: VH * (wide ? .70 : .715), x: wide ? VW * .665 : VW * .5}; root.style.setProperty('--u0', Math.round(R1.floor + (wide ? 18 : 26) * m) + 'px'); root.style.setProperty('--uc', Math.round(st.y + W * .50) + 'px');
}
/* the page's 3D and the metal's 2D, from one description */
const css = (P, x, y, z) => `translate(${P.x.toFixed(2)}px,${P.y.toFixed(2)}px) perspective(${D.toFixed(1)}px) rotateX(${P.a.toFixed(3)}deg) rotateZ(${P.b.toFixed(3)}deg) scale3d(${P.s.toFixed(4)},${P.s.toFixed(4)},${P.s.toFixed(4)}) translate3d(${x.toFixed(2)}px,${y.toFixed(2)}px,${z.toFixed(2)}px)`;
const proj = (P, x, y, z) => { const a = P.a * Math.PI / 180, b = P.b * Math.PI / 180; x *= P.s; y *= P.s; z *= P.s; const x1 = x * Math.cos(b) - y * Math.sin(b), y1 = x * Math.sin(b) + y * Math.cos(b), y2 = y1 * Math.cos(a) - z * Math.sin(a), z2 = y1 * Math.sin(a) + z * Math.cos(a), k = D / (D - z2); return [P.x + x1 * k, P.y + y2 * k, k * P.s]; };
const see = (e, a) => { a = Math.round(a * 1000) / 1000; if (e.dataset.o === String(a)) return; e.dataset.o = a; e.style.opacity = a; e.style.visibility = a > 0 ? 'visible' : 'hidden'; };
const say = (e, a) => { a = Math.round(a * 100) / 100; if (e.dataset.o === String(a)) return; e.dataset.o = a; e.style.opacity = a; e.style.pointerEvents = a > .3 ? '' : 'none'; };          // text stays readable for screen readers
topSay.addEventListener('focusin', () => { requestAnimationFrame(() => { if (!column && (+topSay.dataset.o < .9 || scrollY > innerHeight * .05)) scrollTo({top: 0, behavior: 'instant'}); }); });
/* a bar of metal along the edge of a tilted pane */
function bar(o, P, z, tube) { const hw = R2.hw, hh = R2.hh, c = R2.corner, s = []; for (const [sx, sy, a] of [[-1, 1, Math.PI], [1, 1, Math.PI / 2], [1, -1, 0], [-1, -1, -Math.PI / 2]]) for (let i = 0; i < 6; i++) { const t = a - Math.PI / 2 * i / 5; s.push(proj(P, sx * (hw - c) + Math.cos(t) * c, sy * (hh - c) + Math.sin(t) * c, z)); } s.forEach((p, i) => { const n = s[(i + 1) % s.length]; o.link(p[0], p[1], n[0], n[1], tube * p[2], tube * (p[2] + n[2]) / 2, tube * n[2], -.31); }); }
const stand = (s, R, H, k = 1) => { s.floor = {y: R.floor, k: (H.wide ? 1 : .6) * k, fade: H.VH * (H.wide ? .05 : .05)}; };

/* ---- the frame out of one drop: by the clock, once */
function born(o, t, H) {
  const {VH, S, L} = H, F = R1.floor, land = .78; stand(o.s, R1, H); o.s.k = 40 * m;
  if (t < land) { const v = C((t - .06) / (land - .06)), sy = 1 + .16 * v, y = L(-A * 1.6, F - A * sy * .94, v * v); if (v > 0) { o.drop(R1.cx, y, A, 0, 1 / Math.sqrt(sy), sy); o.link(R1.cx, y - A * (1 + 1.5 * v), R1.cx, y - A * .3, A * .03, A * .22, A * .5); } return null; }
  const u = t - land; o.ripple(R1.cx, u, 1.5); if (u < .42) { const sy = .66 + .50 * Math.exp(-u * 8) * Math.cos(u * 19); o.drop(R1.cx, F - A * sy, A, 0, 1 / Math.sqrt(sy), sy); return null; }
  const lit = H.rise(o, R1, C((u - .42) / 2.1), A, .05 * Math.exp(-(u - .42) * 6) * Math.cos((u) * 19)); if (lit > 0) o.s.b = H.pane(R1, 0, lit); return null;
}

function joined(o, k, H) {
  const {C, L, S, VW} = H, s = o.s, F = R5.floor, r0 = A * (small ? .62 : .66), gap = small ? VW * .27 : 210 * m, meet = [0, 1, 2].map((i) => S(.40, .60, k)); s.k = 40 * m; stand(s, R5, H, S(.02, .10, k)); let near = 0;
  if (k < .64) for (let i = 0; i < 3; i++) { const t0 = .03 + i * .075, v = C((k - t0) / .12), land = t0 + .12, x = R5.cx + (i - 1) * gap * (1 - meet[i]) + (i === 1 ? 0 : (i - 1) * r0 * .1), u = Math.max(0, k - land) * 9; if (v <= 0) continue;
    if (v < 1) { const sy = 1 + .16 * v, y = L(-r0 * 3, F - r0 * sy * .94, v * v); o.drop(x, y, r0, 0, 1 / Math.sqrt(sy), sy); o.link(x, y - r0 * (1 + 1.4 * v), x, y - r0 * .3, r0 * .03, r0 * .22, r0 * .5); }
    else { const sy = .66 + .34 * Math.exp(-u * 5) * Math.cos(u * 13) * (1 - meet[i]), sw = L(1, 1.10, Math.sin(Math.PI * meet[i])), y = F - r0 * sy; o.drop(x, y, r0 * (i === 1 ? L(1, 1.52, S(.52, .62, k)) : 1 - .7 * S(.54, .64, k)), 0, sw / Math.sqrt(sy), sy); o.ripple(x, u * .5, .9); near++; } }
  if (k >= .64) { const lit = H.rise(o, R5, C((k - .64) / .34), r0 * 1.52); if (lit > 0) { const p = H.pane(R5, 0, lit), [x, y, w, h] = p.clip; s.b = {...p, rect: [x + w / 2 - h * 16 / 9 * .70, y, h * 16 / 9, h]}; } }
}

let mark = '';
function build(o, H) {
  const {S, L, C, io, VH} = H, s = o.s, y = H.y, g = C(y - (a0 - 1)), K = C((y - a0) / LEN), gone = y > a0 + LEN + 1, t = H.clock; s.warm = [0];
  const now = H.top + VH * .4, cur = links.map((l) => $(l.hash)).reduce((r, e, i) => (e.offsetTop + (e.offsetParent && e.offsetParent !== document.body ? e.offsetParent.offsetTop : 0) <= now ? i : r), -1); if (cur !== mark) { mark = cur; links.forEach((l, i) => { if (i === cur) l.setAttribute('aria-current', 'true'); else l.removeAttribute('aria-current'); }); }
  say(topSay, 1 - S(.06, .42, g)); if (topSay.dataset.o > 0) arrive(topSay);
  const e = io((K - .075) / .125) * (1 - io((K - .845) / .085)), on = K > .012 && K < .985, P = {x: L(R2.cx, st.x, e), y: L(R2.cy, st.y, e), a: TILT * e, b: TURN * e, s: L(1, st.s, e)}, zt = Z.top * W * e;
  /* captions */
  const T = [[-.06, .015, .235, .265], [.275, .305, .50, .525], [.55, .575, .665, .69], [.705, .73, .81, .835], [.865, .895, 2, 3]], yk = (y - a0) / LEN; caps.forEach((c, i) => { const [p, q, r, z] = T[i], a = S(p, q, yk) * (1 - S(r, z, yk)); say(c, a); c.style.transform = a > 0 && a < 1 ? `translateY(${((1 - a) * (yk < q ? 26 : -26)).toFixed(1)}px)` : ''; });
  /* panes */
  see(desk, on ? S(.012, .05, K) * (1 - S(.922, .944, K)) : 0); if (on) desk.style.transform = css(P, -W / 2, -Hh / 2, zt); const u = (K - .285) / .205, zd = L(Z.slab[2], Z.top, S(.16, .62, u));
  slabs.forEach((b, i) => { const a = S(.10, .15, K) * (1 - S(.885, .925, K)); see(b, a); if (a > 0) { b.style.transform = css(P, -W / 2, -Hh / 2, Z.slab[i] * W * e); b.style.setProperty('--on', (Math.exp(-(((zd - Z.slab[i]) / .045) ** 2)) * S(.14, .2, u) * (1 - S(.6, .66, u))).toFixed(3)); } });
  see(upper, on ? 1 : 0); see(under, on ? 1 : 0); H.cv.classList.toggle('over', K > .09 && K < .935);
  const L3 = {menu: [io((K - .405) / .065), io((K - .515) / .05)], files: [io((K - .555) / .065), io((K - .67) / .05)], tasks: [io((K - .70) / .065), io((K - .815) / .05)]};
  for (const b of bits) { const [a1, a2] = L3[b.k], v = a1 * (1 - a2), a = S(0, .10, v); see(b.e, a); if (a > 0) { const Q = {x: L(P.x, b.to.x, v), y: L(P.y, b.to.y, v), a: L(P.a, b.to.a, v), b: L(P.b, b.to.b, v), s: L(P.s, b.to.s, v)}; b.e.style.transform = css(Q, L(b.ox, 0, v) - b.w / 2, L(b.oy, 0, v) - b.h / 2, L(zt + 1, 0, v) + Math.sin(Math.PI * v) * W * .10); } }
  const key = proj(P, -W * .5, Hh * .5, Z.slab[2] * W * e), ka = S(-.10, .02, u) * (1 - S(.86, 1.0, u)); see(kbd, ka); if (ka > 0) { const d = S(.06, .12, u) * (1 - S(.20, .28, u)); kbd.style.transform = `translate(${(small ? Math.max(40, key[0] - 62) : key[0] - 92 * m).toFixed(1)}px,${(key[1] + (small ? -26 : 2)).toFixed(1)}px) translate(-50%,-50%) scale(${(1 - .10 * d).toFixed(3)})`; kbd.classList.toggle('hit', d > .5); }

  if (y > j0 - .75 && y < j0 + jl + 1) { const d = Math.max(0, H.top - (j0 + jl) * VH); joined(o, C((y - j0 + .45) / (jl + .40)), H); if (d) H.shift(s, -d); return null; }
  if (gone) { const y0 = H.top - stop_; if (y0 > -VH) { H.lake(o, pool, y0); H.shift(s, -y0); return null; } return undefined; }
  if (g === 0) {                                                            // the first screen
    if (t < 3.35) return born(o, t, H);
    s.k = 40 * m; stand(s, R1, H); o.ring(H.ringAt(R1, 1)); s.b = H.pane(R1, 0, 1); H.drip(o, R1.cx + R1.hw * [.55, -.6, .2][Math.floor(t / 7.4) % 3], R1.cy + R1.hh + R1.tube * .6, R1.floor, 11 * m, (t % 7.4) - 1); return H.nearFrame(R1, H.P.x, H.P.y);
  }
  if (H.clock < 3.4) H.clock = 3.4;
  if (K < .07) { const q = io(g), R = mixR(H, R1, R2, q), sq = Math.sin(Math.PI * q) * .035; R.hw *= 1 + sq; R.hh *= 1 - sq; s.k = 40 * m; stand(s, R, H, 1 - S(.03, .068, K)); o.ring(H.ringAt(R, 1)); s.b = H.pane(R, 0, 1); return g < 1 ? H.nearFrame(R, H.P.x, H.P.y) : null; }
  if (K < .935) {                                                           // tilted: only the top pane is wet
    s.k = 3 * m; bar(o, P, zt, R2.tube * L(1, .86, e)); const f = proj(P, -R2.hw, R2.hh, zt); if (e > .97) { const q = (t % 5.2) - .8; H.drip(o, f[0], f[1] + R2.tube * .4, VH + 60, 13 * m, q); }
    if (u > .16 && u < .70) { const q = S(.16, .62, u), a = proj(P, -W * .5 - 3 * m, Hh * .5 + 3 * m, zd * W), r = 15 * m * S(.16, .24, u) * (1 - S(.61, .69, u)), tail = 46 * m * Math.sin(Math.PI * q); o.link(a[0], a[1] + tail, a[0], a[1], r * .15, r * .6, r); s.k = 16 * m; }
    return null;
  }
  const q = C((K - .945) / .055), a = S(0, .62, q), w = S(.90, 1, a), f = C((q - .60) / .40), X = R2.cx, Y = R2.cy + VH * .85 * f * f, r = A * .92; s.k = 40 * m; stand(s, R2, H, S(.93, .945, K) * (1 - S(.1, .4, q)));
  const hhN = L(R2.hh, r * .30, a), hwN = L(R2.hw, r * .30, S(0, .82, a)); if (w < 1) o.ring({x: X, y: R2.cy, hw: Math.max(hwN, hhN), hh: hhN, corner: Math.min(L(R2.corner, hhN, S(0, .5, a)), hhN), tube: L(R2.tube, r * .34, a) * (1 - w * .6), front: 1e5}); if (w > 0 && f < 1) { const sy = 1 + .22 * f; o.drop(X, Y, r * Math.sqrt(w), 0, 1 / Math.sqrt(sy), sy); if (f > 0) o.link(X, Y - r * (.75 + 1.9 * f), X, Y - r * .3, r * .05 * f, r * .32 * f, r * .7 * S(0, .4, f)); }
  return null;
}
const H = Liquid({canvas: $('#metal'), films: [{v: film, poster: film.getAttribute('poster')}], layout, build, plain, words: '.say,.cp,a,button', start: (H) => { pause.onclick = () => { H.pause(!H.paused); quiet = H.paused; press(H.paused); sync(); }; }});
})();
