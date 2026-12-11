"use client";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  loadDocument,
  saveEdit,
  findMatches,
  replaceMatches,
  markedPieces,
  highlightClass,
  type TranscriptDocument,
  type EditorLine,
  type Annotation,
} from "@/lib/transcript-editor";
import { Button } from "@/components/ui/button";
const PAGE = 40;
function clock(t: number | null) {
  if (t == null) return "Untimed";
  return `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
}
export function TranscriptEditor({
  meetingId,
  onChanged,
  onSeek,
  onClose,
}: {
  meetingId: string;
  onChanged: (textChanged: boolean) => Promise<void>;
  onSeek?: (time: number) => void;
  onClose: () => void;
}) {
  const [doc, setDoc] = useState<TranscriptDocument | null>(null),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const [query, setQuery] = useState(""),
    [replacement, setReplacement] = useState(""),
    [matchCase, setMatchCase] = useState(false),
    [whole, setWhole] = useState(false),
    [savedOnly, setSavedOnly] = useState(false),
    [page, setPage] = useState(0);
  const [editing, setEditing] = useState<string | null>(null),
    [draft, setDraft] = useState(""),
    [selection, setSelection] = useState({ start: 0, end: 0 }),
    [splitTime, setSplitTime] = useState(""),
    [label, setLabel] = useState(""),
    [color, setColor] = useState<Annotation["color"]>("yellow");
  const [adding, setAdding] = useState(false),
    [newText, setNewText] = useState(""),
    [newSpeaker, setNewSpeaker] = useState(""),
    [newStart, setNewStart] = useState(""),
    [newEnd, setNewEnd] = useState("");
  const generation = useRef(0);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const refresh = useCallback(async () => {
    const g = ++generation.current;
    try {
      const d = await loadDocument(meetingId);
      if (g === generation.current) {
        setDoc(d);
        setError("");
        setEditing(null);
      }
    } catch (e) {
      if (g === generation.current) setError(String(e));
    }
  }, [meetingId]);
  useEffect(() => {
    setDoc(null);
    void refresh();
    return () => {
      generation.current++;
    };
  }, [refresh]);
  const act = async (edit: Record<string, unknown>) => {
    if (!doc || busy) return;
    setBusy(true);
    setError("");
    const g = generation.current;
    try {
      const next = await saveEdit(meetingId, doc.revision, doc.basis, edit);
      if (g !== generation.current) return;
      setDoc(next);
      setEditing(null);
      setAdding(false);
      setNewText("");
      const textChanged =
        JSON.stringify(next.lines.map((l) => [l.id, l.transcript])) !==
        JSON.stringify(doc.lines.map((l) => [l.id, l.transcript]));
      await onChanged(textChanged);
    } catch (e) {
      if (g === generation.current) setError(String(e));
    } finally {
      if (g === generation.current) setBusy(false);
    }
  };
  const hits = useMemo(
    () =>
      doc?.lines.flatMap((l) => {
        const matches = findMatches(l.transcript, query, matchCase, whole);
        return matches.length ? [{ line: l, matches }] : [];
      }) ?? [],
    [doc, query, matchCase, whole],
  );
  const visible = useMemo(
    () =>
      doc?.lines.filter(
        (l) =>
          (!query || hits.some((h) => h.line.id === l.id)) &&
          (!savedOnly || doc.annotations.some((a) => a.transcriptId === l.id)),
      ) ?? [],
    [doc, hits, query, savedOnly],
  );
  useEffect(() => setPage(0), [query, matchCase, whole, savedOnly]);
  const start = (l: EditorLine) => {
    setEditing(l.id);
    setDraft(l.transcript);
    setSelection({ start: 0, end: 0 });
    setSplitTime("");
    setLabel("");
    setTimeout(() => textarea.current?.focus(), 0);
  };
  const annotate = (l: EditorLine, kind: Annotation["kind"]) => {
    const quote =
      kind === "highlight" ? draft.slice(selection.start, selection.end) : "";
    void act({
      kind: "annotate",
      annotation: { id: "", transcriptId: l.id, kind, quote, label, color },
    });
  };
  const count = hits.reduce((n, h) => n + h.matches.length, 0);
  return (
    <section
      aria-label="Transcript editor"
      className="flex h-full min-h-0 flex-col text-sm"
    >
      <div className="flex flex-wrap gap-2 border-b border-af-border p-3">
        <Button
          size="sm"
          variant="secondary"
          disabled={busy || !doc?.canUndo}
          onClick={() => void act({ kind: "undo" })}
        >
          Undo
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy || !doc?.canRedo}
          onClick={() => void act({ kind: "redo" })}
        >
          Redo
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onClick={() => void refresh()}
        >
          Refresh
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy || !doc}
          onClick={() => {
            if (
              window.confirm(
                "Restore the transcript captured when editing first began? This can be undone.",
              )
            )
              void act({ kind: "restore" });
          }}
        >
          Restore original
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onClick={() => {
            if (
              editing &&
              draft !== doc?.lines.find((l) => l.id === editing)?.transcript &&
              !window.confirm("Discard unsaved text?")
            )
              return;
            onClose();
          }}
        >
          Done
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy || !doc}
          onClick={() => setAdding((v) => !v)}
        >
          Add segment
        </Button>
        <p className="w-full text-xs text-af-text-3">
          Edits save to this meeting. Original ASR files stay unchanged.
          Summary/action items need regeneration after corrections; reindex to
          refresh search. Word timing is cleared only for changed segments.
        </p>
      </div>
      <div className="space-y-2 border-b border-af-border p-3">
        <div className="flex gap-2">
          <input
            aria-label="Find in transcript"
            className="min-w-0 flex-1 rounded border border-af-border bg-af-bg p-2"
            placeholder="Find text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <input
            aria-label="Replacement text"
            className="min-w-0 flex-1 rounded border border-af-border bg-af-bg p-2"
            placeholder="Replace with"
            value={replacement}
            onChange={(e) => setReplacement(e.target.value)}
          />
        </div>
        <div className="flex flex-wrap items-center gap-3 text-xs">
          <label>
            <input
              type="checkbox"
              checked={matchCase}
              onChange={(e) => setMatchCase(e.target.checked)}
            />{" "}
            Match case
          </label>
          <label>
            <input
              type="checkbox"
              checked={whole}
              onChange={(e) => setWhole(e.target.checked)}
            />{" "}
            Whole words
          </label>
          <label>
            <input
              type="checkbox"
              checked={savedOnly}
              onChange={(e) => setSavedOnly(e.target.checked)}
            />{" "}
            Bookmarks & highlights only
          </label>
          <span role="status">
            {count} matches in {hits.length} segments
          </span>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy || !count}
            onClick={() => {
              const h = hits[0];
              void act({
                kind: "replace",
                changes: [
                  {
                    id: h.line.id,
                    before: h.line.transcript,
                    after: replaceMatches(
                      h.line.transcript,
                      h.matches.slice(0, 1),
                      replacement,
                    ),
                  },
                ],
              });
            }}
          >
            Replace first
          </Button>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy || !count}
            onClick={() => {
              if (
                window.confirm(
                  `Replace ${count} occurrences in ${hits.length} segments?`,
                )
              )
                void act({
                  kind: "replace",
                  changes: hits.map((h) => ({
                    id: h.line.id,
                    before: h.line.transcript,
                    after: replaceMatches(
                      h.line.transcript,
                      h.matches,
                      replacement,
                    ),
                  })),
                });
            }}
          >
            Replace all
          </Button>
        </div>
      </div>
      {adding && (
        <div className="space-y-2 border-b border-af-border p-3">
          <textarea
            aria-label="New segment text"
            placeholder="Text to insert"
            value={newText}
            onChange={(e) => setNewText(e.target.value)}
            className="w-full rounded border border-af-border bg-af-bg p-2"
          />
          <div className="flex flex-wrap gap-2">
            <input
              aria-label="New segment start seconds"
              type="number"
              min="0"
              step="0.001"
              placeholder="Start seconds"
              value={newStart}
              onChange={(e) => setNewStart(e.target.value)}
              className="w-32 rounded border border-af-border bg-af-bg p-1"
            />
            <input
              aria-label="New segment end seconds"
              type="number"
              min="0"
              step="0.001"
              placeholder="End seconds"
              value={newEnd}
              onChange={(e) => setNewEnd(e.target.value)}
              className="w-32 rounded border border-af-border bg-af-bg p-1"
            />
            <select
              aria-label="New segment speaker"
              value={newSpeaker}
              onChange={(e) => setNewSpeaker(e.target.value)}
            >
              <option value="">Unlabeled</option>
              {[
                ...new Set(doc?.lines.map((l) => l.speaker).filter(Boolean)),
              ].map((speaker) => (
                <option key={speaker} value={speaker!}>
                  {speaker}
                </option>
              ))}
            </select>
            <Button
              size="sm"
              disabled={
                busy || !newText.trim() || newStart === "" || newEnd === ""
              }
              onClick={() =>
                void act({
                  kind: "insert",
                  text: newText,
                  speaker: newSpeaker || null,
                  time: Number(newStart),
                  endTime: Number(newEnd),
                })
              }
            >
              Insert segment
            </Button>
          </div>
        </div>
      )}
      {error && (
        <div role="alert" className="p-3 text-red-600">
          {error}{" "}
          <button className="underline" onClick={() => void refresh()}>
            Reload transcript
          </button>
        </div>
      )}
      {!doc && !error && <p className="p-4">Loading transcript…</p>}
      <div className="min-h-0 flex-1 overflow-auto p-3">
        {visible.slice(page * PAGE, (page + 1) * PAGE).map((l) => {
          const marks = doc!.annotations.filter((a) => a.transcriptId === l.id);
          return (
            <article
              key={l.id}
              className="mb-3 rounded-lg border border-af-border p-3"
            >
              <header className="mb-2 flex flex-wrap items-center gap-3">
                <button
                  className="text-af-accent"
                  disabled={l.audioStartTime == null || !onSeek}
                  onClick={() => onSeek?.(l.audioStartTime!)}
                >
                  {clock(l.audioStartTime)}–{clock(l.audioEndTime)}
                </button>
                <strong>{l.speaker || "Unlabeled"}</strong>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => start(l)}
                >
                  Edit
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() =>
                    void act({
                      kind: "annotate",
                      annotation: {
                        id: "",
                        transcriptId: l.id,
                        kind: "bookmark",
                        quote: "",
                        label: "",
                        color: "yellow",
                      },
                    })
                  }
                >
                  Bookmark
                </Button>
              </header>
              {editing === l.id ? (
                <>
                  <textarea
                    ref={textarea}
                    aria-label="Segment text"
                    className="min-h-28 w-full rounded border border-af-border bg-af-bg p-2"
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                    onSelect={(e) =>
                      setSelection({
                        start: e.currentTarget.selectionStart,
                        end: e.currentTarget.selectionEnd,
                      })
                    }
                    onKeyDown={(e) => {
                      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                        e.preventDefault();
                        void act({ kind: "edit", id: l.id, text: draft });
                      }
                      if (e.key === "Escape") setEditing(null);
                    }}
                  />
                  <div className="mt-2 flex flex-wrap gap-2">
                    <Button
                      size="sm"
                      disabled={busy}
                      onClick={() =>
                        void act({ kind: "edit", id: l.id, text: draft })
                      }
                    >
                      Save text
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() => setEditing(null)}
                    >
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() => {
                        if (
                          window.confirm(
                            "Delete this segment? Audio is kept. You can undo.",
                          )
                        )
                          void act({ kind: "delete", id: l.id });
                      }}
                    >
                      Delete segment
                    </Button>
                  </div>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <input
                      aria-label="Split time in seconds"
                      type="number"
                      min={l.audioStartTime ?? 0}
                      max={l.audioEndTime ?? undefined}
                      step="0.001"
                      value={splitTime}
                      placeholder="Split at audio second"
                      className="w-40 rounded border border-af-border bg-af-bg p-1"
                      onChange={(e) => setSplitTime(e.target.value)}
                    />
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={
                        busy ||
                        draft !== l.transcript ||
                        !splitTime ||
                        selection.start === 0
                      }
                      onClick={() =>
                        void act({
                          kind: "split",
                          id: l.id,
                          offset: Array.from(draft.slice(0, selection.start))
                            .length,
                          time: Number(splitTime),
                        })
                      }
                    >
                      Split at cursor
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={busy || draft !== l.transcript}
                      onClick={() => void act({ kind: "merge", id: l.id })}
                    >
                      Merge with next
                    </Button>
                  </div>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <input
                      aria-label="Bookmark or highlight note"
                      value={label}
                      placeholder="Note (optional)"
                      className="rounded border border-af-border bg-af-bg p-1"
                      onChange={(e) => setLabel(e.target.value)}
                    />
                    <select
                      aria-label="Highlight color"
                      value={color}
                      onChange={(e) =>
                        setColor(e.target.value as Annotation["color"])
                      }
                    >
                      <option value="yellow">Yellow</option>
                      <option value="green">Green</option>
                      <option value="pink">Pink</option>
                    </select>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={
                        busy ||
                        draft !== l.transcript ||
                        selection.end <= selection.start
                      }
                      onClick={() => annotate(l, "highlight")}
                    >
                      Highlight selection
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={busy}
                      onClick={() => annotate(l, "bookmark")}
                    >
                      Save bookmark with note
                    </Button>
                  </div>
                </>
              ) : (
                <p className="whitespace-pre-wrap break-words">
                  {markedPieces(l.transcript, marks).map((p, i) => (
                    <mark
                      key={i}
                      className={`${highlightClass(p.color)} bg-transparent text-inherit`}
                      style={
                        p.color
                          ? {
                              backgroundColor:
                                p.color === "green"
                                  ? "#86efac66"
                                  : p.color === "pink"
                                    ? "#f9a8d466"
                                    : "#fde04766",
                            }
                          : undefined
                      }
                    >
                      {p.text}
                    </mark>
                  ))}
                </p>
              )}
              {marks.map((a) => (
                <div
                  key={a.id}
                  className="mt-2 flex items-center gap-2 text-xs"
                >
                  <span>
                    {a.kind === "bookmark" ? "★" : "▰"}{" "}
                    {a.label || a.quote || "Bookmark"}
                  </span>
                  <button
                    aria-label={`Remove ${a.kind}`}
                    className="ml-auto underline"
                    disabled={busy}
                    onClick={() => void act({ kind: "unannotate", id: a.id })}
                  >
                    Remove
                  </button>
                </div>
              ))}
            </article>
          );
        })}
        {doc && visible.length === 0 && <p>No matching segments.</p>}
      </div>
      <footer className="flex items-center justify-between border-t border-af-border p-2">
        <Button
          size="sm"
          variant="ghost"
          disabled={!page}
          onClick={() => setPage((p) => p - 1)}
        >
          Previous
        </Button>
        <span>
          {visible.length} segments · Page {page + 1} /{" "}
          {Math.max(1, Math.ceil(visible.length / PAGE))}
        </span>
        <Button
          size="sm"
          variant="ghost"
          disabled={(page + 1) * PAGE >= visible.length}
          onClick={() => setPage((p) => p + 1)}
        >
          Next
        </Button>
      </footer>
    </section>
  );
}
