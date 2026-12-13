import React from "react";
import { act, create } from "react-test-renderer";
import { expect, test } from "bun:test";
const storage = new Map<string, string>();
(globalThis as any).localStorage = {
  getItem: (key: string) => storage.get(key) ?? null,
  setItem: (key: string, value: string) => storage.set(key, value),
};
(globalThis as any).ResizeObserver = class {
  observe() {}
  disconnect() {}
};
const { GroupLayout } = await import("../src/components/groups/GroupLayout");
const widgets = [
  { id: "a", title: "Alpha", content: <p>Alpha content</p> },
  { id: "b", title: "Beta", content: <p>Beta content</p> },
];
test("group layout persists reorder, width, collapse and visibility independently per group", async () => {
  let root: any;
  await act(async () => {
    root = create(<GroupLayout groupId="g" widgets={widgets} />);
  });
  const edit = () =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes("Edit layout"));
  await act(async () => edit().props.onClick());
  const data = new Map<string, string>();
  const transfer = {
    setData: (k: string, v: string) => data.set(k, v),
    getData: (k: string) => data.get(k),
  };
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Move Beta" })
      .props.onDragStart({ dataTransfer: transfer }),
  );
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Alpha layout box" })
      .props.onDrop({ preventDefault() {}, dataTransfer: transfer }),
  );
  expect(
    root.root.findAllByType("section").map((n: any) => n.props["aria-label"]),
  ).toEqual(["Beta layout box", "Alpha layout box"]);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Alpha width" })
      .props.onChange({ target: { value: "6" } }),
  );
  await act(async () =>
    root.root.findByProps({ "aria-label": "Collapse Alpha" }).props.onClick(),
  );
  await act(async () =>
    root.root.findByProps({ "aria-label": "Hide Beta" }).props.onClick(),
  );
  await act(async () => root.unmount());
  await act(async () => {
    root = create(<GroupLayout groupId="g" widgets={widgets} />);
  });
  expect(
    root.root.findAllByProps({ "aria-label": "Beta layout box" }),
  ).toHaveLength(0);
  expect(root.root.findByProps({ "aria-label": "Expand Alpha" })).toBeDefined();
  const saved = JSON.parse(storage.get("meetily:group-layout:g")!);
  expect(saved[0].id).toBe("b");
  expect(saved[1].columns).toBe(6);
  await act(async () => root.unmount());
  await act(async () => {
    root = create(<GroupLayout groupId="other" widgets={widgets} />);
  });
  expect(root.root.findAllByType("section")).toHaveLength(2);
  await act(async () => root.unmount());
});

test("following an attachment source reveals its hidden group widget", async () => {
  (globalThis as any).requestAnimationFrame = (callback: any) => {
    callback();
    return 1;
  };
  (globalThis as any).cancelAnimationFrame = () => {};
  (globalThis as any).document = {
    getElementById: () => ({ scrollIntoView() {} }),
  };
  storage.set(
    "meetily:group-layout:focus",
    JSON.stringify([
      { id: "a", columns: 12, hidden: true, collapsed: true },
      { id: "b", columns: 12 },
    ]),
  );
  let root: any;
  await act(async () => {
    root = create(
      <GroupLayout groupId="focus" widgets={widgets} focusId="a" />,
    );
  });
  expect(
    root.root.findAllByProps({ "aria-label": "Alpha layout box" }),
  ).toHaveLength(1);
  expect(
    root.root.findAllByProps({ "aria-label": "Collapse Alpha" }),
  ).toHaveLength(1);
  await act(async () => root.unmount());
});
