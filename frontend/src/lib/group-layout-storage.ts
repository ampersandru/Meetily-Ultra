import { load } from "@tauri-apps/plugin-store";

// Explicit disk saves survive WebView profile changes and application restarts.
// Serialize writes so an older resize cannot finish after the final layout.
let pending: Promise<unknown> = Promise.resolve();
const store = () => load("group-layouts.json", { autoSave: false, defaults: {} });
export async function readGroupLayout(key: string): Promise<unknown> {
  await pending.catch(() => {});
  const disk = await store();
  const saved = await disk.get(key);
  if (saved !== undefined && saved !== null) return saved;
  const legacy = legacyLayout(key);
  if (legacy !== null) return legacy;
  return (await disk.get("default-layout")) ?? [];
}
function legacyLayout(key: string): unknown {
  try { const value=localStorage.getItem(key); return value===null ? null : JSON.parse(value); }
  catch { return null; }
}
export function writeGroupLayout(key: string, layout: unknown): Promise<void> {
  const next = pending.catch(() => {}).then(async () => {
    const disk = await store();
    await disk.set(key, layout);
    await disk.save();
  });
  pending = next;
  return next;
}


export function saveDefaultGroupLayout(layout: unknown, groupIds: string[], applyToExisting: boolean): Promise<void> {
  const next = pending.catch(() => {}).then(async () => {
    const disk = await store();
    const previousDefault = (await disk.get("default-layout")) ?? [];
    // Snapshot existing groups before changing inheritance. Even never-opened
    // groups keep their previous default when the user chooses new groups only.
    for (const id of groupIds) {
      const key = `meetily:group-layout:${id}`;
      if (applyToExisting) await disk.set(key, layout);
      else if ((await disk.get(key)) == null) await disk.set(key, legacyLayout(key) ?? previousDefault);
    }
    await disk.set("default-layout", layout);
    await disk.save();
  });
  pending = next;
  return next;
}
