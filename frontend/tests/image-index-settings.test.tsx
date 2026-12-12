import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const calls: string[] = [];
let reject = false;
let errors = 0;
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string) => {
    calls.push(name);
    if (name === "enable_image_embeddings" && reject)
      throw new Error("Server lacks image embedding support");
    return false;
  },
}));
mock.module("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
mock.module("sonner", () => ({
  toast: { success: () => {}, error: () => errors++ },
}));
mock.module("@/components/ui/switch", () => ({
  Switch: ({ checked, onCheckedChange, ...p }: any) => (
    <button {...p} onClick={() => onCheckedChange(!checked)} />
  ),
}));
const { ImageIndexSettings } = await import(
  "../src/components/ImageIndexSettings"
);
test("image opt-in uses native verified activation; failed remote probe never reports enabled", async () => {
  for (const provider of ["local", "remote"]) {
    let root: any;
    let refreshed = 0;
    reject = provider === "remote";
    errors = 0;
    calls.length = 0;
    await act(async () => {
      root = create(
        <ImageIndexSettings
          settings={{ provider, imageEmbeddingsEnabled: false } as any}
          onChanged={async () => {
            refreshed++;
          }}
        />,
      );
    });
    await act(async () => root.root.findByType("button").props.onClick());
    expect(calls).toContain("enable_image_embeddings");
    expect(calls).not.toContain("save_embedding_settings");
    expect(refreshed).toBe(provider === "local" ? 1 : 0);
    expect(errors).toBe(provider === "local" ? 0 : 1);
    if (provider === "remote")
      expect(JSON.stringify(root.toJSON())).toContain("sent to that server");
    await act(async () => root.unmount());
  }
});
