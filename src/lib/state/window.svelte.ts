import { onWindowState } from "../window";

/** How the desktop window is sized right now. */
class WindowStore {
  maximized = $state(false);
  fitted = $state(true);

  init(): () => void {
    return onWindowState((s) => {
      this.maximized = s.maximized;
      this.fitted = s.fitted;
    });
  }
}

export const windowState = new WindowStore();
