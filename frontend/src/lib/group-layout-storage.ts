import {librarySession} from './library-session';
import {connectionScope,serverApi,type ServerGroup} from './server-api';
import { load } from "@tauri-apps/plugin-store";

// Explicit disk saves survive WebView profile changes and application restarts.
// Serialize writes so an older resize cannot finish after the final layout.
let pending: Promise<unknown> = Promise.resolve();
const DEFAULT_LAYOUT_PREF = 'api/v1/workspace/preferences/group-default-layout';
const store = () => load("group-layouts.json", { autoSave: false, defaults: {} });

interface DefaultLayoutDoc {
  data: { layout?: unknown } | null;
  revision: number;
}

function assertSessionScope(expectedScope: string) {
  const current = librarySession();
  if (!current || connectionScope(current) !== expectedScope) {
    throw new Error('Server account session changed before group layout could be saved.');
  }
  return current;
}

export async function readGroupLayout(key: string): Promise<unknown> {
  await pending.catch(() => {});
  const session = librarySession();
  if (session) {
    const id = key.replace('meetily:group-layout:', '');
    const group = await serverApi.request<ServerGroup>(session, `api/v1/groups/${encodeURIComponent(id)}`);
    assertSessionScope(connectionScope(session));
    if (group.metadata?.layout !== undefined && group.metadata?.layout !== null) {
      return group.metadata.layout;
    }
    assertSessionScope(connectionScope(session));
    const pref = await serverApi.request<DefaultLayoutDoc>(session, DEFAULT_LAYOUT_PREF);
    assertSessionScope(connectionScope(session));
    return pref?.data?.layout ?? [];
  }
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
  const session = librarySession();
  if (session) {
    const scope = connectionScope(session);
    const id = key.replace('meetily:group-layout:', '');
    const next = pending.catch(() => {}).then(async () => {
      const active = assertSessionScope(scope);
      const g = await serverApi.request<ServerGroup>(active, `api/v1/groups/${encodeURIComponent(id)}`);
      assertSessionScope(scope);
      await serverApi.request(active, `api/v1/groups/${encodeURIComponent(id)}`, 'PUT', {
        name: g.name,
        metadata: { ...g.metadata, layout },
      });
    });
    pending = next;
    return next;
  }
  const next = pending.catch(() => {}).then(async () => {
    const disk = await store();
    await disk.set(key, layout);
    await disk.save();
  });
  pending = next;
  return next;
}

export function saveDefaultGroupLayout(layout: unknown, groupIds: string[], applyToExisting: boolean): Promise<void> {
  const session = librarySession();
  if (session) {
    const scope = connectionScope(session);
    const next = pending.catch(() => {}).then(async () => {
      const active = assertSessionScope(scope);
      const pref = await serverApi.request<DefaultLayoutDoc>(active, DEFAULT_LAYOUT_PREF);
      assertSessionScope(scope);
      await serverApi.request(active, 'api/v1/group-layout/default', 'POST', {
        revision: pref?.revision ?? 0, layout, applyToExisting,
      });
    });
    pending = next;
    return next;
  }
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
