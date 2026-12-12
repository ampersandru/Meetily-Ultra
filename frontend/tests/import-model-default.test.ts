import { test, expect, mock } from "bun:test";
let post = { provider: "cohere", model: "full-Q8_0" };
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (name: string) => {
    expect(name).toBe("api_get_post_call_transcript_config");
    return post;
  },
}));
const { importModelDefault } = await import("../src/lib/import-model-default");
test("imports default to post-call model; explicit legacy live setting inherits live", async () => {
  const live = { provider: "parakeet", model: "lightning" };
  expect(await importModelDefault(live)).toEqual(post);
  post = { provider: "live", model: "" };
  expect(await importModelDefault(live)).toEqual(live);
});
