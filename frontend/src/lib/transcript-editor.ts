import { invoke } from "@/lib/desktop-api";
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
  audioTime?:number|null;
  unresolved?:boolean;
  id: string;
  transcriptId: string;
  kind: "bookmark" | "highlight";
  remove?: boolean;
  quote: string;
  label: string;
  color: "yellow" | "green" | "pink";
  startOffset?: number | null;
  endOffset?: number | null;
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
      (m.startOffset != null && m.endOffset != null
        ? [{ start: m.startOffset, end: m.endOffset }].filter(
            (r) => text.slice(r.start, r.end) === m.quote,
          )
        : findMatches(text, m.quote, true)
      ).map((r) => ({ ...r, color: m.color })),
    );
  ranges.reverse(); // Most recently saved color wins only inside its own range.
  const points = [
    ...new Set([0, text.length, ...ranges.flatMap((r) => [r.start, r.end])]),
  ].sort((a, b) => a - b);
  return points.slice(0, -1).map((start, i) => ({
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

export const ANNOTATIONS_CHANGED = "ultra-annotations-changed";
export const TRANSCRIPT_CHANGED = "ultra-transcript-changed";
export function announceTranscriptChange(
  meetingId: string,
  textChanged = true,
) {
  window.dispatchEvent(
    new CustomEvent(TRANSCRIPT_CHANGED, { detail: { meetingId, textChanged } }),
  );
}
export async function addAnnotation(meetingId: string, annotation: Annotation) {
  if(annotation.remove && annotation.kind==="bookmark") await invoke("remove_inline_bookmark",{meetingId,transcriptId:annotation.transcriptId});
  else await invoke("add_inline_annotation", { meetingId, annotation });
  window.dispatchEvent(
    new CustomEvent(ANNOTATIONS_CHANGED, { detail: { meetingId } }),
  );
}
export function projectionOffsets(
  shown: string,
  canonical: string,
): number[] | null {
  const exact=canonical.indexOf(shown);
  if(exact>=0&&canonical.lastIndexOf(shown)===exact)return Array.from({length:shown.length},(_,i)=>exact+i);
  let cursor = 0;
  const result: number[] = [];
  for (const match of shown.matchAll(/\S+|\s+/g)) {
    const token = match[0];
    let found: number;
    if (/^\s+$/.test(token)) {
      found = canonical.slice(cursor).search(/\s/);
      if (found < 0) return null;
      found += cursor;
      for (let i = 0; i < token.length; i++)
        result.push(Math.min(found + i, canonical.length - 1));
      cursor = found + 1;
    } else {
      found = canonical.indexOf(token, cursor);
      if (found < 0) return null;
      for (let i = 0; i < token.length; i++) result.push(found + i);
      cursor = found + token.length;
    }
  }

  return result;
}

export function projectAnnotations(
  shown: string,
  canonical: string,
  marks: Annotation[],
  base = 0,
): Annotation[] {
  const offsets = projectionOffsets(shown, canonical);
  if (!offsets) return [];
  return marks.flatMap((mark) => {
    if (mark.kind === "bookmark") return [mark];
    if (mark.startOffset == null || mark.endOffset == null) return [mark];
    const positions = offsets
      .map((offset, i) => ({ offset: offset + base, i }))
      .filter(
        (p) => p.offset >= mark.startOffset! && p.offset < mark.endOffset!,
      );
    if (!positions.length) return [];
    const start = positions[0].i,
      end = positions[positions.length - 1].i + 1;
    return [
      {
        ...mark,
        startOffset: start,
        endOffset: end,
        quote: shown.slice(start, end),
      },
    ];
  });
}

export const INDEX_CHANGED="ultra-meeting-index-changed";
