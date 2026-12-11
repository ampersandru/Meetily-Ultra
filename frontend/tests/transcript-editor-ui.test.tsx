import React from "react";
import { act, create, type ReactTestRenderer } from "react-test-renderer";
import { afterEach, expect, mock, test } from "bun:test";
const calls: any[] = [];
const doc = {
  revision: 3,
  basis: "current",
  canUndo: true,
  canRedo: false,
  annotations: [],
  lines: [
    {
      id: "a",
      transcript: "Hello world",
      speaker: "You",
      audioStartTime: 0,
      audioEndTime: 10,
    },
    {
      id: "b",
      transcript: "Hello again",
      speaker: "Guest",
      audioStartTime: 10,
      audioEndTime: 20,
    },
  ],
};
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "edit_transcript" && args.edit.kind === "edit")
      return {
        ...doc,
        lines: doc.lines.map((l) =>
          l.id === args.edit.id ? { ...l, transcript: args.edit.text } : l,
        ),
      };
    return doc;
  },
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
const { TranscriptEditor } = await import(
  "../src/components/meeting/TranscriptEditor"
);
(globalThis as any).window = { confirm: () => true };
let root: ReactTestRenderer;
afterEach(async () => {
  await act(async () => root?.unmount());
  calls.length = 0;
});
const mount = async () => {
  await act(async () => {
    root = create(
      <TranscriptEditor
        meetingId="m"
        onChanged={async () => {}}
        onClose={() => {}}
      />,
    );
  });
};
test("saving a segment supplies the meeting revision and snapshot token", async () => {
  await mount();
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Edit")!
      .props.onClick(),
  );
  await act(async () =>
    root.root
      .findByType("textarea")
      .props.onChange({ target: { value: "Corrected" } }),
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Save text")!
      .props.onClick(),
  );
  expect(calls).toContainEqual([
    "edit_transcript",
    {
      meetingId: "m",
      revision: 3,
      expected: "current",
      edit: { kind: "edit", id: "a", text: "Corrected" },
    },
  ]);
});
test("replace all submits canonical before/after rows as one undoable action", async () => {
  await mount();
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Find in transcript" })
      .props.onChange({ target: { value: "Hello" } }),
  );
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Replacement text" })
      .props.onChange({ target: { value: "Hi" } }),
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Replace all")!
      .props.onClick(),
  );
  expect(calls.at(-1)[1].edit).toEqual({
    kind: "replace",
    changes: [
      { id: "a", before: "Hello world", after: "Hi world" },
      { id: "b", before: "Hello again", after: "Hi again" },
    ],
  });
});
test("highlight uses selected canonical text and a stable transcript row", async () => {
  await mount();
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Edit")!
      .props.onClick(),
  );
  await act(async () =>
    root.root.findByType("textarea").props.onSelect({
      currentTarget: { selectionStart: 0, selectionEnd: 5 },
    }),
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Highlight selection")!
      .props.onClick(),
  );
  expect(calls.at(-1)[1].edit.annotation).toMatchObject({
    transcriptId: "a",
    kind: "highlight",
    quote: "Hello",
    color: "yellow",
  });
});

test("annotation-only saves do not invalidate translated views", async () => {
  let changed: boolean | undefined;
  await act(async () => {
    root = create(
      <TranscriptEditor
        meetingId="m"
        onChanged={async (value) => {
          changed = value;
        }}
        onClose={() => {}}
      />,
    );
  });
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((b) => b.props.children === "Bookmark")!
      .props.onClick(),
  );
  expect(changed).toBe(false);
});
