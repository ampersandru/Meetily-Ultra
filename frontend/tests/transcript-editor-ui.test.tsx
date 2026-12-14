import React from "react";
import { act, create, type ReactTestRenderer } from "react-test-renderer";
import { afterEach, expect, mock, test } from "bun:test";
const calls: any[] = [];
const events = new EventTarget();
(globalThis as any).window = {
  confirm: () => true,
  addEventListener: events.addEventListener.bind(events),
  removeEventListener: events.removeEventListener.bind(events),
  dispatchEvent: events.dispatchEvent.bind(events),
  getSelection: () => ({ removeAllRanges() {}, isCollapsed: true }),
};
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
  convertFileSrc:(path:string)=>path,
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "cohere_get_available_models") return [];
    if (name === "search_meeting_transcript")
      return { mode: "keyword", hits: [] };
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
mock.module("sonner", () => ({ toast: { error: () => {}, info: () => {} } }));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
mock.module("next/link", () => ({
  default: ({ children, ...p }: any) => <a {...p}>{children}</a>,
}));
const { TranscriptEditor } = await import(
  "../src/components/meeting/TranscriptEditor"
);
const { MeetingSearchPanel } = await import(
  "../src/components/meeting/MeetingSearchPanel"
);
const { InlineTranscriptTools } = await import(
  "../src/components/meeting/InlineTranscriptTools"
);
let root: ReactTestRenderer;
afterEach(async () => {
  await act(async () => root?.unmount());
  calls.length = 0;
});
test("segment editor saves with concurrency tokens and does not contain find/replace", async () => {
  await act(async () => {
    root = create(
      <TranscriptEditor
        meetingId="m"
        onChanged={async () => {}}
        onClose={() => {}}
      />,
    );
  });
  expect(
    root.root.findAllByProps({ "aria-label": "Find in transcript" }),
  ).toHaveLength(0);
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
test("right-side Search owns literal replacements and undo", async () => {
  await act(async () => {
    root = create(<MeetingSearchPanel meetingId="m" />);
  });
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Search this transcript" })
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
  expect(
    calls.find(
      ([n, a]) => n === "edit_transcript" && a.edit.kind === "replace",
    )?.[1].edit.changes,
  ).toEqual([
    { id: "a", before: "Hello world", after: "Hi world" },
    { id: "b", before: "Hello again", after: "Hi again" },
  ]);
  expect(
    root.root.findAllByType("button").some((b) => b.props.children === "Undo"),
  ).toBe(true);
});
test("inline bookmark icon targets a canonical segment", async () => {
  let saved: any;
  await act(async () => {
    root = create(
      <InlineTranscriptTools
        id="a"
        text="Hello"
        onAnnotate={async (mark) => {
          saved = mark;
        }}
      >
        <p>Hello</p>
      </InlineTranscriptTools>,
    );
  });
  await act(async () =>
    root.root.findByProps({ "aria-label": "Bookmark segment" }).props.onClick(),
  );
  expect(saved).toMatchObject({
    transcriptId: "a",
    kind: "bookmark",
    quote: "",
    startOffset: null,
  });
  expect(saved.id).toBeTruthy();
});

test("filled bookmark icon removes the existing bookmark without disabling the button", async () => {
 let mark:any;
 await act(async()=>{root=create(<InlineTranscriptTools id="a" text="Hello" bookmarked onAnnotate={async m=>{mark=m;}}><p>Hello</p></InlineTranscriptTools>);});
 const button=root.root.findByProps({'aria-label':'Remove bookmark'});
 expect(button.props.disabled).toBe(false);
 await act(async()=>button.props.onClick());expect(mark.kind).toBe('bookmark');expect(mark.remove).toBe(true);expect(mark.transcriptId).toBe('a');
});
