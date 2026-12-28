import type { AppRoute, StripState } from "../types";

export const filters = ["All", "Open", "Saved", "Shared", "Off route"] as const;
export type AppFilter = (typeof filters)[number];

function normalized(name: string) {
  return name.trim().replace(/\s+/g, " ").toLowerCase();
}

// Only group names for discovery. The exact PipeWire name remains the routing key.
export function appRows(apps: AppRoute[], strips: (Pick<StripState, "id" | "label"> & { online?: boolean })[]) {
  const names = new Map<string, number>();
  for (const app of apps) {
    const key = normalized(app.name);
    names.set(key, (names.get(key) ?? 0) + 1);
  }
  return apps.map((app) => {
    const similar = (names.get(normalized(app.name)) ?? 0) > 1;
    const saved = app.strip !== null;
    const destination = strips.find((strip) => strip.id === app.strip);
    const missing = saved && (!destination || destination.online === false);
    const mismatch = app.playing && saved && app.streams !== undefined &&
      app.onStrip !== undefined && app.onStrip < app.streams;
    const matches: Record<AppFilter, boolean> = {
      All: true, Open: app.playing, Saved: saved,
      Shared: similar || (app.streams ?? 0) > 1,
      "Off route": mismatch || missing,
    };
    return { app, similar, missing, mismatch, matches,
      search: normalized([app.name, ...app.targets, destination?.label ?? ""].join(" ")) };
  }).sort((a, b) => Number(b.app.playing) - Number(a.app.playing) ||
    normalized(a.app.name).localeCompare(normalized(b.app.name)) || a.app.name.localeCompare(b.app.name));
}

export function stripOption(strip: Pick<StripState, "id" | "label">, strips: Pick<StripState, "id" | "label">[]) {
  return strips.some((s) => s.id !== strip.id && s.label === strip.label)
    ? strip.label + " · #" + strip.id : strip.label;
}

export function filterRows(rows: ReturnType<typeof appRows>, query: string, filter: AppFilter) {
  const text = normalized(query);
  return rows.filter((row) => row.matches[filter] && row.search.includes(text));
}
