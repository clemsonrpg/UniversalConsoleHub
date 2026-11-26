export type SpatialDirection = 'up' | 'down' | 'left' | 'right';

const FOCUSABLE_SELECTOR = [
  'button:not(:disabled)',
  'a[href]',
  'input:not(:disabled):not([type="hidden"])',
  'select:not(:disabled)',
  'textarea:not(:disabled)',
  '[tabindex]:not([tabindex="-1"])',
  '[data-focusable="true"]:not([aria-disabled="true"])',
].join(', ');

const TOP_SAFE_MARGIN = 92;
const BOTTOM_SAFE_MARGIN = 84;

function isElementVisible(el: HTMLElement): boolean {
  if (el.hidden || el.getAttribute('aria-hidden') === 'true') return false;
  if (el.getAttribute('data-focus-ignore') === 'true') return false;
  if (el.closest('[hidden], [aria-hidden="true"], [data-focus-ignore="true"]')) return false;
  if (el.getAttribute('tabindex') === '-1') return false;
  const style = window.getComputedStyle(el);
  if (style.display === 'none' || style.visibility === 'hidden' || style.pointerEvents === 'none') {
    return false;
  }
  return true;
}

export function getActiveModalRoot(): HTMLElement | null {
  const modals = Array.from(
    document.querySelectorAll<HTMLElement>('[data-focus-scope="modal"], [role="dialog"]')
  ).filter((el) => {
    if (el.hidden || el.getAttribute('aria-hidden') === 'true') return false;
    const style = window.getComputedStyle(el);
    return style.display !== 'none' && style.visibility !== 'hidden';
  });
  return modals.length > 0 ? (modals[modals.length - 1] ?? null) : null;
}

export function collectFocusables(root: ParentNode): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => isElementVisible(el) && !el.hasAttribute('disabled')
  );
}

export function setGamepadFocusVisual(target: HTMLElement | null): void {
  const prev = document.querySelectorAll<HTMLElement>('[data-gamepad-focused="true"]');
  for (const el of prev) {
    if (el !== target) {
      el.removeAttribute('data-gamepad-focused');
    }
  }
  if (target) {
    target.setAttribute('data-gamepad-focused', 'true');
  }
}

function scrollElementIntoSafeView(el: HTMLElement, instant: boolean): void {
  if (typeof window === 'undefined') return;
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return;

  // 1. Horizontal scroll inside shelf rails (e.g. .posterRail)
  let parent = el.parentElement;
  while (parent && parent !== document.body && parent !== document.documentElement) {
    const style = window.getComputedStyle(parent);
    if (
      (style.overflowX === 'auto' || style.overflowX === 'scroll') &&
      parent.scrollWidth > parent.clientWidth + 4
    ) {
      const pRect = parent.getBoundingClientRect();
      const padX = 28;
      if (rect.left < pRect.left + padX) {
        parent.scrollBy({
          left: rect.left - (pRect.left + padX),
          behavior: instant ? 'auto' : 'smooth',
        });
      } else if (rect.right > pRect.right - padX) {
        parent.scrollBy({
          left: rect.right - (pRect.right - padX),
          behavior: instant ? 'auto' : 'smooth',
        });
      }
      break;
    }
    parent = parent.parentElement;
  }

  // 2. Vertical viewport scroll keeping focused item clear of sticky top HUD & bottom command bar
  const inNav = Boolean(el.closest('[data-focus-scope="nav"]'));
  if (inNav) return;

  const viewH = window.innerHeight || 820;
  const safeTop = TOP_SAFE_MARGIN;
  const safeBottom = Math.max(safeTop + 80, viewH - BOTTOM_SAFE_MARGIN);

  if (rect.top < safeTop) {
    const delta = rect.top - safeTop - 20;
    if (typeof window.scrollBy === 'function') {
      try {
        window.scrollBy({ top: delta, behavior: instant ? 'auto' : 'smooth' });
      } catch {
        // jsdom fallback
      }
    }
  } else if (rect.bottom > safeBottom) {
    const delta = rect.bottom - safeBottom + 24;
    if (typeof window.scrollBy === 'function') {
      try {
        window.scrollBy({ top: delta, behavior: instant ? 'auto' : 'smooth' });
      } catch {
        // jsdom fallback
      }
    }
  }
}

export function focusElementSafely(
  el: HTMLElement | null,
  markGamepad = true,
  instantScroll = false
): boolean {
  if (!el || !document.contains(el) || !isElementVisible(el)) return false;
  el.focus({ preventScroll: true });
  if (markGamepad) {
    setGamepadFocusVisual(el);
  }
  scrollElementIntoSafeView(el, instantScroll);
  return true;
}

function hasUsableLayoutRects(elements: HTMLElement[]): boolean {
  return elements.some((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 || r.height > 0;
  });
}

