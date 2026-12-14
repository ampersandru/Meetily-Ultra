import React from "react";
import { act, create, type ReactTestRenderer } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
import { remarkSourceCitations, sourceHref } from "../src/lib/chat-citations";
mock.module("next/link", () => ({
  default: ({ children, ...props }: any) => <a {...props}>{children}</a>,
}));
mock.module("@/components/ui/tooltip", () => ({
  Hint: ({ children }: any) => <>{children}</>,
}));
const data = new Map<string, string>();
Object.assign(globalThis, {
  window: {},
  sessionStorage: {
    getItem: (k: string) => data.get(k) || null,
    setItem: (k: string, v: string) => data.set(k, v),
  },
});
const { ChatThread } = await import("../src/components/chat/ChatThread");
test("citations transform prose only and validate numbers", () => {
  const tree: any = {
    type: "root",
    children: [
      {
        type: "paragraph",
        children: [
          { type: "text", value: "Fact [1, 2]. Unknown [99]." },
          { type: "inlineCode", value: "[1]" },
          {
            type: "link",
            url: "/existing",
            children: [{ type: "text", value: "[1]" }],
          },
        ],
      },
    ],
  };
  remarkSourceCitations({ count: 2 })(tree);
  expect(
    tree.children[0].children
      .filter((n: any) => n.url?.startsWith("#source"))
      .map((n: any) => n.url),
  ).toEqual(["#source=1", "#source=2"]);
  expect(JSON.stringify(tree)).toContain("Unknown [99]");
  expect(tree.children[0].children.at(-1).children[0].type).toBe("text");
  const href = sourceHref({
    meetingId: "m & 1",
    meetingTitle: "Budget",
    sourceType: "transcript",
    snippet: "fact",
    transcriptId: "row/7",
    audioStartTime: 125.5,
  });
  expect(href).toContain("t=row%2F7");
  expect(href).toContain("ts=125.5");
  expect(
    sourceHref({
      meetingId: "m",
      meetingTitle: "Title",
      sourceType: "summary",
      snippet: "",
    }),
  ).toContain("section=summary");
});
test("each answer retains its source, lists collapse, and new conversation resets history", async () => {
  const history: any[] = [];
  let count = 0;
  let view: ReactTestRenderer;
  await act(async () => {
    view = create(
      <ChatThread
        historyKey="citations-test"
        allowNewConversation
        ask={async (q, h) => {
          history.push(h);
          count++;
          return {
            answer: "A fact [1].",
            sources: [
              {
                meetingId: `m${count}`,
                meetingTitle: `Meeting ${count}`,
                sourceType: "transcript",
                snippet: "A fact",
                transcriptId: `row${count}`,
                audioStartTime: count,
              },
            ],
          };
        }}
      />,
    );
  });
  const send = async (text: string) => {
    await act(async () =>
      view!.root
        .findByType("textarea")
        .props.onChange({
          target: { value: text, style: {}, scrollHeight: 30 },
        }),
    );
    await act(async () =>
      view!.root.findByType("form").props.onSubmit({ preventDefault() {} }),
    );
  };
  try {
    await send("First?");
    await send("Second?");
    const citations = view!.root
      .findAllByType("a")
      .filter((n) => n.props["aria-label"]);
    expect(citations.map((n) => n.props.title)).toEqual([
      "Meeting 1",
      "Meeting 2",
    ]);
    expect(citations[0].props.href).toContain("t=row1");
    expect(
      view!.root.findAllByType("details").every((n) => !n.props.open),
    ).toBe(true);
    await act(async () =>
      view!.root
        .findAllByType("button")
        .find((n) => n.props.children === "New conversation")!
        .props.onClick(),
    );
    expect(view!.root.findAllByType("details")).toHaveLength(0);
    await send("Fresh?");
    expect(history.at(-1)).toEqual([]);
  } finally {
    await act(async () => view!.unmount());
  }
});

test("attachment citations link to their owning meeting or direct group",async()=>{
 const {sourceHref}=await import('../src/lib/chat-citations');
 const base={sourceType:'attachment',meetingTitle:'Budget.pdf',snippet:'Page 3',attachmentId:'file'};
 expect(sourceHref({...base,meetingId:'m'})).toBe('/meeting-details?id=m&attachment=file&section=attachments');
 expect(sourceHref({...base,meetingId:'m',attachmentChunkId:'page-3'})).toContain('&chunk=page-3');
 expect(sourceHref({...base,meetingId:'',groupId:'g'})).toBe('/groups?id=g&attachment=file&section=attachments');
});
