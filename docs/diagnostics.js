'use strict';
(() => {
  const code = document.getElementById('logsum');
  const copy = document.querySelector('.log-sha button');
  if (!code || !copy) return;
  const label = copy.textContent;
  let timer;
  copy.hidden = false;
  copy.addEventListener('click', async () => {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(code.textContent.trim());
      copy.textContent = copy.dataset.copied;
    } catch {
      const selection = window.getSelection();
      const range = document.createRange();
      range.selectNodeContents(code);
      selection.removeAllRanges();
      selection.addRange(range);
      copy.textContent = copy.dataset.fallback;
    }
    timer = setTimeout(() => { copy.textContent = label; }, 3300);
  });
})();