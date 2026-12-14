import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
const calls: any[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    return [
      {
        title: "Budget.pdf",
        text: "Page 2: budget",
        href: "/groups?id=g&attachment=file",
        kind: "attachment",
      },
    ];
  },
}));
mock.module("next/link", () => ({
  default: ({ children, ...props }: any) => <a {...props}>{children}</a>,
}));
const { GroupSearch } = await import("../src/components/groups/GroupSearch");
test("group search forwards scope/mode and shows document locations", async () => {
  let root: any;
  await act(async () => {
    root = create(<GroupSearch groupId="g" />);
  });
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Search group meetings and attachments" })
      .props.onChange({ target: { value: "budget" } }),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(calls.at(-1)).toEqual([
    "search_group_content",
    { groupId: "g", query: "budget", mode: "hybrid" },
  ]);
  expect(root.root.findAllByType("a")[0].props.href).toContain(
    "attachment=file",
  );
  await act(async () =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes("Semantic"))
      .props.onClick(),
  );
  await act(async () => {
    await new Promise((r) => setTimeout(r, 280));
  });
  expect(calls.at(-1)[1].mode).toBe("semantic");
  await act(async () => root.unmount());
});
