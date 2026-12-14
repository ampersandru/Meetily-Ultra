import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const calls: any[] = [];
let rows = [
  {
    id: "direct",
    groupId: "g",
    meetingId: null,
    filename: "Budget.pdf",
    kind: "document",
    sizeBytes: 42,
    aiEnabled: true,
    status: "indexed",
    error: "Visual PDF pages indexed; text extraction failed",
  },
  {
    id: "inherited",
    groupId: null,
    meetingId: "m",
    meetingTitle: "Planning meeting",
    filename: "Slides.pptx",
    kind: "document",
    sizeBytes: 84,
    aiEnabled: true,
    status: "indexed",
  },
];
(globalThis as any).window = Object.assign(new EventTarget(),{ confirm: () => true });
mock.module("@tauri-apps/api/core", () => ({
  convertFileSrc: (v: string) => v,
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "list_attachments") return rows;
    if (name === "set_attachment_selection")
      rows = rows.map((r) =>
        args.ids.includes(r.id) ? { ...r, aiEnabled: args.included } : r,
      );
    if (name === "attachment_batch" && args.action === "delete")
      rows = rows.filter((r) => !args.ids.includes(r.id));
  },
}));
mock.module("next/navigation", () => ({
  useSearchParams: () => new URLSearchParams(),
}));
mock.module("next/link", () => ({
  default: ({ children, ...props }: any) => <a {...props}>{children}</a>,
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...props }: any) => (
    <button {...props}>{children}</button>
  ),
}));
mock.module("sonner", () => ({ toast: { success: () => {} } }));
const { AttachmentsPanel } = await import("../src/components/AttachmentsPanel");
test("group attachments start selected, inherited meetings link back, selection scopes AI and batch actions", async () => {
  let root: any;
  await act(async () => {
    root = create(<AttachmentsPanel groupId="g" />);
  });
  expect(root.root.findByProps({role:"status"}).children.join("")).toContain("Indexed with warning");
  expect(root.root.findByProps({role:"status"}).props.className).toContain("text-amber-600");
  expect(
    root.root.findByProps({ "aria-label": "Select all attachments" }).props
      .checked,
  ).toBe(true);
  expect(root.root.findAllByType("a")[0].props.href).toContain(
    "id=m&section=attachments",
  );
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Select Slides.pptx" })
      .props.onChange({ target: { checked: false } }),
  );
  expect(calls).toContainEqual([
    "set_attachment_selection",
    { groupId: "g", ids: ["inherited"], included: false },
  ]);
  const action = (text: string) =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes(text));
  await act(async () => action("Index").props.onClick());
  expect(calls).toContainEqual([
    "attachment_batch",
    { ids: ["direct"], action: "index" },
  ]);
  await act(async () => action("Delete").props.onClick());
  expect(calls).toContainEqual([
    "attachment_batch",
    { ids: ["direct"], action: "delete" },
  ]);
  await act(async () => root.unmount());
});
