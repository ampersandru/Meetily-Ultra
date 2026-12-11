import { expect, test } from "bun:test";
import {
  findMatches,
  replaceMatches,
  markedPieces,
} from "../../src/lib/transcript-editor";
test("literal matching handles regex punctuation, case, and Unicode word boundaries", () => {
  expect(findMatches("a.b aXb A.B", "a.b")).toHaveLength(2);
  expect(findMatches("Ann Anna Ann_ Ann2 ann", "Ann", true, true)).toHaveLength(
    1,
  );
  expect(findMatches("café décafé café", "café", false, true)).toHaveLength(2);
  expect(findMatches("你好世界你好", "你好")).toHaveLength(2);
  expect(findMatches("text", "")).toHaveLength(0);
});
test("replacement is literal and preserves Unicode/untouched text", () => {
  const text = "😀 hello hello!";
  expect(replaceMatches(text, findMatches(text, "hello"), "$&")).toBe(
    "😀 $& $&!",
  );
});
test("overlapping saved highlights preserve all canonical text", () => {
  const marks = [
    {
      id: "a",
      transcriptId: "x",
      kind: "highlight" as const,
      quote: "hello world",
      label: "",
      color: "green" as const,
    },
    {
      id: "b",
      transcriptId: "x",
      kind: "highlight" as const,
      quote: "world again",
      label: "",
      color: "pink" as const,
    },
  ];
  const text = "hello world again";
  const pieces = markedPieces(text, marks);
  expect(pieces.map((p) => p.text).join("")).toBe(text);
  expect(pieces.some((p) => p.color === "pink")).toBe(true);
});
