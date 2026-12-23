/* liquid.js: the hand that holds the metal. Clock, films, the drop under the mouse, picture quality, and what happens without WebGL2.
   The page says what to draw for a given scroll; the same scroll always gives the same picture, forwards or backwards. */
(() => {
'use strict';
const C = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), L = (a, b, x) => a + (b - a) * x, S = (a, b, x) => { x = C((x - a) / (b - a)); return x * x * (3 - 2 * x); };
const io = (x) => { x = C(x); return x < .5 ? 4 * x * x * x : 1 - (2 - 2 * x) ** 3 / 2; }, out = (x) => 1 - (1 - C(x)) ** 3;
const root = document.documentElement, Q = new URLSearchParams(location.search);

/* a frame: a bar of metal bent into a rounded rectangle, and the film inside it */
const frameOf = (cx, cy, hw, hh, tube, m) => { const corner = tube * 2.5; return {cx, cy, hw, hh, tube, corner, L: 2 * (hw + hh - 2 * corner) + Math.PI * corner, floor: cy + hh + tube + 30 * m, m}; };
const pane = (R, i, alpha, film) => { const e = R.tube * .9, w = R.hw - e, h = R.hh - e, dn = R.tube * .17, clip = [R.cx - w, R.cy - h - dn, w * 2, h * 2]; let rect = clip; if (film) { const [fx, fy, half] = film, k = w / half; rect = [R.cx - fx * k, R.cy - dn - fy * k, 2560 * k, 1340 * k]; } return {i, alpha, clip, rect, corner: R.corner - e}; };

/* a drop that swells under an edge, thins its neck, lets go and lands. T is in seconds */
function drip(o, x, y, floor, r, T) {
  const fall = Math.sqrt(Math.max(8, floor - y) / 1500), g = S(0, 1.7, T), b = (T - 1.7) / fall; if (T < 0) return;
  if (b < 0) o.link(x, y - r * .5, x, y + r * (-.55 + 1.15 * g * g), r * .7, L(r * .7, r * .07, g * g), r * (.35 + .5 * g));
  else { if (b < 1) o.link(x, L(y + r * .6, floor - r * .8, b * b) - r * (.7 + b), x, L(y + r * .6, floor - r * .8, b * b), r * .04, r * .40, r * .85); const c = C((T - 1.7) / .3); if (c < 1) o.drop(x, y - r * .3, r * .6 * (1 - c)); if (b >= 1) { const a = T - 1.7 - fall, w = 1 - S(0, .5, a); if (w > .01) o.link(x - r * 2.4 * out(a * 3), floor, x + r * 2.4 * out(a * 3), floor, r * .04, r * .42 * w, r * .04); o.ripple(x, a, .55); } }
}
/* the pool under a frame climbs into it. g runs 0 to 1 and the two ends meet at the top */
const ringAt = (R, g, extra) => ({x: R.cx, y: R.cy, hw: R.hw, hh: R.hh, corner: R.corner, tube: R.tube, front: g >= 1 ? 1e5 : R.tube * 4 + g * (R.L / 2 + R.tube * 3), ...extra});
function rise(o, R, k, pool, jig = 0) {                                     // k 0..1: the last third of every change that ends in a frame
  const g = C((k - .09) / .74), gg = g * g * (3 - 2 * g) * .6 + g * .4, sy = L(.66, .30, S(0, .63, k)) + jig, r = pool * Math.sqrt(1 - S(.10, .88, k)), up = S(.10, .63, k), grow = S(.03, .30, k);
  if (r > .6) o.drop(R.cx, L(R.floor - r * sy, R.cy + R.hh, up), r, 0, 1 / Math.sqrt(sy), sy);
  if (gg > 0) o.ring(ringAt(R, gg >= .999 && k >= 1 ? 1 : gg, {tube: R.tube * L(.25, 1, grow), young: 1 - S(.69, .97, k), lag: R.tube * 3.4 * Math.sin(Math.PI * C((k - .10) / .74))}));
  return S(.75, .98, k);                                                    // how far the film is lit
}

/* a still pool filling the lower part of the screen; now and then one drop falls, and the mouse leaves small rings. y0 is how far its section has been scrolled */
let rings = [], wet = 0;
function lake(o, pool, y0) {
  const {VW, VH, C, L} = this, H = this, m = H.m, s = o.s, T = H.clock % 6.4, i = Math.floor(H.clock / 6.4) % 3, x = H.wide ? VW * [.655, .70, .625][i] : VW * [.92, .90, .94][i], Y = pool.h + VH * [.141, .10, .19][i], fall = .62, t = (T - .4) / fall; s.k = 40 * m;
  if (t > 0 && t < 1) { const y = L(-60, Y - 10, t * t), r = 15 * m; o.link(x, y - r * (1 + 2.8 * t), x, y, r * .05, r * .42, r); } o.ripple(x, T - .4 - fall, 1.35, Y, 3.6); { const a = T - .4 - fall; if (a > 0 && a < .7) o.link(x, Y, x, Y - 34 * m * Math.sin(Math.PI * C(a / .62)), 12 * m * (1 - C(a / .7)), 3 * m * (1 - 2 * C(a / .6)), 7 * m * (1 - C(a / .66) ** 2)); }
  s.pool = [pool.h, pool.x, 16, 1]; s.floor = {y: Y, k: .9, fade: VH * .10}; if (H.P.seen && !H.P.away && H.P.ty > pool.h - y0 + 8 && H.clock - wet > .22) { wet = H.clock; rings.push([H.P.x, H.clock, H.P.y + y0]); } rings = rings.filter((r) => H.clock - r[1] < 2.6).slice(-5); for (const r of rings) o.ripple(r[0], H.clock - r[1], .34, r[2], 2.6);
}

window.Liquid = (cfg) => {
  const cv = cfg.canvas, films = cfg.films, H = {cv, VW: 0, VH: 0, wide: true, m: 1, clock: 0, paused: false, y: 0, top: 0, got: films.map(() => -1), sdf: null, C, L, S, io, out, drip, rise, ringAt, frameOf, pane, lake, Q};
  const reduced = matchMedia('(prefers-reduced-motion:reduce)'); let M = null, alive = false, dead = false, qual = 1, q = 1, sm = null, last = 0, born = 0, raf = 0, slow = 0, frames = 0, was = null, settled = false, drawn = NaN, asked = 0, lost = 0, hold = null, pics = null, tq = null, pend = [];
  const stat = {ms: 0, gpu: 0, max: 0};
  const plain = () => { alive = false; root.classList.remove('fx'); films.forEach((f, i) => load(i, false)); cfg.plain(H); };
  if (reduced.matches || Q.has('plain') || !window.Metal || !(M = Metal(cv))) { cfg.plain(H); return H; }
  const ready = (f) => { if (f.v.dataset.ready) return; f.v.dataset.ready = 1; for (const s of f.v.querySelectorAll('source')) s.src = s.dataset.src; f.v.preload = 'auto'; f.v.load(); };
  function load(i, on) { const f = films[i], v = f && f.v; if (!v || !M) return; if (on) ready(f); if (on && !H.paused && !document.hidden) { if (v.paused) v.play().catch(() => 0); } else if (!v.paused && alive) v.pause(); if (on && v.readyState >= 2 && v.currentTime !== H.got[i] && !v.seeking && M.film(i, v)) H.got[i] = v.currentTime || 1e-9; }
  function layout() { H.VW = root.clientWidth; H.VH = cv.clientHeight || innerHeight; H.wide = H.VW >= 820 && H.VW > H.VH * .95; cfg.layout(H); q = Math.min(devicePixelRatio || 1, Math.sqrt((H.wide ? 3.7e6 : 1.7e6) / (H.VW * H.VH)), 2) * qual; M.size(H.VW, H.VH, Math.max(.6, q)); }

  /* the drop under the mouse: the only thing here with inertia */
  const P = H.P = {x: 0, y: 0, tx: 0, ty: 0, vx: 0, vy: 0, on: 0, seen: false, small: 0, lens: 0, tie: null};
  if (matchMedia('(hover:hover) and (pointer:fine)').matches || Q.has('mouse')) { addEventListener('pointermove', (e) => { if (e.pointerType === 'touch') return; P.tx = e.clientX; P.ty = e.clientY; if (!P.seen) { P.seen = true; P.x = P.tx; P.y = P.ty; } P.over = !!(e.target.closest && e.target.closest(cfg.words || '.say,a,button')); P.away = false; }, {passive: true}); root.addEventListener('pointerleave', () => { P.away = true; }); }
  H.nearFrame = (R, x, y) => { const px = x - R.cx, py = y - R.cy, bx = R.hw - R.corner, by = R.hh - R.corner, ax = Math.abs(px), ay = Math.abs(py); let gx, gy; if (ax > bx && ay > by) { const l = Math.hypot(ax - bx, ay - by) || 1; gx = bx + (ax - bx) / l * R.corner; gy = by + (ay - by) / l * R.corner; } else if (ax - bx > ay - by) { gx = R.hw; gy = ay; } else { gx = ax; gy = R.hh; } gx = R.cx + Math.sign(px || 1) * gx; gy = R.cy + Math.sign(py || 1) * gy; return {x: gx, y: gy, d: Math.hypot(x - gx, y - gy) - R.tube, in: ax < R.hw && ay < R.hh, lens: ax < R.hw && ay < R.hh}; };
  H.nearName = (N, B, x, y) => { const s = H.sdf; if (!s) return null; const at = (X, Y) => { const i = Math.round((X - B[0]) / 2), j = Math.round((Y - B[1]) / 2); if (i < 0 || j < 0 || i >= s.w || j >= s.h) return 60; const o = (j * s.w + i) * 4; return (s.d[o] * 256 + s.d[o + 1]) / 65535 * 120 - 60; }, X = (x - N.x) / N.u, Y = (y - N.y) / N.u, d = at(X, Y); if (d > 58) return null; const gx = at(X + 8, Y) - at(X - 8, Y), gy = at(X, Y + 8) - at(X, Y - 8), l = Math.hypot(gx, gy) || 1; return {x: x - gx / l * (d + 14) * N.u, y: y - gy / l * (d + 14) * N.u, d: d * N.u, in: d < 6, tiny: d < 6}; };
  function mouse(o, n, dt) {
    if (!P.seen) return; const show = P.away || H.paused || root.scrollHeight < 10 ? 0 : 1, f = (r) => Math.min(1, dt * r); P.on += (show - P.on) * f(8); P.small += ((P.over ? 1 : n && n.tiny ? .72 : 0) - P.small) * f(10); P.lens += ((n && n.lens && !P.over ? 1 : 0) - P.lens) * f(9);
    const r = L(L(20, 46, P.lens), 0, P.small) * P.on * C(H.m, .8, 1.2); let ax = (P.tx - P.x) * 150 - P.vx * 15, ay = (P.ty - P.y) * 150 - P.vy * 15;
    if (n && !P.tie && !n.in && n.d - r < 24 && P.small < .4) P.tie = {x: n.x, y: n.y, a: 0};
    if (P.tie) { const T = P.tie, l = Math.hypot(P.x - T.x, P.y - T.y), room = l - r; if (n) { T.x += (n.x - T.x) * f(5); T.y += (n.y - T.y) * f(5); } T.a = Math.min(1, T.a + dt * 7); ax += (T.x - P.x) * 34; ay += (T.y - P.y) * 34; if (!n || room > 105 || n.in || P.small > .6) { P.vx += (P.x - T.x) / (l || 1) * 260; P.vy += (P.y - T.y) / (l || 1) * 260; P.tie = null; } else o.link(T.x, T.y, P.x, P.y, 15 * T.a, L(13, -3, C(room / 100)) * T.a, r * .75); }
    for (let i = 0; i < 2; i++) { P.vx += ax * dt / 2; P.vy += ay * dt / 2; P.x += P.vx * dt / 2; P.y += P.vy * dt / 2; } const v = Math.hypot(P.vx, P.vy), st = Math.min(.9, v / 1500) * r / (v || 1); if (r > .5) o.link(P.x - P.vx * st * 1.5, P.y - P.vy * st * 1.5, P.x, P.y, r * (1 - Math.min(.55, v / 2600)), r * .92, r, P.lens * .96); o.s.lens = r;
  }
  function pen() {
    const s = {t: H.clock, drops: [], shape: [], links: [], ripples: [], rings: [], k: 40, glow: 15, glyph: null, a: null, b: null, floor: null, pool: null, mirror: 0};
    return {s, drop: (x, y, r, c = 0, sx = 1, sy = 1) => { if (r > .3) { s.drops.push(x, y, r, c); s.shape.push(sx, sy); } }, link: (a, b, c, d, r0, r1, r2, g = 0) => s.links.push(a, b, c, d, r0, r1, r2, g), ring: (r) => s.rings.push(r), ripple: (x, age, amp, y = 0, life = 1.9) => { if (age > 0 && age < life) s.ripples.push({x, age, amp, y}); }};
  }
  const shift = (s, d) => { for (let i = 1; i < s.drops.length; i += 4) s.drops[i] += d; for (let i = 1; i < s.links.length; i += 8) { s.links[i] += d; s.links[i + 2] += d; } for (const r of s.rings) r.y += d; for (const f of [s.a, s.b]) if (f) { const own = f.rect !== f.clip; f.rect[1] += d; if (f.clip && own) f.clip[1] += d; } if (s.floor) s.floor.y += d; if (s.pool) s.pool[0] += d; for (const r of s.ripples) if (r.y) r.y += d; };
  H.shift = shift;
  const go = () => { if (!raf && alive && !document.hidden) raf = requestAnimationFrame(frame); };
  function frame(now) {
    raf = 0; if (!alive) return; if (M.failed) return plain(); go(); if (dead || !M.ready()) { if (!born && now - asked > 9000) plain(); return; }
    const raw = (now - last) / 1000, dt = Math.min(.04, raw > 0 ? raw : .016); last = now; if (!born) { born = now; stat.start = Math.round(performance.now()); cv.classList.add('on'); }
    const y = scrollY / H.VH; if (sm === null) sm = y; sm += (y - sm) * (1 - Math.exp(-dt * 10)); if (Math.abs(y - sm) < .0004) sm = y; if (!H.paused) H.clock += Math.min(.1, raw > 0 ? raw : .016);
    if (H.paused && !hold && frames > 2 && sm === y && sm === drawn) { cancelAnimationFrame(raf); raf = 0; return; } drawn = sm;      // paused and nothing moved: stop drawing
    if (hold) { sm = hold.y; if (hold.t !== undefined) H.clock = hold.t; } H.y = sm; H.top = hold ? hold.y * H.VH : scrollY; H.dt = dt;
    const o = pen(), near = cfg.build(o, H); if (!near && near !== null) { films.forEach((f, i) => load(i, false)); return; }
    const use = new Set([o.s.a && o.s.a.i, o.s.b && o.s.b.i, ...(o.s.warm || [])]);
    films.forEach((f, i) => { if (hold && hold.v !== undefined) { if (!use.has(i)) return; const v = f.v, t = hold.v % ((v.duration || 99) - .05); ready(f); v.pause(); if (!v.seeking && Math.abs(v.currentTime - t) > .012) v.currentTime = t; if (v.readyState >= 2 && !v.seeking && M.film(i, v)) H.got[i] = v.currentTime || 1e-9; } else load(i, use.has(i)); });
    if (!hold) mouse(o, near, dt); const st = o.s, gl = M.gl; let qy = null; if (tq && pend.length < 4) { qy = gl.createQuery(); gl.beginQuery(tq.TIME_ELAPSED_EXT, qy); } M.render(st); if (qy) { gl.endQuery(tq.TIME_ELAPSED_EXT); pend.push(qy); }
    if (pend.length && gl.getQueryParameter(pend[0], gl.QUERY_RESULT_AVAILABLE)) { const x = gl.getQueryParameter(pend[0], gl.QUERY_RESULT) / 1e6; stat.gpu = stat.gpu ? L(stat.gpu, x, .08) : x; stat.max = Math.max(stat.max, x); gl.deleteQuery(pend.shift()); }
    stat.ms = L(stat.ms, raw * 1000, .05); stat.links = Math.max(stat.links || 0, st.links.length / 8); stat.drops = Math.max(stat.drops || 0, st.drops.length / 4); stat.q = q; frames++; slow = raw > .024 && raw < .5 ? slow + 1 : Math.max(0, slow - .5);
    if (slow > 60 && frames > 200 && !hold && !settled) { slow = 0; if (was && stat.ms > was.ms * .88) { qual = was.q; settled = true; } else if (qual > .4) { was = {ms: stat.ms, q: qual}; qual *= .8; } else if (stat.ms > 60) { dead = true; return plain(); } else settled = true; layout(); }
  }
  const img = (src) => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = no; i.src = src; });
  const feed = () => { M.matcap(pics[0]); M.matcap(pics[1], 1); if (pics[2]) M.shape(pics[2], cfg.shape); films.forEach((f, i) => { const put = () => { if (H.got[i] < 0 && M.film(i, f.still)) H.got[i] = 1e-9; }; if (!f.still) { f.still = new Image(); f.still.src = f.poster; } if (f.still.complete && f.still.naturalWidth) put(); else f.still.addEventListener('load', put, {once: true}); }); };
  Promise.all([img('media/matcap.png'), img('media/matcap-drop.png'), cfg.shape ? img(cfg.shape.src) : null]).then((p) => {
    pics = p; feed(); if (p[2]) { const b = p[2], c = document.createElement('canvas'), h = b.naturalHeight / 2; c.width = b.naturalWidth; c.height = h; const x = c.getContext('2d', {willReadFrequently: true}); x.drawImage(b, 0, 0); H.sdf = {w: c.width, h, d: x.getImageData(0, 0, c.width, h).data}; }
    root.classList.add('fx'); alive = true; layout(); if (cfg.start) cfg.start(H); let rz = 0; addEventListener('resize', () => { clearTimeout(rz); rz = setTimeout(() => { if (alive) { layout(); drawn = NaN; go(); } }, 60); }); addEventListener('scroll', go, {passive: true}); document.fonts.ready.then(() => { if (alive) layout(); });
    if (Q.has('stat')) tq = M.gl.getExtension('EXT_disjoint_timer_query_webgl2'); if (Q.has('t')) H.clock = +Q.get('t'); document.addEventListener('visibilitychange', () => { last = performance.now(); films.forEach((f, i) => { if (document.hidden) load(i, false); }); go(); }); last = asked = performance.now(); go();
  }).catch((e) => { console.warn('liquid.js', e); plain(); });
  cv.addEventListener('webglcontextlost', (e) => { e.preventDefault(); dead = true; tq = null; pend = []; root.classList.remove('fx'); clearTimeout(lost); lost = setTimeout(() => { if (dead && alive) plain(); }, 2500); });
  cv.addEventListener('webglcontextrestored', () => { clearTimeout(lost); if (!pics || !alive) return; const n = Metal(cv); if (!n) return plain(); M = n; H.got.fill(-1); feed(); root.classList.add('fx'); layout(); dead = false; });
  reduced.addEventListener('change', () => { if (reduced.matches && alive) { dead = true; plain(); } });
  H.pause = (on) => { H.paused = on; root.classList.toggle('paused', on); drawn = NaN; go(); };
  window.STAGE = {stat, H, hold: (h) => { hold = h; if (h) { root.style.scrollBehavior = 'auto'; scrollTo(0, h.y * H.VH); sm = h.y; } }, get frames() { return frames; }, get M() { return M; }};
  return H;
};
})();
