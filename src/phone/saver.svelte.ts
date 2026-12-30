/** The screen saver's settings and state. They belong to this phone, not to the
 *  computer: only this phone knows whether its screen can burn in. */
import { readSaver, type SaverSettings } from "../lib/utils/saver";

const KEY = "lm-saver";
/** A waking tap ends before anything below it can be touched. */
const GUARD_MS = 400;

function stored(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

class Saver {
  settings = $state<SaverSettings>(readSaver(stored()));
  /** The saver is showing. */
  running = $state(false);
  /** Touches are kept from the mixer: while it shows and until the waking tap is over. */
  shield = $state(false);
  /** The standby look has replaced the mixer's (it comes in through black). */
  standby = $state(false);
  #last = Date.now();
  #fingers = 0;
  #guard: ReturnType<typeof setTimeout> | undefined;

  set(change: Partial<SaverSettings>): void {
    this.settings = { ...this.settings, ...change };
    this.#last = Date.now();
    if (!this.settings.on) this.wake();
    try {
      localStorage.setItem(KEY, JSON.stringify(this.settings));
    } catch {
      // Then it lasts until the page is closed.
    }
  }

  /** The button in the bar: on starts it right away, so one sees what it does. */
  toggle(): void {
    this.set({ on: !this.settings.on });
    if (this.settings.on) this.start();
  }

  start(): void {
    clearTimeout(this.#guard);
    this.running = this.shield = true;
  }

  wake(): void {
    this.#last = Date.now();
    if (!this.running) return;
    this.running = false;
    this.#guard = setTimeout(() => (this.shield = false), GUARD_MS);
  }

  /** Start it after `delay` seconds without a touch. */
  watch(): () => void {
    const used = (e: Event) => {
      this.#last = Date.now();
      if ("touches" in e) this.#fingers = (e as TouchEvent).touches.length;
    };
    const types = ["touchstart", "touchmove", "touchend", "touchcancel", "pointerdown", "pointermove", "wheel", "keydown", "input", "change"];
    const options = { capture: true, passive: true };
    for (const t of types) window.addEventListener(t, used, options);
    const shown = () => {
      if (document.hidden) this.#fingers = 0;
      else this.wake();
    };
    document.addEventListener("visibilitychange", shown);
    const timer = setInterval(() => {
      const { on, delay } = this.settings;
      if (on && !this.running && !this.#fingers && Date.now() - this.#last >= delay * 1000) this.start();
    }, 1000);
    return () => {
      for (const t of types) window.removeEventListener(t, used, options);
      document.removeEventListener("visibilitychange", shown);
      clearInterval(timer);
    };
  }
}

export const saver = new Saver();
