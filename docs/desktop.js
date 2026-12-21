'use strict';
(() => {
  const preview = document.getElementById('exhibit');
  const thumb = preview.querySelector('img');
  const frames = [...document.querySelectorAll('.thumbs button')];
  const choices = [...document.querySelectorAll('[data-pick]')];
  const reduce = window.matchMedia('(prefers-reduced-motion: reduce)');
  let selected = 1;
  for (const choice of choices) {
    choice.onclick = () => {
      const index = Number(choice.dataset.pick);
      if (selected === index) return;
      selected = index;
      const frame = frames[selected];
      thumb.src = frame.dataset.src;
      thumb.alt = frame.getAttribute('aria-label');
      choices.forEach(button => button.setAttribute('aria-pressed', String(button === choice)));
      if (!reduce.matches && thumb.animate) thumb.animate([{opacity:.55},{opacity:1}], {duration:180,easing:'ease-out'});
    };
  }
  preview.onclick = () => {
    frames[selected].click();
    document.getElementById('expand').click();
  };
})();