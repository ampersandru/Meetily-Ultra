import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const calls: any[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    return name === "select_import_files"
      ? ["first.wav", "second.mp4"]
      : undefined;
  },
}));
mock.module("sonner", () => ({
  toast: { error: () => {}, success: () => {} },
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
const { BatchFileImport } = await import(
  "../src/components/ImportAudio/BatchFileImport"
);
test("multi-file selection submits exact selected options and closes only after acceptance", async () => {
  let closed = false;
  let root: any;
  const options = {
    provider: "cohere",
    model: "nano-Q8_0",
    diarize: false,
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
  await act(async () => root.root.findAllByType("button")[0].props.onClick());
  expect(closed).toBe(false);
  await act(async () => root.root.findAllByType("button")[1].props.onClick());
  expect(calls).toContainEqual([
    "start_import_queue",
    { paths: ["first.wav", "second.mp4"], options, retry: false },
  ]);
  expect(closed).toBe(true);
  await act(async () => root.unmount());
});
