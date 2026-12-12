import React from "react";
import { act, create } from "react-test-renderer";
import { test, expect, mock } from "bun:test";
const calls: any[] = [];
let prefs = { beta: false, checkAtStartup: false, autoInstallIdle: false };
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "check_ultra_updates") {
      if (args.preferences) prefs = args.preferences;
      return {
        preferences: prefs,
        installedVersion: "0.4.1",
        release: {
          version: "0.4.2",
          notes: "Release changes",
          page: "https://github.com/ampersandru/Meetily-Ultra/releases",
        },
        history: [{ version: "v0.4.1", notes: "Current release" }],
      };
    }
    if (name === "download_ultra_update") return "verified.exe";
  },
}));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...props }: any) => (
    <button {...props}>{children}</button>
  ),
}));
const { UltraUpdateSettings } = await import(
  "../src/components/UltraUpdateSettings"
);
test("update preferences save natively, notes render, and installation requires a verified download", async () => {
  let root: any;
  await act(async () => {
    root = create(<UltraUpdateSettings />);
  });
  const button = (text: string) =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes(text));
  expect(button("Install verified update")).toBeUndefined();
  expect(root.root.findAllByType("details").length).toBeGreaterThan(0);
  await act(async () =>
    root.root
      .findByType("select")
      .props.onChange({ target: { value: "beta" } }),
  );
  expect(prefs.beta).toBe(true);
  await act(async () =>
    root.root
      .findAllByType("input")[1]
      .props.onChange({ target: { checked: true } }),
  );
  expect(prefs.autoInstallIdle).toBe(true);
  await act(async () => button("Download update").props.onClick());
  expect(button("Install verified update")).toBeDefined();
  await act(async () => button("Install verified update").props.onClick());
  expect(calls.some(([name]) => name === "install_ultra_update")).toBe(true);
  await act(async () => root.unmount());
});
