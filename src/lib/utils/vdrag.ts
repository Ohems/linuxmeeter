import { NATIVE_PAN, pan, stopPan, type Axis } from "./pan";

/** The universal continuous-control grammar (Svelte action):
 * drag / Shift = 10× fine / Esc = cancel / double-click = reset /
 * wheel steps (Shift = fine). Values are normalized 0..1; components map to
 * their own ranges.
 *
 * A finger has to move along the control first: across it, the gesture
 * scrolls the page and the value stays.
 */
export interface VDragOptions {
  get(): number;
  set(v: number): void;
  /** Direction of the control: up (default) or to the right is more. */
  axis?: Axis;
  /** Pixels of travel covering the full 0..1 range (read live per event). */
  pixels: () => number;
  /** Normalized value applied on double-click. */
  reset(): number;
  /** Normalized step per wheel notch. */
  wheelStep: number;
  /** Optional: map a pointerdown to a jump-to position (fader track click). */
  jump?(e: PointerEvent, el: HTMLElement): number;
  onStart?(): void;
  onEnd?(): void;
}

const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
/** How far a finger goes before its direction counts. */
const SLOP = 8;

/** The step a wheel event asks of the control under the pointer: 1, -1, or 0 for a
 *  sideways gesture, which scrolls. Shift (fine) may turn the wheel sideways. */
export function wheelStep(e: Pick<WheelEvent, "deltaX" | "deltaY" | "shiftKey">): -1 | 0 | 1 {
  const sideways = Math.abs(e.deltaX) >= Math.abs(e.deltaY);
  const delta = !sideways ? e.deltaY : e.shiftKey ? e.deltaX : 0;
  return delta === 0 ? 0 : delta < 0 ? 1 : -1;
}

/** What a finger that moved this far along / across a control wants. */
export function intent(along: number, across: number): "wait" | "drag" | "scroll" {
  if (Math.hypot(along, across) < SLOP) return "wait";
  return Math.abs(along) > 1.3 * Math.abs(across) ? "drag" : "scroll";
}

export function vdrag(el: HTMLElement, opts: VDragOptions): { destroy(): void } {
  const axis = opts.axis ?? "y";
  /** Travel towards "more". */
  const along = (e: PointerEvent) => (axis === "y" ? -e.clientY : e.clientX);
  const across = (e: PointerEvent) => (axis === "y" ? e.clientX : e.clientY);

  let mode: "idle" | "wait" | "drag" | "scroll" = "idle";
  let startVal = 0;
  let val = 0;
  let from = { along: 0, across: 0 };
  let last = { along: 0, across: 0 };
  let scroll: ReturnType<typeof pan> | null = null;

  const begin = () => {
    mode = "drag";
    startVal = val = opts.get();
    el.classList.add("dragging");
    opts.onStart?.();
  };

  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    stopPan();
    el.setPointerCapture(e.pointerId);
    from = last = { along: along(e), across: across(e) };
    if (e.pointerType === "touch") {
      mode = "wait";
      return;
    }
    begin();
    if (opts.jump) {
      val = clamp01(opts.jump(e, el));
      opts.set(val);
    }
  };

  const move = (e: PointerEvent) => {
    if (mode === "idle") return;
    const now = { along: along(e), across: across(e) };
    if (mode === "wait") {
      const want = intent(now.along - from.along, now.across - from.across);
      if (want === "wait") return;
      if (want === "drag") begin();
      else {
        mode = "scroll";
        if (!NATIVE_PAN) scroll = pan(el, axis === "y" ? "x" : "y");
      }
      last = now;
      return;
    }
    if (mode === "scroll") scroll?.move(now.across - last.across);
    else {
      const fine = e.shiftKey ? 0.1 : 1;
      val = clamp01(val + ((now.along - last.along) / opts.pixels()) * fine);
      opts.set(val);
    }
    last = now;
  };

  const up = () => {
    const was = mode;
    mode = "idle";
    if (was === "scroll") scroll?.end();
    scroll = null;
    if (was !== "drag") return;
    el.classList.remove("dragging");
    opts.onEnd?.();
  };

  const key = (e: KeyboardEvent) => {
    if (mode === "drag" && e.key === "Escape") {
      mode = "idle";
      el.classList.remove("dragging");
      opts.set(startVal);
      opts.onEnd?.();
    }
  };

  const dbl = () => opts.set(clamp01(opts.reset()));

  const wheel = (e: WheelEvent) => {
    const dir = wheelStep(e);
    if (dir === 0) return;
    e.preventDefault();
    const step = e.shiftKey ? opts.wheelStep / 5 : opts.wheelStep;
    opts.set(clamp01(opts.get() + dir * step));
  };

  el.addEventListener("pointerdown", down);
  el.addEventListener("pointermove", move);
  el.addEventListener("pointerup", up);
  el.addEventListener("pointercancel", up);
  el.addEventListener("dblclick", dbl);
  el.addEventListener("wheel", wheel, { passive: false });
  window.addEventListener("keydown", key);

  return {
    destroy() {
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeEventListener("dblclick", dbl);
      el.removeEventListener("wheel", wheel);
      window.removeEventListener("keydown", key);
    },
  };
}
