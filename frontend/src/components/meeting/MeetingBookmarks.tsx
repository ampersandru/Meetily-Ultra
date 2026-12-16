"use client";
import { useCallback, useEffect, useState, useRef } from "react";
import { invoke } from "@/lib/desktop-api";
import Link from "next/link";
import {
  ANNOTATIONS_CHANGED,
  loadDocument,
  saveEdit,
  highlightClass,
  type Annotation,
  type EditorLine,
} from "@/lib/transcript-editor";
export function MeetingBookmarks({ meetingId }: { meetingId: string }) {
  const [marks, setMarks] = useState<Annotation[]>([]),
    [lines, setLines] = useState<EditorLine[]>([]),
    [error, setError] = useState("");
  const activeMeeting = useRef(meetingId);
  activeMeeting.current = meetingId;
  const load = useCallback(async () => {
    try {
      const d = await loadDocument(meetingId);
      if (activeMeeting.current !== meetingId) return;
      setMarks(d.annotations);
      setLines(d.lines);
    } catch (e) {
      setError(String(e));
    }
  }, [meetingId]);
  const [showBookmarks, setShowBookmarks] = useState(true);
  const [showHighlights, setShowHighlights] = useState(true);
  const [query, setQuery] = useState("");
  const visible = marks.filter((mark) => {
    if (!(mark.kind === "bookmark" ? showBookmarks : showHighlights))
      return false;
    const line = lines.find((l) => l.id === mark.transcriptId);
    return `${mark.label} ${mark.quote||line?.transcript||''} ${line?.speaker||''}`
      .toLocaleLowerCase()
      .includes(query.trim().toLocaleLowerCase());
  });
  useEffect(() => {
    let active = true;
    void loadDocument(meetingId)
      .then((d) => {
        if (active) {
          setMarks(d.annotations);
          setLines(d.lines);
        }
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    const refresh = (e: Event) => {
      if ((e as CustomEvent).detail?.meetingId === meetingId) void load();
    };
    window.addEventListener(ANNOTATIONS_CHANGED, refresh);
    return () => {
      active = false;
      window.removeEventListener(ANNOTATIONS_CHANGED, refresh);
    };
  }, [meetingId, load]);
  return (
    <section className="h-full space-y-3 overflow-auto p-4 text-sm">
      <h2 className="font-medium">Bookmarks & highlights</h2>
      <input
        aria-label="Search bookmarks and highlights"
        placeholder="Search bookmarks and highlights"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        className="w-full rounded border border-af-border bg-af-bg p-2"
      />
      <div className="flex flex-wrap gap-4 text-xs">
        <label>
          <input
            type="checkbox"
            checked={showBookmarks}
            onChange={(e) => setShowBookmarks(e.target.checked)}
          />{" "}
          Bookmarks
        </label>
        <label>
          <input
            type="checkbox"
            checked={showHighlights}
            onChange={(e) => setShowHighlights(e.target.checked)}
          />{" "}
          Highlights
        </label>
      </div>
      {marks.length > 0 && visible.length === 0 && (
        <p className="text-af-text-3">No annotations match these filters.</p>
      )}

      {error && (
        <p role="alert" className="text-red-600">
          {error}
        </p>
      )}
      {marks.length === 0 && (
        <p className="text-af-text-3">
          Bookmark a segment or select transcript text to highlight it.
        </p>
      )}
      {visible.map((mark) => {
        const line = lines.find((l) => l.id === mark.transcriptId);
        return (
          <article
            key={mark.id}
            className="rounded border border-af-border p-3"
          >
            <Link
              className="text-xs text-af-accent underline"
              href={`/meeting-details?id=${encodeURIComponent(meetingId)}&t=${encodeURIComponent(mark.transcriptId)}${(line?.audioStartTime??mark.audioTime) == null ? "" : `&ts=${line?.audioStartTime??mark.audioTime}`}`}
            >
              {mark.kind === "bookmark" ? "★ Bookmark" : "Highlight"} ·{" "}
              {line?.speaker || "Segment"}
              {(line?.audioStartTime??mark.audioTime) == null
                ? ""
                : ` · ${Math.floor((line?.audioStartTime??mark.audioTime??0) / 60)}:${String(Math.floor((line?.audioStartTime??mark.audioTime??0) % 60)).padStart(2, "0")}`}
            </Link>
            <p
              className={`mt-2 whitespace-pre-wrap ${highlightClass(mark.kind === "highlight" ? mark.color : undefined)}`}
            >
              {mark.quote ||
                line?.transcript ||
                "This source segment was replaced"}
            </p>
            {mark.unresolved&&<p className="text-xs text-af-warning">Transcript changed; original mark retained for review.</p>}
            <input
              key={`${mark.id}:${mark.label}`}
              aria-label="Bookmark or highlight note"
              defaultValue={mark.label}
              placeholder="Add a note…"
              maxLength={500}
              className="mt-2 w-full rounded border border-af-border bg-af-bg p-1 text-xs"
              onBlur={(e) => {
                const text = e.target.value;
                if (text === mark.label) return;
                void (async () => {
                  try {
                    const d = await loadDocument(meetingId);
                    await saveEdit(meetingId, d.revision, d.basis, {
                      kind: "annotation_note",
                      id: mark.id,
                      text,
                    });
                    window.dispatchEvent(
                      new CustomEvent(ANNOTATIONS_CHANGED, {
                        detail: { meetingId },
                      }),
                    );
                    await load();
                  } catch (error) {
                    setError(String(error));
                  }
                })();
              }}
            />
            <button
              className="mt-2 text-xs underline"
              onClick={() =>
                void (async () => {
                  try {
                    const d = await loadDocument(meetingId);
                    await saveEdit(meetingId, d.revision, d.basis, {
                      kind: "unannotate",
                      id: mark.id,
                    });
                    window.dispatchEvent(
                      new CustomEvent(ANNOTATIONS_CHANGED, {
                        detail: { meetingId },
                      }),
                    );
                    await load();
                  } catch (e) {
                    setError(String(e));
                  }
                })()
              }
            >
              Remove
            </button>
          </article>
        );
      })}
    </section>
  );
}
