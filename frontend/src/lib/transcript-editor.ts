import { invoke } from "@tauri-apps/api/core";
export interface EditorLine {
  id: string;
  transcript: string;
  timestamp: string;
  speaker: string | null;
  audioStartTime: number | null;
  audioEndTime: number | null;
  words: string | null;
}
export interface Annotation {
  id: string;
  transcriptId: string;
  kind: "bookmark" | "highlight";
  quote: string;
  label: string;
  color: "yellow" | "green" | "pink";
}
export interface TranscriptDocument {
  revision: number;
  basis: string;
  lines: EditorLine[];
  annotations: Annotation[];
  canUndo: boolean;
  canRedo: boolean;
}
export const loadDocument = (meetingId: string) =>
  invoke<TranscriptDocument>("get_transcript_document", { meetingId });
export const saveEdit = (
  meetingId: string,
  revision: number,
  expected: string,
  edit: Record<string, unknown>,
) =>
  invoke<TranscriptDocument>("edit_transcript", {
    meetingId,
    revision,
    expected,
    edit,
  });
export interface Match {
  start: number;
  end: number;
}
export function findMatches(
  text: string,
  query: string,
  caseSensitive = false,
  wholeWord = false,
): Match[] {
  if (!query) return [];
  const escaped = query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const pattern = wholeWord
    ? `(?<![\\p{L}\\p{N}_])${escaped}(?![\\p{L}\\p{N}_])`
    : escaped;
  return [
    ...text.matchAll(new RegExp(pattern, caseSensitive ? "gu" : "giu")),
  ].map((m) => ({ start: m.index!, end: m.index! + m[0].length }));
}
export function replaceMatches(
  text: string,
  matches: Match[],
  replacement: string,
): string {
  let out = text;
  for (const m of [...matches].reverse())
    out = out.slice(0, m.start) + replacement + out.slice(m.end);
  return out;
}
export function markedPieces(
  text: string,
  marks: Annotation[],
): Array<{ text: string; color?: string }> {
  const ranges = marks
    .filter((m) => m.kind === "highlight" && m.quote)
    .flatMap((m) =>
      findMatches(text, m.quote, true).map((r) => ({ ...r, color: m.color })),
    );
  const points = [
    ...new Set([0, text.length, ...ranges.flatMap((r) => [r.start, r.end])]),
  ].sort((a, b) => a - b);
  return points
    .slice(0, -1)
    .map((start, i) => ({
      text: text.slice(start, points[i + 1]),
      color: ranges.find((r) => r.start <= start && r.end >= points[i + 1])
        ?.color,
    }));
}
export const highlightClass = (color?: string) =>
  color === "green"
    ? "bg-green-300/40"
    : color === "pink"
      ? "bg-pink-300/40"
      : color
        ? "bg-yellow-300/45"
        : "";