function intervalGap(aStart: number, aEnd: number, bStart: number, bEnd: number): number {
  if (bStart >= aEnd) return bStart - aEnd;
  if (aStart >= bEnd) return aStart - bEnd;
  return 0; // intervals overlap!
}

function intervalOverlap(aStart: number, aEnd: number, bStart: number, bEnd: number): number {
  return Math.max(0, Math.min(aEnd, bEnd) - Math.max(aStart, bStart));
}

/**
 * Console-grade edge-to-edge, row-aware 2D spatial candidate selector.
 * - Left/Right strongly lock to the same visual row/shelf so focus never jumps randomly vertically.
 * - Up/Down measure true edge-to-edge gaps and horizontal overlap (0 perp penalty when aligned),
 *   making uneven hero buttons, shelves, and wide console cards feel completely predictable.
 */
function pickConsoleCandidate(
  current: HTMLElement,
  candidates: HTMLElement[],
  direction: SpatialDirection
): HTMLElement | null {
  const cur = current.getBoundingClientRect();
  const curCx = cur.left + cur.width / 2;
  const curCy = cur.top + cur.height / 2;

  const isHorizontal = direction === 'left' || direction === 'right';
  const sameRowCandidates: Array<{ el: HTMLElement; score: number }> = [];
  const generalCandidates: Array<{ el: HTMLElement; score: number }> = [];

  for (const cand of candidates) {
    if (cand === current) continue;
    const r = cand.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) continue;

    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;

    if (isHorizontal) {
      const centerAdvance = direction === 'right' ? cx - curCx : curCx - cx;
      if (centerAdvance <= 8) continue;

      const edgeGap =
        direction === 'right' ? Math.max(0, r.left - cur.right) : Math.max(0, cur.left - r.right);
      const overlapY = intervalOverlap(cur.top, cur.bottom, r.top, r.bottom);
      const perpGap = intervalGap(cur.top, cur.bottom, r.top, r.bottom);
      const rowHeight = Math.max(cur.height, r.height, 32);

      // Same visual row / shelf check
      if (overlapY > 4 || Math.abs(cy - curCy) <= rowHeight * 0.65) {
        const score = edgeGap + centerAdvance * 0.2 + Math.abs(cy - curCy) * 0.45;
        sameRowCandidates.push({ el: cand, score });
      } else if (perpGap < 110) {
        const score = edgeGap + perpGap * 4.5 + centerAdvance * 0.25;
        generalCandidates.push({ el: cand, score });
      }
    } else {
      const centerAdvance = direction === 'down' ? cy - curCy : curCy - cy;
      if (centerAdvance <= 8) continue;

      // Require meaningful vertical separation (don't pick a sibling on the exact same row)
      const edgeGap =
        direction === 'down' ? Math.max(0, r.top - cur.bottom) : Math.max(0, cur.top - r.bottom);
      const overlapY = intervalOverlap(cur.top, cur.bottom, r.top, r.bottom);
      if (overlapY > Math.min(cur.height, r.height) * 0.65) continue;

      const overlapX = intervalOverlap(cur.left, cur.right, r.left, r.right);
      const perpGap = intervalGap(cur.left, cur.right, r.left, r.right);
      const centerDriftX = Math.abs(cx - curCx);

      // Strongly reward elements in the immediately adjacent row that overlap horizontally
      const alignBonus = overlapX > 0 ? -Math.min(overlapX, 60) * 0.15 : 0;
      const score = edgeGap * 1.45 + perpGap * 2.4 + centerDriftX * 0.12 + alignBonus;
      generalCandidates.push({ el: cand, score });
    }
  }

  const pool = isHorizontal && sameRowCandidates.length > 0 ? sameRowCandidates : generalCandidates;
  if (pool.length === 0) return null;
  pool.sort((a, b) => a.score - b.score);
  return pool[0]?.el ?? null;
}

function adjustRangeInput(input: HTMLInputElement, deltaSign: 1 | -1): boolean {
  const min = input.min !== '' ? Number.parseFloat(input.min) : 0;
  const max = input.max !== '' ? Number.parseFloat(input.max) : 100;
  const step =
    input.step && input.step !== 'any' ? Number.parseFloat(input.step) : (max - min) / 20;
  const current = Number.parseFloat(input.value || String(min));
  const next = Math.max(min, Math.min(max, Number((current + step * deltaSign).toFixed(4))));
  if (next === current) return true;

  const nativeSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
  if (nativeSetter) {
    nativeSetter.call(input, String(next));
  } else {
    input.value = String(next);
  }
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
}

export class SpatialFocusManager {
  private readonly modalReturnStack: Array<{ element: HTMLElement | null; focusId: string | null }> =
    [];
  private readonly sectionLastFocusId = new Map<string, string>();
  private lastMainElement: HTMLElement | null = null;

