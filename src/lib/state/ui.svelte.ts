import type { BusId } from "../types";
import { ipc, type SettingChange, type UiSettings } from "../ipc";
import { themeOf, type ThemeId } from "../themes";
import { setVu } from "./meters";

/** Last theme, so the window opens in it instead of flashing the standard one. */
const CACHE = "lm-theme";
function cached(): string | null {
  try {
    return localStorage.getItem(CACHE);
  } catch {
    return null;
  }
}

/** Transient UI state that isn't mixer state (open panels, etc.). */

class UiStore {
  appsOpen = $state(false);
  /** Strip id whose EQ panel is open, or null. */
  eqStrip = $state<number | null>(null);
  /** A bus whose output EQ panel is open, or null. */
  eqBus = $state<BusId | null>(null);
  /** Strip id whose Dynamics (gate/comp) panel is open, or null. */
  dynStrip = $state<number | null>(null);
  /** Settings panel (notifications, global shortcuts). */
  settingsOpen = $state(false);
  /** FX panel (inserts, FX rack, FX buses) — currently a pure UI mock. */
  fxOpen = $state(false);
  /** The app's settings; change them with `set`. */
  settings = $state<UiSettings>({
    theme: "standard",
    notifications: true,
    micTone: true,
    sharedAppRules: false,
    channelSelectors: true,
    autostart: false,
    version: "",
  });
  /** Look of the window. Follows `settings.theme`. */
  theme = $state<ThemeId>("standard");

  constructor() {
    this.applyTheme(cached());
  }

  applyTheme(id: string | null): void {
    const theme = themeOf(id);
    // Before the components that read colours from it are rebuilt.
    document.documentElement.dataset.theme = theme.id;
    setVu(theme.display === "vu");
    this.theme = theme.id;
    try {
      localStorage.setItem(CACHE, theme.id);
    } catch {
      // Only costs a flash of the standard theme at the next start.
    }
  }

  /** Load the settings and follow changes, also those made elsewhere (a phone, the PC, an import). */
  init(): () => void {
    const off = ipc.onUiSettings((s) => this.#take(s));
    void ipc.getUiSettings().then((s) => this.#take(s));
    return off;
  }

  #take(s: UiSettings): void {
    this.settings = s;
    if (s.theme !== this.theme) this.applyTheme(s.theme);
  }

  set(change: SettingChange): void {
    this.#take({ ...this.settings, ...change });
    void ipc.setUiSetting(change);
  }
}

export const ui = new UiStore();
