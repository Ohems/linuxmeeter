/** What iOS 12 (the last one for an iPhone 6) lacks and this page needs. The
 *  syntax and the CSS are taken care of by vite.phone.config.ts.
 *
 *  Tested with WebKitGTK 2.24, the same engine generation as iOS 12.
 */
const root = document.documentElement;

/** A browser from before 2019: also spare its processor (see PhoneApp). */
export const LEGACY = !("PointerEvent" in window);

if (LEGACY) pointerEvents();
if (!("replaceAll" in String.prototype)) builtins();
if (!("ResizeObserver" in window)) resizeObserver();
if (!hasFlexGap()) root.classList.add("nogap");

/** Newer methods Svelte or this page calls; a check of the built script against
 *  this list is part of testing (CLAUDE.md, "Phone page"). */
function builtins(): void {
  const add = (proto: object, name: string, value: unknown) => {
    if (!(name in proto)) Object.defineProperty(proto, name, { value, writable: true, configurable: true });
  };
  add(String.prototype, "replaceAll", function (this: string, find: string, by: string) {
    return this.split(find).join(by);
  });
  add(Array.prototype, "at", function (this: unknown[], i: number) {
    return this[i < 0 ? this.length + i : i];
  });
}

/** `CSS.supports("gap")` is true for grids alone, so measure. */
function hasFlexGap(): boolean {
  const box = document.createElement("div");
  box.style.cssText = "display:flex;flex-direction:column;row-gap:1px;position:absolute";
  box.appendChild(document.createElement("div"));
  box.appendChild(document.createElement("div"));
  root.appendChild(box);
  const ok = box.scrollHeight === 1;
  box.remove();
  return ok;
}

/** Pointer events made from touches: one finger per control, several controls
 *  at once. An element that captures the pointer gets the drag, and the page
 *  does not scroll meanwhile (iOS 12 has no `touch-action: none`). */
function pointerEvents(): void {
  interface Finger {
    target: Element;
    captured: boolean;
  }
  const fingers = new Map<number, Finger>();
  let lastTap = { at: 0, x: 0, y: 0, target: null as Element | null };

  const proto = Element.prototype;
  proto.setPointerCapture = function (id) {
    const f = fingers.get(id);
    if (f) f.captured = true;
  };
  proto.releasePointerCapture = () => {};
  proto.hasPointerCapture = (id) => !!fingers.get(id)?.captured;

  const fire = (type: string, t: Touch, target: Element) => {
    const e = new MouseEvent(type, {
      bubbles: true,
      cancelable: true,
      view: window,
      clientX: t.clientX,
      clientY: t.clientY,
      button: 0,
      buttons: type === "pointerup" ? 0 : 1,
    });
    Object.defineProperties(e, { pointerId: { value: t.identifier }, pointerType: { value: "touch" }, isPrimary: { value: true } });
    target.dispatchEvent(e);
  };

  const each = (e: TouchEvent, run: (t: Touch, f: Finger) => void) => {
    for (const t of Array.from(e.changedTouches)) {
      const f = fingers.get(t.identifier);
      if (f) run(t, f);
    }
  };

  const options = { passive: false, capture: true };
  document.addEventListener(
    "touchstart",
    (e) => {
      for (const t of Array.from(e.changedTouches)) {
        if (!(t.target instanceof Element)) continue;
        fingers.set(t.identifier, { target: t.target, captured: false });
        fire("pointerdown", t, t.target);
      }
    },
    options,
  );
  document.addEventListener(
    "touchmove",
    (e) => {
      if (Array.from(e.changedTouches).some((t) => fingers.get(t.identifier)?.captured) && e.cancelable) e.preventDefault();
      each(e, (t, f) => fire("pointermove", t, f.target));
    },
    options,
  );
  document.addEventListener(
    "touchend",
    (e) =>
      each(e, (t, f) => {
        fingers.delete(t.identifier);
        fire("pointerup", t, f.target);
        // No double-click from fingers either.
        const now = Date.now();
        const again =
          f.captured && f.target === lastTap.target && now - lastTap.at < 350 && Math.hypot(t.clientX - lastTap.x, t.clientY - lastTap.y) < 24;
        if (again) fire("dblclick", t, f.target);
        lastTap = { at: again ? 0 : now, x: t.clientX, y: t.clientY, target: f.target };
      }),
    options,
  );
  document.addEventListener(
    "touchcancel",
    (e) =>
      each(e, (t, f) => {
        fingers.delete(t.identifier);
        fire("pointercancel", t, f.target);
      }),
    options,
  );
}

/** Sizes here change with the orientation, the theme and the channels, never
 *  every frame: looking twice a second is enough. */
function resizeObserver(): void {
  const all = new Set<Polled>();
  class Polled {
    #sizes = new Map<Element, string>();
    #cb: ResizeObserverCallback;
    constructor(cb: ResizeObserverCallback) {
      this.#cb = cb;
    }
    observe(el: Element): void {
      this.#sizes.set(el, "");
      all.add(this);
      requestAnimationFrame(() => this.look());
    }
    unobserve(el: Element): void {
      this.#sizes.delete(el);
      if (this.#sizes.size === 0) all.delete(this);
    }
    disconnect(): void {
      this.#sizes.clear();
      all.delete(this);
    }
    look(): void {
      const entries: ResizeObserverEntry[] = [];
      this.#sizes.forEach((was, target) => {
        const size = `${target.clientWidth}x${target.clientHeight}`;
        if (size === was) return;
        this.#sizes.set(target, size);
        entries.push({ target, contentRect: target.getBoundingClientRect() } as ResizeObserverEntry);
      });
      if (entries.length) this.#cb(entries, this as unknown as ResizeObserver);
    }
  }
  const lookAll = () => {
    if (!document.hidden) new Set(all).forEach((o) => o.look());
  };
  setInterval(lookAll, 500);
  window.addEventListener("resize", () => requestAnimationFrame(lookAll));
  (window as unknown as { ResizeObserver: unknown }).ResizeObserver = Polled;
}
