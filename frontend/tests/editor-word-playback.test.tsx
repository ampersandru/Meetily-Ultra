import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
mock.module("@tauri-apps/api/core", () => ({ invoke: async () => {} }));
(globalThis as any).window = { getSelection: () => ({ isCollapsed: true }) };
const { EditorPlaybackText } = await import(
  "../src/components/meeting/EditorPlaybackText"
);
test("inactive editor text seeks actual word seconds and preserves punctuation", async () => {
  let root: any;
  const sought: number[] = [];
  const line: any = {
    transcript: "Hello, world!",
    audioStartTime: 3,
    words: JSON.stringify([
      { text: "Hello", startTime: 3100, endTime: 3400 },
      { text: "world", startTime: 4500, endTime: 4900 },
    ]),
  };
  await act(async () => {
    root = create(
      <EditorPlaybackText line={line} onSeek={(t) => sought.push(t)} />,
    );
  });
  expect(
    root.root
      .findAllByType("button")
      .map((b: any) => b.props.children)
      .join(""),
  ).toBe("Hello, world!");
  await act(async () => root.root.findAllByType("button")[1].props.onClick());
  expect(sought).toEqual([4.5]);
  (window as any).getSelection = () => ({ isCollapsed: false });
  await act(async () => root.root.findAllByType("button")[0].props.onClick());
  expect(sought).toEqual([4.5]);
  await act(async () => root.unmount());
});
test("edited untimed text explicitly seeks segment start", async () => {
  (window as any).getSelection = () => ({ isCollapsed: true });
  let root: any;
  let time: number | undefined;
  await act(async () => {
    root = create(
      <EditorPlaybackText
        line={{ transcript: "New text", audioStartTime: 7, words: null } as any}
        onSeek={(t) => (time = t)}
      />,
    );
  });
  const button = root.root.findAllByType("button")[1];
  expect(button.props.title).toContain("segment start");
  await act(async () => button.props.onClick());
  expect(time).toBe(7);
  await act(async () => root.unmount());
});
