"use client";
import { EditorPlaybackText } from "./EditorPlaybackText";
import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import {
  loadDocument,
  saveEdit,
  announceTranscriptChange,
  TRANSCRIPT_CHANGED,
  type TranscriptDocument,
  type EditorLine,
} from "@/lib/transcript-editor";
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
    [busy, setBusy] = useState(false),
    [editing, setEditing] = useState<string | null>(null),
    [draft, setDraft] = useState(""),
    [cursor, setCursor] = useState(0),
    [splitTime, setSplitTime] = useState(""),
    [page, setPage] = useState(0),
    [adding, setAdding] = useState(false),
    [newText, setNewText] = useState(""),
    [start, setStart] = useState(""),
    [end, setEnd] = useState(""),
    [speaker, setSpeaker] = useState("");
  const [models, setModels] = useState<Array<{ name: string; status: string }>>(
      [],
    ),
    [alignModel, setAlignModel] = useState("");
  const generation = useRef(0);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const reload = useCallback(async () => {
    const g = ++generation.current;
    try {
      const d = await loadDocument(meetingId);
      if (g === generation.current) {
        setDoc(d);
        setError("");
      }
    } catch (e) {
      if (g === generation.current) setError(String(e));
    }
  }, [meetingId]);
  useEffect(() => {
    setDoc(null);
    void reload();
    const changed = (e: Event) => {
      if ((e as CustomEvent).detail?.meetingId === meetingId) void reload();
    };
    window.addEventListener(TRANSCRIPT_CHANGED, changed);
    void invoke<typeof models>("cohere_get_available_models")
      .then((m) => {
        const installed = m
          .filter((x) => x.status === "Available")
          .sort(
            (a, b) =>
              Number(b.name.includes("Q8_0")) - Number(a.name.includes("Q8_0")),
          );
        setModels(installed);
        setAlignModel(installed[0]?.name ?? "");
      })
      .catch(() => {});
    return () => {
      generation.current++;
      window.removeEventListener(TRANSCRIPT_CHANGED, changed);
    };
  }, [reload, meetingId]);
  const act = async (edit: Record<string, unknown>) => {
    if (!doc || busy) return;
    setBusy(true);
    const g = generation.current;
    try {
      const d = await saveEdit(meetingId, doc.revision, doc.basis, edit);
      if (g !== generation.current) return;
      setDoc(d);
      setEditing(null);
      setAdding(false);
      setError("");
      await onChanged(true);
      announceTranscriptChange(meetingId);
    } catch (e) {
      if (g === generation.current) setError(String(e));
    } finally {
      if (g === generation.current) setBusy(false);
    }
  };
  const edit = (l: EditorLine) => {
    setEditing(l.id);
    setDraft(l.transcript);
    setSplitTime("");
    setCursor(0);
    setTimeout(() => textarea.current?.focus(), 0);
  };
  return (
    <section
      aria-label="Transcript editor"
      className="flex h-full min-h-0 flex-col text-sm"
    >
      <header className="flex flex-wrap gap-2 border-b border-af-border p-3">
        <Button
          size="sm"
          variant="secondary"
          onClick={() => setAdding((v) => !v)}
          disabled={busy}
        >
          Add segment
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => void reload()}
          disabled={busy}
        >
          Refresh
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
        <p className="w-full text-xs text-af-text-3">
          Edit segments here. Bookmarks/highlights and Search (find/replace,
          undo, restore) are in the right panel. Changed words need audio
          alignment for accurate word seeking.
        </p>
      </header>
      {error && (
        <p role="alert" className="p-3 text-red-600">
          {error}
        </p>
      )}
      {adding && (
        <div className="space-y-2 border-b border-af-border p-3">
          <textarea
            aria-label="New segment text"
            className="w-full rounded border border-af-border bg-af-bg p-2"
            value={newText}
            onChange={(e) => setNewText(e.target.value)}
          />
          <div className="flex flex-wrap gap-2">
            <input
              type="number"
              aria-label="Start seconds"
              placeholder="Start seconds"
              value={start}
              onChange={(e) => setStart(e.target.value)}
              className="w-28 bg-af-bg"
            />
            <input
              type="number"
              aria-label="End seconds"
              placeholder="End seconds"
              value={end}
              onChange={(e) => setEnd(e.target.value)}
              className="w-28 bg-af-bg"
            />
            <select
              aria-label="New segment speaker"
              value={speaker}
              onChange={(e) => setSpeaker(e.target.value)}
            >
              <option value="">Unlabeled</option>
              {[
                ...new Set(doc?.lines.map((l) => l.speaker).filter(Boolean)),
              ].map((s) => (
                <option key={s} value={s!}>
                  {s}
                </option>
              ))}
            </select>
            <Button
              size="sm"
              disabled={busy || !newText.trim() || !start || !end}
              onClick={() =>
                void act({
                  kind: "insert",
                  text: newText,
                  time: Number(start),
                  endTime: Number(end),
                  speaker: speaker || null,
                })
              }
            >
              Insert segment
            </Button>
          </div>
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-auto p-3">
        {doc?.lines.slice(page * 40, (page + 1) * 40).map((l) => (
          <article
            key={l.id}
            className="mb-3 rounded border border-af-border p-3"
          >
            <header className="mb-2 flex flex-wrap items-center gap-3">
              <button
                className="text-af-accent"
                disabled={l.audioStartTime == null || !onSeek}
                onClick={() => onSeek?.(l.audioStartTime!)}
              >
                {l.audioStartTime == null
                  ? "Untimed"
                  : `${Math.floor(l.audioStartTime / 60)}:${String(Math.floor(l.audioStartTime % 60)).padStart(2, "0")}`}
              </button>
              <strong>{l.speaker || "Unlabeled"}</strong>
              <Button
                size="sm"
                variant="ghost"
                disabled={busy}
                onClick={() => edit(l)}
              >
                Edit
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
                  onSelect={(e) => setCursor(e.currentTarget.selectionStart)}
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                      e.preventDefault();
                      void act({ kind: "edit", id: l.id, text: draft });
                    }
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
                          "Delete this segment? Audio is retained.",
                        )
                      )
                        void act({ kind: "delete", id: l.id });
                    }}
                  >
                    Delete segment
                  </Button>
                  <input
                    aria-label="Split time in seconds"
                    type="number"
                    placeholder="Split audio second"
                    className="w-36 bg-af-bg"
                    value={splitTime}
                    onChange={(e) => setSplitTime(e.target.value)}
                  />
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={
                      busy ||
                      draft !== l.transcript ||
                      !splitTime ||
                      cursor === 0
                    }
                    onClick={() =>
                      void act({
                        kind: "split",
                        id: l.id,
                        offset: Array.from(draft.slice(0, cursor)).length,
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
              </>
            ) : (
              <EditorPlaybackText line={l} onSeek={onSeek} />
            )}
            {
              <div className="mt-3 flex flex-wrap items-center gap-2 text-xs">
                <span>
                  {l.words
                    ? "Re-align this segment if its timing needs correction."
                    : "Word timing unavailable after editing."}
                </span>
                {models.length > 0 && (
                  <select
                    aria-label="Alignment model"
                    value={alignModel}
                    onChange={(e) => setAlignModel(e.target.value)}
                  >
                    {models.map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                )}
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy || !alignModel}
                  title={
                    alignModel
                      ? "Align the corrected text to this segment’s audio (up to 35 seconds; split longer segments)"
                      : "Download a Cohere model in Transcription settings to enable alignment"
                  }
                  onClick={() =>
                    void (async () => {
                      setBusy(true);
                      try {
                        await invoke("align_edited_segment", {
                          meetingId,
                          transcriptId: l.id,
                          model: alignModel,
                        });
                        await reload();
                        await onChanged(true);
                        announceTranscriptChange(meetingId,false);
                      } catch (e) {
                        setError(String(e));
                      } finally {
                        setBusy(false);
                      }
                    })()
                  }
                >
                  Align words to audio
                </Button>
              </div>
            }
          </article>
        ))}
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
          Page {page + 1} /{" "}
          {Math.max(1, Math.ceil((doc?.lines.length ?? 0) / 40))}
        </span>
        <Button
          size="sm"
          variant="ghost"
          disabled={(page + 1) * 40 >= (doc?.lines.length ?? 0)}
          onClick={() => setPage((p) => p + 1)}
        >
          Next
        </Button>
      </footer>
    </section>
  );
}
