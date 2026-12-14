import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
(globalThis as any).window = new EventTarget();
const calls: any[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    return {
      mode: args.mode,
      hits: [
        {
          id: "frame",
          kind: "video",
          text: "doorbell frame",
          time: 12.5,
          score: 0.8,
        },
        {
          id: "pic",
          kind: "image",
          text: "doorbell picture",
          time: 10,
          score: 0.9,
        },
      ],
    };
  },
}));
mock.module("@/components/SearchVideoPreview", () => ({
  SearchVideoPreview: () => <span data-preview="video" />,
}));
mock.module("@/components/SearchImagePreview", () => ({
  SearchImagePreview: () => <span data-preview="image" />,
}));
mock.module("next/link", () => ({
  default: ({ children, ...props }: any) => <a {...props}>{children}</a>,
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...props }: any) => (
    <button {...props}>{children}</button>
  ),
}));
mock.module("@/lib/transcript-editor", () => ({
  TRANSCRIPT_CHANGED: "transcript",
  INDEX_CHANGED: "index",
  ANNOTATIONS_CHANGED: "marks",
  loadDocument: async () => ({ revision: 1, basis: "", lines: [] }),
  findMatches: () => [],
  saveEdit: async () => {},
  replaceMatches: () => "",
  announceTranscriptChange: () => {},
}));
const { MeetingSearchPanel } =
  await import("../src/components/meeting/MeetingSearchPanel");
test("meeting mode changes reach native search and visual results link to exact times", async () => {
  let root: any;
  await act(async () => {
    root = create(<MeetingSearchPanel meetingId="only-this-meeting" />);
  });
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Search this transcript" })
      .props.onChange({ target: { value: "doorbell" } }),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(calls.at(-1)[1]).toEqual({
    meetingId: "only-this-meeting",
    query: "doorbell",
    mode: "hybrid",
  });
  expect(root.root.findAllByType("a").map((n: any) => n.props.href)).toContain(
    "/meeting-details?id=only-this-meeting&play=1&ts=12.5",
  );
  expect(root.root.findAllByType("a").map((n: any) => n.props.href)).toContain(
    "/meeting-details?id=only-this-meeting&image=pic&ts=10",
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes("Keyword"))
      .props.onClick(),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(calls.at(-1)[1].mode).toBe("keyword");
  await act(async () => root.unmount());
});

test("new queries clear old results immediately and reset the scroll position",async()=>{
 let root:any;const list={scrollTop:0};await act(async()=>{root=create(<MeetingSearchPanel meetingId="m"/>,{createNodeMock:element=>element.type==='ol'?list:null})});
 const input=()=>root.root.findByProps({'aria-label':'Search this transcript'});
 await act(async()=>input().props.onChange({target:{value:'google'}}));await act(async()=>{await new Promise(r=>setTimeout(r,280))});expect(root.root.findAllByType('a').length).toBeGreaterThan(0);
 list.scrollTop=900;await act(async()=>input().props.onChange({target:{value:'doorbell'}}));expect(list.scrollTop).toBe(0);expect(root.root.findAllByType('a')).toHaveLength(0);expect(root.root.findByType('ol').props['aria-busy']).toBe(true);
 await act(async()=>{await new Promise(r=>setTimeout(r,280))});expect(root.root.findByType('ol').props['aria-busy']).toBe(false);await act(async()=>root.unmount());
});
