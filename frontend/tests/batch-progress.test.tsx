import React from "react";
import { act, create, type ReactTestRenderer } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const events=new EventTarget();(globalThis as any).window={addEventListener:events.addEventListener.bind(events),removeEventListener:events.removeEventListener.bind(events)};
mock.module("@tauri-apps/api/core", () => ({
  invoke: async () => ({
    running: true,
    options: { reindex: true },
    entries: [
      { meetingId: "a", stage: "indexing for search", error: null },
      { meetingId: "b", stage: "queued", error: null },
    ],
  }),
}));
mock.module("@/components/Sidebar/SidebarProvider", () => ({
  useSidebar: () => ({
    meetings: [
      { id: "a", title: "Budget" },
      { id: "b", title: "Planning" },
    ],
  }),
}));
const { BatchProgress } =
  await import("../src/components/meetings/BatchProgress");
test("persistent popup displays active operation and expands queued meetings", async () => {
  let view: ReactTestRenderer;
  await act(async () => {
    view = create(<BatchProgress embedded/>);
  });
  try {
    expect(JSON.stringify(view!.toJSON())).not.toContain("Batch running");
    expect(view!.root.findByProps({"aria-label":"Batch progress"}).props.className).not.toContain("rounded-xl");
    expect(JSON.stringify(view!.toJSON())).toContain(
      "Budget — indexing for search",
    );
    expect(view!.root.findAllByType("li").length).toBe(0);
    await act(async () => view!.root.findAllByType("button").find(b=>b.props["aria-expanded"]!==undefined)!.props.onClick());
    expect(view!.root.findAllByType("li").length).toBe(2);
    expect(JSON.stringify(view!.toJSON())).toContain("Planning");
    expect(JSON.stringify(view!.toJSON())).toContain("Reindex");
  } finally {
    await act(async () => view!.unmount());
  }
});