  rememberSectionFocus(sectionKey: string): void {
    const active = document.activeElement as HTMLElement | null;
    const id = active?.getAttribute('data-focus-id');
    if (id && active?.closest('[data-focus-scope="main"]')) {
      this.sectionLastFocusId.set(sectionKey, id);
    }
  }

  focusSectionEntry(sectionKey: string, markGamepad = false): boolean {
    const mainRoot =
      document.querySelector<HTMLElement>('[data-focus-scope="main"]') ?? document.body;
    const rememberedId = this.sectionLastFocusId.get(sectionKey);
    if (rememberedId) {
      const remembered = mainRoot.querySelector<HTMLElement>(
        `[data-focus-id="${CSS.escape(rememberedId)}"]`
      );
      if (focusElementSafely(remembered, markGamepad, true)) {
        this.lastMainElement = remembered;
        return true;
      }
    }
    const preferred = mainRoot.querySelector<HTMLElement>('[data-focus-default="true"]');
    if (focusElementSafely(preferred, markGamepad, true)) {
      this.lastMainElement = preferred;
      return true;
    }
    const first = collectFocusables(mainRoot)[0] ?? null;
    if (focusElementSafely(first, markGamepad, true)) {
      this.lastMainElement = first;
      return true;
    }
    return false;
  }

  focusNavActive(markGamepad = true): boolean {
    const navRoot = document.querySelector<HTMLElement>('[data-focus-scope="nav"]');
    if (!navRoot) return false;
    const target =
      navRoot.querySelector<HTMLElement>('[aria-current="page"]') ??
      collectFocusables(navRoot)[0] ??
      null;
    return focusElementSafely(target, markGamepad, true);
  }

  pushModalFocus(modalRoot: HTMLElement | null): void {
    const active = document.activeElement as HTMLElement | null;
    this.modalReturnStack.push({
      element: active,
      focusId: active?.getAttribute('data-focus-id') ?? null,
    });
    if (!modalRoot) return;
    const preferred = modalRoot.querySelector<HTMLElement>('[data-focus-default="true"]');
    if (focusElementSafely(preferred, true, true)) return;
    const first = collectFocusables(modalRoot)[0] ?? null;
    focusElementSafely(first, true, true);
  }

  popModalFocus(): void {
    const prev = this.modalReturnStack.pop();
    if (!prev) return;
    if (prev.element && focusElementSafely(prev.element, true, true)) return;
    if (prev.focusId) {
      const byId = document.querySelector<HTMLElement>(
        `[data-focus-id="${CSS.escape(prev.focusId)}"]`
      );
      if (focusElementSafely(byId, true, true)) return;
    }
    const mainRoot =
      document.querySelector<HTMLElement>('[data-focus-scope="main"]') ?? document.body;
    focusElementSafely(collectFocusables(mainRoot)[0] ?? null, true, true);
  }

