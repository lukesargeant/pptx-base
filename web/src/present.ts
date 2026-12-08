// Present mode: the slides full screen, one at a time. Arrow keys, Space,
// Page Up/Down, Home and End move; a click goes forward; Escape leaves.
// Hidden slides are skipped.

import { slide, type RenderCtx } from './render';
import type { SlideData } from './types';

export interface Deck {
  ids: string[];
  data(id: string): SlideData | undefined;
  size: [number, number];
  ctx: RenderCtx;
}

/** Which slide to show after `at`, moving by `step`, skipping hidden ones. */
export function nextShown(hidden: boolean[], at: number, step: number): number {
  let i = at + step;
  while (i >= 0 && i < hidden.length && hidden[i]) i += step;
  return i < 0 || i >= hidden.length ? at : i;
}

export function present(deck: Deck, start: number, done: (at: number) => void) {
  const root = document.createElement('div');
  root.id = 'present';
  root.tabIndex = -1;
  document.body.append(root);
  const hidden = deck.ids.map((id) => deck.data(id)?.hidden ?? false);
  let at = hidden[start] ? nextShown(hidden, start, 1) : start;

  const show = () => {
    const d = deck.data(deck.ids[at]);
    root.replaceChildren();
    if (!d) return;
    const s = slide(d, deck.size, deck.ctx);
    const w = deck.size[0] / 9525, h = deck.size[1] / 9525;
    const scale = Math.min(window.innerWidth / w, window.innerHeight / h);
    s.style.transform = `translate(-50%, -50%) scale(${scale})`;
    s.classList.add('presented');
    root.append(s);
  };
  const go = (step: number) => {
    at = nextShown(hidden, at, step);
    show();
  };
  const close = () => {
    window.removeEventListener('keydown', key, true);
    window.removeEventListener('resize', show);
    document.removeEventListener('fullscreenchange', onFs);
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    root.remove();
    done(at);
  };
  const key = (e: KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();
    switch (e.key) {
      case 'ArrowRight':
      case 'ArrowDown':
      case 'PageDown':
      case ' ':
      case 'Enter':
      case 'n':
        return go(1);
      case 'ArrowLeft':
      case 'ArrowUp':
      case 'PageUp':
      case 'Backspace':
      case 'p':
        return go(-1);
      case 'Home':
        at = hidden.indexOf(false) >= 0 ? hidden.indexOf(false) : 0;
        return show();
      case 'End':
        at = hidden.lastIndexOf(false) >= 0 ? hidden.lastIndexOf(false) : hidden.length - 1;
        return show();
      case 'Escape':
        return close();
    }
  };
  const onFs = () => {
    if (!document.fullscreenElement) close();
  };
  root.addEventListener('click', () => go(1));
  window.addEventListener('keydown', key, true);
  window.addEventListener('resize', show);
  show();
  root.focus();
  // Full screen may be refused (in a frame without permission): the overlay still covers the window.
  root.requestFullscreen?.().then(() => document.addEventListener('fullscreenchange', onFs)).catch(() => {});
}
