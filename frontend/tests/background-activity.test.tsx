import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const events = new EventTarget();
(globalThis as any).window = {
  addEventListener: events.addEventListener.bind(events),
  removeEventListener: events.removeEventListener.bind(events),
};
const calls: any[] = [];
mock.module("../src/components/meetings/BatchProgress",()=>({BatchProgress:()=>null}));
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "get_background_activity")
      return [
        {
          id: "work",
          label: "Video",
          status: "running",
          stage: "Frame 4",
          progress: 40,
        },
        {
          id: "import:1",
          label: "Queued import",
          status: "queued",
          stage: "Queued",
          progress: null,
        },
      ];
  },
}));
mock.module("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
mock.module("sonner", () => ({ toast: { info: () => {}, error: () => {} } }));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
const { BackgroundActivity } =
  await import("../src/components/BackgroundActivity");
test("expanded right activity panel shows progress/queue controls; minimizing does not cancel", async () => {
  let root: any;
  await act(async () => {
    root = create(<BackgroundActivity />);
  });
  await act(async () => {
    events.dispatchEvent(new Event("open-background-activity"));
  });
  expect(
    root.root.findByProps({ "aria-label": "Background processes" }),
  ).toBeDefined();
  await act(async()=>root.root.findByProps({"aria-label":"Background processes"}).findAllByType("button").find((b:any)=>b.props.children==="Clear finished").props.onClick());
  expect(calls.some(([name])=>name==="clear_background_activity")).toBe(true);
  expect(
    root.root.findByProps({ "aria-label": "Video progress" }).props[
      "aria-valuenow"
    ],
  ).toBe(40);
  await act(async () =>
    root.root.findAllByProps({ "aria-label": "Pause all" })[0].props.onClick(),
  );
  expect(calls).toContainEqual([
    "control_background_activity",
    { id: null, action: "pause" },
  ]);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Minimize background processes" })
      .props.onClick(),
  );
  expect(
    root.root.findAllByProps({ "aria-label": "Background processes" }),
  ).toHaveLength(0);
  expect(
    calls.filter(
      ([name, args]) =>
        name === "control_background_activity" && args.action === "cancel",
    ),
  ).toHaveLength(0);
  expect(
    root.root.findByProps({ "aria-label": "Video current progress" }).props[
      "aria-valuenow"
    ],
  ).toBe(40);
  await act(async () => {
    events.dispatchEvent(new Event("open-background-activity"));
  });
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Hide background processes" })
      .props.onClick(),
  );
  expect(
    root.root.findAllByProps({ "aria-label": "Background processes" }),
  ).toHaveLength(0);
  expect(
    calls.filter(
      ([name, args]) =>
        name === "control_background_activity" && args.action === "cancel",
    ),
  ).toHaveLength(0);
  await act(async () => root.unmount());
});
