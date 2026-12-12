import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const calls: any[] = [];
const assets = {
  model: { installed: true, path: "managed/model.gguf", sizeBytes: 300000000 },
  projector: {
    installed: true,
    path: "managed/mmproj.gguf",
    sizeBytes: 555000000,
  },
};
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    return assets;
  },
}));
mock.module("sonner", () => ({ toast: { error: () => {} } }));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
const { EmbeddingModelAssets } = await import(
  "../src/components/EmbeddingModelAssets"
);
test("downloaded model and projector offer separate uninstall controls with fixed asset identifiers", async () => {
  let view: any,
    refreshed = 0;
  await act(async () => {
    view = create(
      <EmbeddingModelAssets
        settings={{ provider: "local" } as any}
        onChanged={async () => {
          refreshed++;
        }}
      />,
    );
  });
  await act(async () =>
    view.root
      .findAllByType("button")
      .find((b: any) => b.children.join("") === "Uninstall mmproj")
      .props.onClick(),
  );
  expect(calls).toContainEqual([
    "uninstall_embedding_asset",
    { asset: "projector" },
  ]);
  expect(refreshed).toBe(1);
  await act(async () =>
    view.root
      .findAllByType("button")
      .find((b: any) => b.children.join("") === "Uninstall model")
      .props.onClick(),
  );
  expect(calls).toContainEqual([
    "uninstall_embedding_asset",
    { asset: "model" },
  ]);
  expect(refreshed).toBe(2);
  await act(async () => view.unmount());
});
