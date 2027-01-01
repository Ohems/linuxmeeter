/** Window chrome helpers — no-ops outside Tauri so the browser mock works. */
import { IS_TAURI } from "./ipc";

async function win() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

/** Compositor-native move — correct on both Wayland (xdg-toplevel) and X11. */
export async function startDragging(): Promise<void> {
  if (IS_TAURI) await (await win()).startDragging();
}

export async function minimize(): Promise<void> {
  if (IS_TAURI) await (await win()).minimize();
}

export async function toggleMaximize(): Promise<void> {
  if (IS_TAURI) await (await win()).toggleMaximize();
}

export async function close(): Promise<void> {
  if (IS_TAURI) await (await win()).close();
}

/** The strips and buses need this much room. The window takes that size unless
 *  the user chose another (`window_size.rs`). */
export async function fitWindow(width: number, height: number): Promise<void> {
  if (!IS_TAURI) return;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("fit_window", { width: Math.round(width), height: Math.round(height) });
}

/** Forget the user's size and fit the strips again. */
export async function resetWindowSize(): Promise<void> {
  if (!IS_TAURI) return;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("reset_window_size");
}

export interface WindowState {
  maximized: boolean;
  /** The size follows the strips and buses. */
  fitted: boolean;
}

/** Calls back now and whenever the state changes; returns unsubscribe. */
export function onWindowState(cb: (s: WindowState) => void): () => void {
  if (!IS_TAURI) return () => {};
  const un = import("@tauri-apps/api/event").then(async ({ listen }) => {
    const off = await listen<WindowState>("window_state", (ev) => cb(ev.payload));
    const { invoke } = await import("@tauri-apps/api/core");
    cb(await invoke<WindowState>("get_window_state"));
    return off;
  });
  return () => void un.then((f) => f());
}
