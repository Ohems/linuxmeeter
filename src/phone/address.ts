/** Staying paired: the key is in this page's address, and so is the computer.
 *  The router may give the computer another address one day, so where the phone
 *  can look up the computer's own name (every iPhone, many Androids), the page
 *  is better opened under that name before it goes to the home screen.
 */
import { pairingKey } from "../lib/phoneIpc";

const nav = navigator as Navigator & { standalone?: boolean };
/** Only iOS has the property at all. */
export const IOS = nav.standalone !== undefined;
/** Opened from the home screen, without the browser around it. */
export const FROM_HOME_SCREEN =
  nav.standalone === true || ["fullscreen", "standalone"].some((m) => matchMedia(`(display-mode: ${m})`).matches);

export function openUnder(name: string): void {
  location.replace(`http://${name}:${location.port}/?k=${encodeURIComponent(pairingKey())}`);
}

/** Does this phone find the computer under `name`? */
export function reachable(name: string): Promise<boolean> {
  return new Promise((resolve) => {
    const img = new Image();
    const done = (ok: boolean) => {
      clearTimeout(timer);
      resolve(ok);
    };
    const timer = setTimeout(() => done(false), 6000);
    img.onload = () => done(true);
    img.onerror = () => done(false);
    img.src = `http://${name}:${location.port}/icon.png?${Date.now()}`;
  });
}

/** Android browsers name the shortcut and pick its icon from this. On iOS the
 *  meta tags do it, and iOS 12 restarts pages that have a manifest whenever
 *  they come back to the front. */
export function linkManifest(): void {
  if (IOS || !pairingKey()) return;
  const link = document.createElement("link");
  link.rel = "manifest";
  link.href = `/manifest.webmanifest?k=${encodeURIComponent(pairingKey())}`;
  document.head.appendChild(link);
}
