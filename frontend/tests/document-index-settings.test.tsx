import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const calls: any[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "get_document_index_settings") return false;
  },
}));
mock.module("@/components/ui/switch", () => ({
  Switch: ({ onCheckedChange, ...props }: any) => (
    <input
      type="checkbox"
      {...props}
      onChange={(e: any) => onCheckedChange(e.target.checked)}
    />
  ),
}));
const { DocumentIndexSettings } =
  await import("../src/components/DocumentIndexSettings");
test("native owner prepares prerequisites before enabling document indexing", async () => {
  let root: any;
  await act(async () => {
    root = create(<DocumentIndexSettings />);
  });
  const toggle = () =>
    root.root.findByProps({ "aria-label": "Index document attachments" });
  expect(toggle().props.checked).toBe(false);
  await act(async () => toggle().props.onCheckedChange(true));
  expect(calls).toContainEqual([
    "save_document_index_settings",
    { enabled: true },
  ]);
  expect(toggle().props.checked).toBe(true);
  await act(async () => root.unmount());
});