  move(direction: SpatialDirection, repeated = false): HTMLElement | null {
    // 1. Modal focus trap
    const modalRoot = getActiveModalRoot();
    if (modalRoot) {
      const modalItems = collectFocusables(modalRoot);
      if (modalItems.length === 0) return null;
      const cur = document.activeElement as HTMLElement | null;
      if (!cur || !modalItems.includes(cur)) {
        const first =
          modalRoot.querySelector<HTMLElement>('[data-focus-default="true"]') ?? modalItems[0]!;
        focusElementSafely(first, true, repeated);
        return first;
      }
      if (hasUsableLayoutRects(modalItems)) {
        const best = pickConsoleCandidate(cur, modalItems, direction);
        if (best) {
          focusElementSafely(best, true, repeated);
          return best;
        }
      }
      const idx = modalItems.indexOf(cur);
      const delta = direction === 'down' || direction === 'right' ? 1 : -1;
      const wrapped = modalItems[(idx + delta + modalItems.length) % modalItems.length]!;
      focusElementSafely(wrapped, true, repeated);
      return wrapped;
    }

    const navRoot = document.querySelector<HTMLElement>('[data-focus-scope="nav"]');
    const mainRoot =
      document.querySelector<HTMLElement>('[data-focus-scope="main"]') ?? document.body;
    const current = document.activeElement as HTMLElement | null;

    // Handle range slider left/right natively!
    if (
      current instanceof HTMLInputElement &&
      current.type === 'range' &&
      (direction === 'left' || direction === 'right')
    ) {
      adjustRangeInput(current, direction === 'right' ? 1 : -1);
      return current;
    }

    const navItems = navRoot ? collectFocusables(navRoot) : [];
    const mainItems = collectFocusables(mainRoot);

    // 2. Currently in top navigation bar (`nav` zone)
    if (current && navRoot?.contains(current) && navItems.includes(current)) {
      if (direction === 'left' || direction === 'right') {
        const idx = navItems.indexOf(current);
        const nextIdx =
          direction === 'right'
            ? Math.min(navItems.length - 1, idx + 1)
            : Math.max(0, idx - 1);
        const target = navItems[nextIdx]!;
        focusElementSafely(target, true, repeated);
        return target;
      }
      if (direction === 'down' && mainItems.length > 0) {
        if (this.lastMainElement && mainItems.includes(this.lastMainElement)) {
          focusElementSafely(this.lastMainElement, true, repeated);
          return this.lastMainElement;
        }
        const preferred =
          mainRoot.querySelector<HTMLElement>('[data-focus-default="true"]') ?? mainItems[0]!;
        this.lastMainElement = preferred;
        focusElementSafely(preferred, true, repeated);
        return preferred;
      }
      return current;
    }

    // 3. Currently in `main` content zone (or unfocused body)
    if (mainItems.length === 0) {
      if (navItems.length > 0) {
        focusElementSafely(navItems[0]!, true, repeated);
        return navItems[0]!;
      }
      return null;
    }

    if (!current || !mainRoot.contains(current) || !mainItems.includes(current)) {
      const target =
        mainRoot.querySelector<HTMLElement>('[data-focus-default="true"]') ?? mainItems[0]!;
      this.lastMainElement = target;
      focusElementSafely(target, true, repeated);
      return target;
    }

    this.lastMainElement = current;

    if (hasUsableLayoutRects(mainItems)) {
      const best = pickConsoleCandidate(current, mainItems, direction);
      if (best) {
        this.lastMainElement = best;
        focusElementSafely(best, true, repeated);
        return best;
      }

      // Pressing UP from top row of main transitions smoothly into active nav tab!
      if (direction === 'up' && navItems.length > 0) {
        this.focusNavActive(true);
        return document.activeElement as HTMLElement | null;
      }

      // Pressing DOWN at bottom row scrolls any remaining footer info into view cleanly
      if (direction === 'down' && typeof window.scrollBy === 'function') {
        try {
          window.scrollBy({ top: 220, behavior: repeated ? 'auto' : 'smooth' });
        } catch {
          // ignore in jsdom
        }
      }
      return current;
    }

    // Deterministic fallback for headless/jsdom environments with zero-sized bounding boxes
    const idx = mainItems.indexOf(current);
    const delta = direction === 'down' || direction === 'right' ? 1 : -1;
    const nextIdx = (idx + delta + mainItems.length) % mainItems.length;
    const next = mainItems[nextIdx]!;
    this.lastMainElement = next;
    focusElementSafely(next, true, repeated);
    return next;
  }

  jumpPage(deltaItems: number): HTMLElement | null {
    const modalRoot = getActiveModalRoot();
    const root =
      modalRoot ??
      document.querySelector<HTMLElement>('[data-focus-scope="main"]') ??
      document.body;
    const list = collectFocusables(root);
    if (list.length === 0) return null;
    const current = document.activeElement as HTMLElement | null;
    const idx = current ? list.indexOf(current) : 0;
    const nextIdx = Math.max(0, Math.min(list.length - 1, (idx < 0 ? 0 : idx) + deltaItems));
    const target = list[nextIdx]!;
    focusElementSafely(target, true, false);
    return target;
  }

  activateFocused(): boolean {
    const active = document.activeElement as HTMLElement | null;
    if (!active || active === document.body) {
      const mainRoot =
        document.querySelector<HTMLElement>('[data-focus-scope="main"]') ?? document.body;
      const fallback =
        mainRoot.querySelector<HTMLElement>('[data-focus-default="true"]') ??
        collectFocusables(mainRoot)[0] ??
        null;
      if (fallback) {
        focusElementSafely(fallback, true, false);
        fallback.click();
        return true;
      }
      return false;
    }

    active.setAttribute('data-gamepad-pressed', 'true');
    window.setTimeout(() => active.removeAttribute('data-gamepad-pressed'), 120);

    // If a 1-stop focus card container is focused, invoke its designated primary action button
    if (active.getAttribute('data-focus-card') === 'true' && active.tagName !== 'BUTTON') {
      const primary = active.querySelector<HTMLElement>('[data-gamepad-primary="true"]');
      if (primary) {
        primary.click();
        return true;
      }
    }

    if (active instanceof HTMLInputElement && active.type === 'checkbox') {
      active.click();
      return true;
    }
    if (active instanceof HTMLSelectElement) {
      const next = (active.selectedIndex + 1) % Math.max(1, active.options.length);
      active.selectedIndex = next;
      active.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    }
    active.click();
    return true;
  }
}

export const globalFocusManager = new SpatialFocusManager();
