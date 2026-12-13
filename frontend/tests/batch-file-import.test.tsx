import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const calls: any[] = [];
let selection = ["first.wav"];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "select_import_files") return selection;
    if (name === "select_import_folder") return ["nested/third.mp4"];
    return undefined;
  },
}));
mock.module("sonner", () => ({
  toast: { error: () => {}, success: () => {} },
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
const { BatchFileImport } =
  await import("../src/components/ImportAudio/BatchFileImport");
test("selections accumulate across folders; queue starts only on Import with chosen post-processing", async () => {
  let root: any,
    closed = false;
  const options = {
    provider: "cohere",
    model: "nano-Q8_0",
    diarize: true,
    language: null,
  };
  await act(async () => {
    root = create(
      <BatchFileImport
        options={options}
        onQueued={() => {
          closed = true;
        }}
      />,
    );
  });
  const button = (label: string) =>
    root.root
      .findAllByType("button")
      .find((b: any) => b.props.children === label)!;
  await act(async () => button("Select files").props.onClick());
  selection = ["second.wav"];
  await act(async () => button("Select files").props.onClick());
  await act(async () => button("Select folders").props.onClick());
  expect(calls.some(([name]) => name === "start_import_queue")).toBe(false);
  expect(closed).toBe(false);
  await act(async () =>
    root.root
      .findAllByType("input")
      .forEach((node: any) =>
        node.props.onChange({ target: { checked: true } }),
      ),
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find(
        (b: any) =>
          Array.isArray(b.props.children) && b.props.children[0] === "Import ",
      )!
      .props.onClick(),
  );
  expect(calls).toContainEqual([
    "start_import_queue",
    {
      paths: ["first.wav", "second.wav", "nested/third.mp4"],
      options: {
        ...options,
        summary: true,
        reindex: true,
        indexVideoFrames: true,
        useFileDate: true,
      },
      retry: false,
    },
  ]);
  expect(closed).toBe(true);
  await act(async () => root.unmount());
});

test("video option is last and choices survive remount", async () => {
  const storage = new Map<string, string>();
  (globalThis as any).localStorage = {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  };
  let root: any;
  await act(async () => {
    root = create(<BatchFileImport options={{}} onQueued={() => {}} />);
  });
  expect(root.root.findAllByType("label").at(-1).children.join(" ")).toContain(
    "Index video frames",
  );
  await act(async () =>
    root.root
      .findAllByType("input")[0]
      .props.onChange({ target: { checked: true } }),
  );
  await act(async () => root.unmount());
  await act(async () => {
    root = create(<BatchFileImport options={{}} onQueued={() => {}} />);
  });
  expect(root.root.findAllByType("input")[0].props.checked).toBe(true);
  await act(async () => root.unmount());
});
