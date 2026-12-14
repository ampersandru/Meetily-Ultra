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
  try { return JSON.parse(localStorage.getItem(key) || "[]"); }
  catch { return []; }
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
