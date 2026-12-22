(() => {
  'use strict';
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  // Regions measured on the real 1280 x 800 screenshots.
  const R = {
    file:  [0, [36,9,1219,9,1219,61,580,61,580,727,36,727]],
    task:  [0, [580,61,1280,61,1280,400,1280,742,580,742,580,400]],
    start: [1, [8,292,471,292,471,520,471,747,8,747,8,520]],
    bar:   [1, [0,756,1280,756,1280,778,1280,800,0,800,0,778]],
    ms:    [1, [428,59,1229,59,1229,692,471,692,471,292,428,292]]
  };
  const glass = document.querySelector('.glass'), lit = glass.querySelectorAll('.lit'), picks = [...document.querySelectorAll('.pick button')];
  const poly = a => { const s = []; for (let i = 0; i < a.length; i += 2) s.push((a[i] / 12.8).toFixed(3) + '% ' + (a[i + 1] / 8).toFixed(3) + '%'); return 'polygon(' + s.join(',') + ')'; };
  const says = [...document.querySelectorAll('.say p')], sec = document.querySelector('.parts');
  let at = -1;
  const show = i => {
    if (i === at) return; at = i;
    picks.forEach((b, n) => b.setAttribute('aria-pressed', n === i)); says.forEach((p, n) => p.classList.toggle('on', n === i));
    const [img, pts] = R[picks[i].dataset.part]; glass.classList.toggle('two', img === 1); lit.forEach(l => { l.style.clipPath = poly(pts); });
  };
  // Scrolling through the pinned section walks from part to part.
  const span = () => sec.offsetHeight - innerHeight + 54, top = () => sec.getBoundingClientRect().top + scrollY + parseFloat(getComputedStyle(sec).paddingTop);
  let wait = 0;
  const read = () => { wait = 0; const len = span() - parseFloat(getComputedStyle(sec).paddingTop); show(Math.max(0, Math.min(picks.length - 1, Math.floor((scrollY - top() + 54) / len * picks.length)))); };
  addEventListener('scroll', () => { if (!wait) wait = requestAnimationFrame(read); }, { passive: true }); addEventListener('resize', read);
  picks.forEach((b, i) => b.addEventListener('click', () => { const len = span() - parseFloat(getComputedStyle(sec).paddingTop); scrollTo({ top: top() - 54 + len * (i + .5) / picks.length, behavior: calm.matches ? 'auto' : 'smooth' }); }));
  read();

  const reel = document.querySelector('.reel'), figs = [...reel.children], nums = ["04", "05", "02", "07", "10", "11", "03", "09", "06", "08", "12", "01"];
  document.querySelectorAll('.turn .step').forEach(b => b.addEventListener('click', () => reel.scrollBy({ left: b.dataset.dir * (figs[1].offsetLeft - figs[0].offsetLeft), behavior: calm.matches ? 'auto' : 'smooth' })));
  const box = document.querySelector('dialog'), pic = box.querySelector('img'), cap = box.querySelector('p'), raw = box.querySelector('a');
  let cur = 0;
  const open = i => { cur = (i + figs.length) % figs.length; const m = figs[cur].querySelector('img'); pic.src = m.src; pic.alt = m.alt; cap.textContent = m.alt; raw.href = 'media/' + nums[cur] + '.png'; };
  reel.addEventListener('click', e => { const b = e.target.closest('[data-shot]'); if (b) { open(+b.dataset.shot); box.showModal(); } });
  box.querySelectorAll('[data-go]').forEach(b => b.addEventListener('click', () => open(cur + +b.dataset.go)));
  box.querySelector('.shut').addEventListener('click', () => box.close());
  box.addEventListener('click', e => { if (e.target === box) box.close(); });
  box.addEventListener('keydown', e => { if (e.key === 'ArrowLeft') open(cur - 1); if (e.key === 'ArrowRight') open(cur + 1); });
})();
