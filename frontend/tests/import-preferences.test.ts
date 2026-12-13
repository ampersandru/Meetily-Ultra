import { test, expect } from "bun:test";
import {
  processingDefaults,
  readImportPreferences,
  saveImportPreferences,
} from "../src/lib/import-preferences";
const storage = new Map<string, string>();
(globalThis as any).localStorage = {
  getItem: (key: string) => storage.get(key) ?? null,
  setItem: (key: string, value: string) => storage.set(key, value),
};
test("file and YouTube preferences persist independently", () => {
  saveImportPreferences("file", {
    ...processingDefaults,
    summary: true,
    indexVideoFrames: true,
  });
  saveImportPreferences("youtube", { ...processingDefaults, reindex: true });
  expect(readImportPreferences("file", processingDefaults).summary).toBe(true);
  expect(readImportPreferences("youtube", processingDefaults)).toEqual({
    ...processingDefaults,
    reindex: true,
  });
  saveImportPreferences("file", processingDefaults);
  expect(readImportPreferences("file", processingDefaults).summary).toBe(false);
});
test("selectors round trip; malformed storage safely defaults", () => {
  const choices = {
    language: "fr",
    model: "cohere:full-Q8_0",
    diarize: false,
    engine: "nemotron",
    speakers: "3",
  };
  saveImportPreferences("selectors", choices);
  expect(
    readImportPreferences("selectors", {
      language: "auto",
      model: "",
      diarize: true,
      engine: "",
      speakers: "",
    }),
  ).toEqual(choices);
  storage.set("meetily:import:file", '{"summary":"true","reindex":true}');
  expect(readImportPreferences("file", processingDefaults)).toEqual({
    ...processingDefaults,
    reindex: true,
  });
  storage.set("meetily:import:file", "invalid");
  expect(readImportPreferences("file", processingDefaults)).toEqual(
    processingDefaults,
  );
});
