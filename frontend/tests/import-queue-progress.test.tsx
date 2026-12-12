import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const calls: string[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string) => {
    calls.push(name);
    return [
      { id: 1, title: "Done", status: "completed" },
      { id: 2, title: "Pending", status: "queued" },
      { id: 3, title: "Failed", status: "failed" },
    ];
  },
}));
mock.module("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
mock.module("next/link", () => ({
  default: ({ children, ...p }: any) => <a {...p}>{children}</a>,
}));
mock.module("@/lib/workspace-api", () => ({ announceChange: () => {} }));
mock.module("sonner", () => ({ toast: { error: () => {}, info: () => {} } }));
const { ImportQueueProgress } = await import(
  "../src/components/ImportAudio/ImportQueueProgress"
);
test("sidebar import status defaults collapsed and clearing completed preserves other jobs", async () => {
  let view: any;
  await act(async () => {
    view = create(<ImportQueueProgress />);
  });
  expect(view.root.findAllByType("details")[0].props.open).toBeUndefined();
  expect(view.root.findByType("aside").props.className).not.toContain("fixed");
  expect(view.root.findAllByType("li")).toHaveLength(3);
  await act(async () =>
    view.root
      .findAllByType("button")
      .find((b: any) => b.props.children === "Clear completed")
      .props.onClick(),
  );
  expect(calls).toContain("clear_completed_imports");
  expect(view.root.findAllByType("li")).toHaveLength(2);
  expect(JSON.stringify(view.toJSON())).toContain("Pending");
  expect(JSON.stringify(view.toJSON())).toContain("Failed");
  await act(async () => view.unmount());
});
