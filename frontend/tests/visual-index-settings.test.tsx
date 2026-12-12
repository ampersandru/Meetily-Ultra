import React from "react";
import { act, create } from "react-test-renderer";
import { expect, mock, test } from "bun:test";
mock.module("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
let settings = {
  videoEnabled: false,
  intervalSeconds: 3,
  skipSimilar: true,
  decodeDevice: "auto",
  gpuDevice: "",
  cpuFallback: true,
  ocrEnabled: false,
};
let installed = false;
const calls: any[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string, args: any) => {
    calls.push([name, args]);
    if (name === "get_visual_index_settings") return { ...settings };
    if (name === "visual_tool_status")
      return {
        ffmpegPath: "ffmpeg",
        ffmpegBundled: true,
        ocrInstalled: installed,
      };
    if (name === "download_ocr_models") {
      installed = true;
    }
    if (name === "save_visual_index_settings") {
      settings = { ...args.settings };
      if(settings.ocrEnabled)installed=true;
    }
    if (name === "uninstall_visual_tool") {
      installed = false;
      settings.ocrEnabled = false;
    }
  },
}));
mock.module("sonner", () => ({ toast: { error: () => {} } }));
mock.module("@/components/ui/button", () => ({
  Button: ({ children, ...p }: any) => <button {...p}>{children}</button>,
}));
mock.module("@/components/ui/switch", () => ({
  Switch: ({ onCheckedChange, ...p }: any) => (
    <button {...p} onClick={() => onCheckedChange(!p.checked)} />
  ),
}));
const { VisualIndexSettings } = await import(
  "../src/components/VisualIndexSettings"
);
test("video settings are independent from OCR; download gates activation and uninstall disables OCR", async () => {
  let root: any;
  await act(async () => {
    root = create(<VisualIndexSettings />);
  });
  const button = (text: string) =>
    root.root
      .findAllByType("button")
      .find((n: any) => n.children.includes(text));
  expect(
    root.root.findByProps({ "aria-label": "Enable OCR" }).props.disabled,
  ).toBe(false);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Index video frames" })
      .props.onCheckedChange(true),
  );
  expect(settings.videoEnabled).toBe(true);
  expect(settings.ocrEnabled).toBe(false);
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Video decoding device" })
      .props.onChange({ target: { value: "cpu" } }),
  );
  await act(async () => button("Save video/OCR settings").props.onClick());
  expect(settings.decodeDevice).toBe("cpu");
  await act(async () =>
    root.root
      .findByProps({ "aria-label": "Enable OCR" })
      .props.onCheckedChange(true),
  );
  expect(settings.ocrEnabled).toBe(true);
  expect(button("Download OCR models")).toBeUndefined();
  await act(async () => button("Uninstall OCR models").props.onClick());
  expect(settings.ocrEnabled).toBe(false);
  expect(settings.videoEnabled).toBe(true);
  expect(button("Uninstall FFmpeg").props.disabled).toBe(true);
  await act(async () => root.unmount());
});
