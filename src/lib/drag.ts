type Handlers = {
  /** What is under the pointer; false when there is nothing to drag. */
  start(target: Element, x: number, y: number): boolean;
  move(x: number, y: number): void;
  end(dropped: boolean): void;
};

const HOLD = 400;
const EDGE = 64;

/**
 * Dragging inside a scrolling element: at once with a mouse, after a long press
 * with a finger, so that an ordinary swipe still scrolls. Inside [data-grip] a
 * finger needs no long press; give such a handle `touch-action: none`.
 */
export const dragging = (on: Handlers) => (node: HTMLElement) => {
  let pointer: number | null = null;
  let active = false;
  let finger = false;
  /** A finger outside a handle: wait for a long press. */
  let touch = false;
  let target: Element;
  let from = { x: 0, y: 0 };
  let at = from;
  let hold = 0;
  let frame = 0;

  function begin() {
    if (!on.start(target, at.x, at.y)) return stop(false);
    active = true;
    if (finger) navigator.vibrate?.(15);
    on.move(at.x, at.y);
    frame = requestAnimationFrame(scroll);
  }
  function scroll() {
    const r = node.getBoundingClientRect();
    const speed = Math.max(0, EDGE - (r.bottom - at.y)) - Math.max(0, EDGE - (at.y - r.top));
    const before = node.scrollTop;
    node.scrollTop += Math.max(-EDGE, Math.min(EDGE, speed)) / 5;
    if (node.scrollTop !== before) on.move(at.x, at.y);
    frame = requestAnimationFrame(scroll);
  }
  function stop(dropped: boolean) {
    pointer = null;
    clearTimeout(hold);
    cancelAnimationFrame(frame);
    for (const [name, f] of outer) window.removeEventListener(name, f as EventListener);
    if (!active) return;
    active = false;
    // The release must not also press the button under the pointer.
    const swallow = (e: Event) => (e.preventDefault(), e.stopPropagation());
    window.addEventListener("click", swallow, true);
    setTimeout(() => window.removeEventListener("click", swallow, true), 100);
    on.end(dropped);
  }

  const outer = [
    ["pointermove", (e: PointerEvent) => {
      if (e.pointerId !== pointer) return;
      at = { x: e.clientX, y: e.clientY };
      if (active) return on.move(at.x, at.y);
      const far = Math.hypot(at.x - from.x, at.y - from.y);
      if (touch && far > 10) stop(false);
      else if (!touch && far > 6) begin();
    }],
    ["pointerup", (e: PointerEvent) => e.pointerId === pointer && stop(true)],
    ["pointercancel", (e: PointerEvent) => e.pointerId === pointer && stop(false)],
    ["keydown", (e: KeyboardEvent) => e.key === "Escape" && stop(false)],
    ["blur", () => stop(false)],
  ] as const;

  function down(e: PointerEvent) {
    if (pointer !== null || e.button !== 0) return;
    [pointer, finger, target] = [e.pointerId, e.pointerType !== "mouse", e.target as Element];
    touch = finger && !target.closest("[data-grip]");
    from = at = { x: e.clientX, y: e.clientY };
    for (const [name, f] of outer) window.addEventListener(name, f as EventListener);
    if (touch) hold = window.setTimeout(begin, HOLD);
  }
  // Once something is held, the finger moves it instead of the page.
  const touchmove = (e: TouchEvent) => active && e.preventDefault();
  const menu = (e: Event) => finger && pointer !== null && e.preventDefault();

  node.addEventListener("pointerdown", down);
  node.addEventListener("touchmove", touchmove, { passive: false });
  node.addEventListener("contextmenu", menu);
  return () => {
    stop(false);
    node.removeEventListener("pointerdown", down);
    node.removeEventListener("touchmove", touchmove);
    node.removeEventListener("contextmenu", menu);
  };
};
