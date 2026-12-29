/** Scrolling by hand, for browsers without `touch-action: pan-x` (iOS 12):
 *  there a control has to keep the whole gesture to itself or give it up at
 *  the first movement, before its direction is known. */
export const NATIVE_PAN = typeof CSS !== "undefined" && CSS.supports("touch-action", "pan-x");

export type Axis = "x" | "y";
let glide = 0;

/** The nearest ancestor that scrolls along `axis`. */
function scroller(el: HTMLElement, axis: Axis): HTMLElement | null {
  for (let p = el.parentElement; p; p = p.parentElement) {
    const more = axis === "x" ? p.scrollWidth - p.clientWidth : p.scrollHeight - p.clientHeight;
    const style = getComputedStyle(p);
    if (more > 1 && /auto|scroll/.test(axis === "x" ? style.overflowX : style.overflowY)) return p;
  }
  return null;
}

/** Stop a list that still rolls. */
export function stopPan(): void {
  cancelAnimationFrame(glide);
}

/** Scroll what contains `el` with the finger; `end` lets it roll out. */
export function pan(el: HTMLElement, axis: Axis): { move(px: number): void; end(): void } {
  const box = scroller(el, axis);
  const by = (px: number) => {
    if (box) box[axis === "x" ? "scrollLeft" : "scrollTop"] -= px;
  };
  let speed = 0; // px per ms
  let at = Date.now();
  return {
    move(px) {
      const now = Date.now();
      speed = 0.6 * speed + (0.4 * px) / Math.max(1, now - at);
      at = now;
      by(px);
    },
    end() {
      if (Date.now() - at > 80) return;
      let last = Date.now();
      const roll = () => {
        const now = Date.now();
        by(speed * (now - last));
        speed *= Math.pow(0.997, now - last);
        last = now;
        if (Math.abs(speed) > 0.02) glide = requestAnimationFrame(roll);
      };
      glide = requestAnimationFrame(roll);
    },
  };
}
