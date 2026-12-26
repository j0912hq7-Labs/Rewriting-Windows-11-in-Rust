// Shared controls for the three static pages.
(() => {
  'use strict';
  const $ = s => document.querySelector(s);
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  window.PAGE = { $, still };
  const announce = document.createElement('div');
  announce.className = 'sr';
  announce.setAttribute('role','status');
  document.body.append(announce);
  for (const b of document.querySelectorAll('[data-copy]')) {
    const title = b.textContent;
    let timer;
    b.addEventListener('click',async () => {
      clearTimeout(timer);
      const target = document.getElementById(b.dataset.copy);
      let ok = true;
      try { await navigator.clipboard.writeText(target.textContent.trim()); }
      catch {
        const range = document.createRange();
        range.selectNodeContents(target);
        const s = getSelection();
        s.removeAllRanges();
        s.addRange(range);
        ok = document.execCommand('copy');
      }
      if (ok) {
        announce.textContent = b.textContent = b.dataset.done;
        timer = setTimeout(()=>{b.textContent = title;},2200);
      }
    });
  }
  const menu = $('.tools details');
  document.addEventListener('click',e=>{if (!menu.contains(e.target)) menu.open=false;});
  document.addEventListener('keydown',e=>{
    if (e.key==='Escape' && menu.open) { menu.open=false; menu.querySelector('summary').focus(); }
  });
  const pause = $('.pause'), loops = new Set();
  let paused = still.matches;
  function sync() {
    pause.hidden = still.matches;
    pause.classList.toggle('paused',paused);
    pause.setAttribute('aria-label',paused?pause.dataset.play:pause.dataset.pause);
    document.dispatchEvent(new CustomEvent('metal-pause',{detail:paused}));
    for (const v of loops) setVideo(v);
  }
  function setVideo(v) {
    if (paused || !loops.has(v) || document.hidden) return v.pause();
    if (!v.hasAttribute('src')) v.src=v.querySelector('source').dataset.src;
    v.play().catch(()=>{});
  }
  const observer = new IntersectionObserver(entries=>{
    for(const {target,isIntersecting} of entries){
      if(isIntersecting) loops.add(target);else loops.delete(target);
      setVideo(target);
    }
  },{threshold:0.22});
  for(const video of document.querySelectorAll('[data-loop]')) observer.observe(video);
  $('.film').addEventListener('toggle',e=>{
    if(!e.target.open)e.target.querySelector('video').pause();
  });
  pause.addEventListener('click',()=>{ paused=!paused; sync(); });
  still.addEventListener('change',()=>{ paused=still.matches; sync(); });
  document.addEventListener('visibilitychange',()=>{ for(const v of loops) setVideo(v); });
  sync();
})();