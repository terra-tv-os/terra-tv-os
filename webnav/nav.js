// Arrow keys jump to the nearest link or button; Escape goes back a page.
const TARGETS = 'a[href], button, input, select, textarea, summary, [role="button"], [role="link"], [role="menuitem"], [role="tab"], [tabindex]:not([tabindex="-1"])';
const DIRECTIONS = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] };

const typing = (el) =>
  el && (el.isContentEditable || el.matches?.('textarea, select, input:not([type=button], [type=submit], [type=checkbox], [type=radio])'));

// While a video fills most of the screen the arrows belong to the player.
const watching = () =>
  document.fullscreenElement ||
  [...document.querySelectorAll('video')].some((v) => {
    const r = v.getBoundingClientRect();
    return !v.paused && r.width * r.height > innerWidth * innerHeight * 0.6;
  });

function nearest([dx, dy], from) {
  let best = null, bestScore = Infinity;
  for (const el of document.querySelectorAll(TARGETS)) {
    const r = el.getBoundingClientRect();
    if (el === document.activeElement || r.width < 4 || r.height < 4 || el.disabled) continue;
    // Look at most one screen ahead, so a page never jumps far.
    if (r.bottom < -innerHeight || r.top > 2 * innerHeight) continue;
    const x = r.left + r.width / 2 - from.x, y = r.top + r.height / 2 - from.y;
    const ahead = x * dx + y * dy, aside = Math.abs(x * dy) + Math.abs(y * dx);
    if (ahead < 5) continue;
    const score = ahead + 3 * aside;
    if (score < bestScore && el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) {
      best = el;
      bestScore = score;
    }
  }
  return best;
}

addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
  const el = document.activeElement;
  if (e.key === 'Escape') {
    if (document.fullscreenElement) return;
    if (typing(el)) el.blur();
    else if (window === top) history.back();
    return;
  }
  if (e.key === 'Enter' && el && el !== document.body && !el.matches('a, button, input, textarea, select, summary') && !typing(el)) {
    el.click();
    return;
  }
  const direction = DIRECTIONS[e.key];
  if (!direction || watching()) return;
  if (typing(el) && direction[0]) return; // left and right move the text cursor
  const r = el && el !== document.body ? el.getBoundingClientRect() : null;
  const onScreen = r && r.bottom > 0 && r.top < innerHeight;
  const from = onScreen ? { x: r.left + r.width / 2, y: r.top + r.height / 2 } : { x: innerWidth / 2, y: direction[1] < 0 ? innerHeight : 0 };
  const next = nearest(direction, from);
  e.preventDefault();
  e.stopImmediatePropagation();
  if (next) {
    if (next.tabIndex < 0) next.tabIndex = 0;
    next.focus({ preventScroll: true });
    next.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'smooth' });
  } else {
    scrollBy({ left: direction[0] * innerWidth / 2, top: direction[1] * innerHeight / 2, behavior: 'smooth' });
  }
}, true);
