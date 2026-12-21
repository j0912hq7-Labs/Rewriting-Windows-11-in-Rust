'use strict';
const find = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];
const slides = all('.thumbs button');
const modal = find('dialog');
let active = 0;

function display(n) {
  active = (n + slides.length) % slides.length;
  const choice = slides[active];
  const caption = choice.getAttribute('aria-label');
  for (const img of [find('#screen'), find('.modal img')]) {
    img.src = choice.dataset.src;
    img.alt = caption;
  }
  for (const node of [find('#caption'), find('.modal .controls div')]) node.textContent = caption;
  find('#count').textContent = String(active + 1).padStart(2,'0') + ' / ' + slides.length;
  slides.forEach((button,i) => button.setAttribute('aria-pressed', String(i === active)));
}
slides.forEach((button,i) => button.onclick = () => display(i));
all('.prev').forEach(button => button.onclick = () => display(active - 1));
all('.next').forEach(button => button.onclick = () => display(active + 1));
find('#expand').onclick = () => modal.showModal();
find('#close').onclick = () => modal.close();
modal.onclick = event => { if (event.target === modal) modal.close(); };
document.addEventListener('keydown', event => {
  if (!modal.open && !event.target.closest('#gallery')) return;
  if (event.key === 'ArrowLeft') display(active - 1);
  if (event.key === 'ArrowRight') display(active + 1);
});
let start = 0;
for (const panel of [find('#screen'), find('.modal img')]) {
  panel.addEventListener('touchstart', event => { start = event.changedTouches[0].clientX; }, {passive:true});
  panel.addEventListener('touchend', event => {
    const distance = event.changedTouches[0].clientX - start;
    if (Math.abs(distance) > 55) display(active + (distance < 0 ? 1 : -1));
  }, {passive:true});
}
const copy = find('#copy');
const label = copy.textContent;
copy.onclick = async () => {
  const text = find('.command code');
  try {
    await navigator.clipboard.writeText(text.textContent);
    copy.textContent = copy.dataset.done;
    setTimeout(() => { copy.textContent = label; }, 1800);
  } catch {
    const range = document.createRange();
    range.selectNodeContents(text);
    window.getSelection().removeAllRanges();
    window.getSelection().addRange(range);
  }
};
const sections = all('article section, #download');
const links = all('.sticky a');
function mark() {
  const last = sections.filter(section => section.getBoundingClientRect().top < innerHeight * .42).pop();
  links.forEach(link => link.classList.toggle('active', link.hash === '#' + last?.id));
}
window.addEventListener('scroll', mark, {passive:true});
mark();
for (const link of all('.lang a')) {
  link.addEventListener('click', () => {link.hash = location.hash;});
}
