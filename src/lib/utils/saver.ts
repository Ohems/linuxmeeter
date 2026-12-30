/** The phone page's screen saver: what can be worked out without a screen. */
export const LOOKS = ["standby", "focus", "shade"] as const;
export type Look = (typeof LOOKS)[number];

/** Seconds without a touch until it starts. */
export const DELAYS = [30, 60, 120, 300, 600, 1800] as const;

/** How much of its light the standby look keeps. */
export const LIGHTS = [0.25, 0.4, 0.7] as const;

export interface SaverSettings {
  on: boolean;
  look: Look;
  delay: number;
  light: number;
}
export const SAVER_DEFAULTS: SaverSettings = { on: false, look: "standby", delay: 120, light: 0.4 };

/** What this phone stored, with anything unknown replaced by the default. */
export function readSaver(stored: string | null): SaverSettings {
  let s: Partial<Record<keyof SaverSettings, unknown>> = {};
  try {
    s = JSON.parse(stored ?? "{}") ?? {};
  } catch {
    // Damaged: the defaults.
  }
  return {
    on: s.on === true,
    look: LOOKS.find((l) => l === s.look) ?? SAVER_DEFAULTS.look,
    delay: DELAYS.find((d) => d === s.delay) ?? SAVER_DEFAULTS.delay,
    light: LIGHTS.find((l) => l === s.light) ?? SAVER_DEFAULTS.light,
  };
}

/** Where the picture sits, px: a step of at most 2 px a minute, round in 24. */
export function shift(ms: number): [number, number] {
  const a = ((Math.floor(ms / 60_000) % 24) / 24) * 2 * Math.PI;
  return [Math.round(6 * Math.sin(a)), Math.round(3 * Math.sin(2 * a))];
}

/** Green and turquoise look far brighter than amber at the same value. */
export function standbyLight(light: number, theme: string): number {
  return theme === "phosphor" || theme === "silver" ? light * 0.85 : light;
}

/** Width of the wandering shadow and its left edge, as parts of the screen.
 *  It crosses once in five minutes, from outside to outside. */
export const SHADE_WIDTH = 0.6;
export function shadeAt(ms: number): number {
  return ((ms % 300_000) / 300_000) * (1 + SHADE_WIDTH) - SHADE_WIDTH;
}
