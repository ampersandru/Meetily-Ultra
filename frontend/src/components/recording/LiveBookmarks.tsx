"use client";
import { useEffect, useState } from "react";
import {
  readLiveAnnotations,
  removeLiveAnnotation,
  type LiveAnnotation,
} from "@/lib/live-annotations";
import { ANNOTATIONS_CHANGED, highlightClass } from "@/lib/transcript-editor";
export function LiveBookmarks({
  onJumpTo,
}: {
  onJumpTo: (id: string) => void;
}) {
  const [marks, setMarks] = useState<LiveAnnotation[]>([]);
  useEffect(() => {
    const refresh = () => setMarks(readLiveAnnotations());
    refresh();
    window.addEventListener(ANNOTATIONS_CHANGED, refresh);
    return () => window.removeEventListener(ANNOTATIONS_CHANGED, refresh);
  }, []);
  return (
    <section className="h-full space-y-3 overflow-auto p-4 text-sm">
      <h2>Bookmarks & highlights</h2>
      {!marks.length && (
        <p className="text-af-text-3">
          Bookmark a segment or select transcript text to highlight it. Saved
          with the meeting when this call ends.
        </p>
      )}
      {marks.map(({ annotation: a, time, text }) => (
        <article key={a.id} className="rounded border border-af-border p-3">
          <button
            className="text-xs text-af-accent underline"
            onClick={() => onJumpTo(a.transcriptId)}
          >
            {a.kind === "bookmark" ? "★ Bookmark" : "Highlight"} ·{" "}
            {Math.floor(time / 60)}:
            {String(Math.floor(time % 60)).padStart(2, "0")}
          </button>
          <p
            className={`mt-2 whitespace-pre-wrap ${highlightClass(a.kind === "highlight" ? a.color : undefined)}`}
          >
            {a.quote || text}
          </p>
          <button
            className="mt-2 text-xs underline"
            onClick={() => removeLiveAnnotation(a.id)}
          >
            Remove
          </button>
        </article>
      ))}
    </section>
  );
}
