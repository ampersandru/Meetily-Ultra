"use client";
import {isRemoteLibrary} from '@/lib/library-session';
import { AttachmentPreview } from "@/components/AttachmentPreview";
import { SearchImagePreview } from "@/components/SearchImagePreview";
import { SearchVideoPreview } from "@/components/SearchVideoPreview";
import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@/lib/desktop-api";
import Link from "next/link";
import { Button } from "@/components/ui/button";
import {
  findMatches,
  replaceMatches,
  loadDocument,
  saveEdit,
  announceTranscriptChange,
  TRANSCRIPT_CHANGED,
  INDEX_CHANGED,
  ANNOTATIONS_CHANGED,
  type TranscriptDocument,
} from "@/lib/transcript-editor";
export function MeetingSearchPanel({ meetingId }: { meetingId: string }) {
  const [doc, setDoc] = useState<TranscriptDocument | null>(null),
    [query, setQuery] = useState(""),
    [mode, setMode] = useState("hybrid"),
    [replacement, setReplacement] = useState(""),
    [matchCase, setMatchCase] = useState(false),
    [whole, setWhole] = useState(false),
    [busy, setBusy] = useState(false),
    [searching,setSearching]=useState(false),
    [error, setError] = useState(""),
    [result, setResult] = useState<{
      mode: string;
      hits: Array<{
        id: string;
        text: string;
        time: number | null;
        score: number;
        kind?: string;
        attachmentId?: string|null;
        preview?: boolean;
      }>;
    }>({ mode: "", hits: [] });
  const [indexEpoch, setIndexEpoch] = useState(0);
  const generation = useRef(0);
  const resultsList=useRef<HTMLOListElement>(null);
  const reload = useCallback(async () => {
    const g = ++generation.current;
    try {
      const next = await loadDocument(meetingId);
      if (g === generation.current) {
        setDoc(next);
        setIndexEpoch((v) => v + 1);
      }
    } catch (e) {
      if (g === generation.current) setError(String(e));
    }
  }, [meetingId]);
  useEffect(() => {
    setDoc(null);
    void reload();
    const refresh = (e: Event) => {
      if ((e as CustomEvent).detail?.meetingId === meetingId) void reload();
    };
    window.addEventListener(TRANSCRIPT_CHANGED, refresh);
    window.addEventListener(ANNOTATIONS_CHANGED, refresh);
    window.addEventListener(INDEX_CHANGED, refresh);
    return () => {
      generation.current++;
      window.removeEventListener(TRANSCRIPT_CHANGED, refresh);
      window.removeEventListener(ANNOTATIONS_CHANGED, refresh);
      window.removeEventListener(INDEX_CHANGED, refresh);
    };
  }, [reload, meetingId]);
  useEffect(() => {
    let cancelled = false;
    setResult({mode,hits:[]});
    setSearching(Boolean(query.trim()));
    setError("");
    if(resultsList.current)resultsList.current.scrollTop=0;
    const timer = setTimeout(() => {
      if (!query.trim()) {
        setResult({ mode: "", hits: [] });
        return;
      }
      void invoke<typeof result>("search_meeting_transcript", {
        meetingId,
        query,
        mode,
      })
        .then((r) => {
          if (!cancelled) {
            setResult(r);
            setSearching(false);
            setError("");
          }
        })
        .catch((e) => {
          if (!cancelled) {setError(String(e));setSearching(false);}
        });
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [meetingId, query, mode, doc?.revision, indexEpoch]);
  const matches =
    doc?.lines.flatMap((l) => {
      const found = findMatches(l.transcript, query, matchCase, whole);
      return found.length ? [{ line: l, found }] : [];
    }) ?? [];
  const count = matches.reduce((n, h) => n + h.found.length, 0);
  const act = async (edit: Record<string, unknown>) => {
    if (!doc || busy) return;
    setBusy(true);
    const g = generation.current;
    try {
      const next = await saveEdit(meetingId, doc.revision, doc.basis, edit);
      if (g !== generation.current) return;
      setDoc(next);
      setError("");
      announceTranscriptChange(
        meetingId,
        JSON.stringify(next.lines.map((l) => [l.id, l.transcript])) !==
          JSON.stringify(doc.lines.map((l) => [l.id, l.transcript])),
      );
    } catch (e) {
      if (g === generation.current) setError(String(e));
    } finally {
      if (g === generation.current) setBusy(false);
    }
  };
  return (
    <section className="flex h-full min-h-0 flex-col text-sm">
      <div className="space-y-3 border-b border-af-border p-4">
        <input
          aria-label="Search this transcript"
          placeholder="Search this transcript…"
          className="w-full rounded border border-af-border bg-af-bg p-2"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div
          role="group"
          aria-label="Meeting search method"
          className="flex gap-2 text-xs"
        >
          {["hybrid", "semantic", "keyword"].map((value) => (
            <button
              key={value}
              aria-pressed={mode === value}
              className={`rounded border px-2 py-1 ${mode === value ? "border-af-accent text-af-accent" : "border-af-border"}`}
              onClick={() => setMode(value)}
            >
              {value[0].toUpperCase() + value.slice(1)}
            </button>
          ))}
        </div>
        <details>
          <summary>Find & replace</summary>
          <p className="my-2 text-xs text-af-text-3">
            Replacement uses exact text, independently of semantic ranking.
          </p>
          <input
            aria-label="Replacement text"
            placeholder="Replace with"
            className="w-full rounded border border-af-border bg-af-bg p-2"
            value={replacement}
            onChange={(e) => setReplacement(e.target.value)}
          />
          <div className="my-2 flex gap-3 text-xs">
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
          </div>
          <p role="status" className="text-xs">
            {count} exact matches in {matches.length} segments
          </p>
          <div className="mt-2 flex gap-2">
            <Button
              size="sm"
              disabled={busy || !count}
              onClick={() => {
                const h = matches[0];
                void act({
                  kind: "replace",
                  changes: [
                    {
                      id: h.line.id,
                      before: h.line.transcript,
                      after: replaceMatches(
                        h.line.transcript,
                        h.found.slice(0, 1),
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
              disabled={busy || !count}
              onClick={() => {
                if (window.confirm(`Replace ${count} occurrences?`))
                  void act({
                    kind: "replace",
                    changes: matches.map((h) => ({
                      id: h.line.id,
                      before: h.line.transcript,
                      after: replaceMatches(
                        h.line.transcript,
                        h.found,
                        replacement,
                      ),
                    })),
                  });
              }}
            >
              Replace all
            </Button>
          </div>
        </details>
        <div className="flex flex-wrap gap-2">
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
            disabled={busy || !doc}
            onClick={() => {
              if (
                window.confirm(
                  "Restore the original transcript? This is undoable.",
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
            onClick={() => void reload()}
          >
            Refresh
          </Button>
        </div>
        {error && (
          <p role="alert" className="text-xs text-red-600">
            {error}
          </p>
        )}
      </div>
      <ol ref={resultsList} aria-busy={searching} className="min-h-0 flex-1 space-y-2 overflow-auto p-4">
        {searching&&<li role="status" className="text-xs text-af-text-3">Searching…</li>}
        {!searching&&query.trim()&&!error&&result.hits.length===0&&<li role="status" className="text-xs text-af-text-3">No matching results.</li>}
        {result.hits.map((hit) => (
          <li
            key={`${hit.kind}:${hit.id}`}
            className="rounded border border-af-border p-2"
          >
            <Link
              className="text-xs text-af-accent underline"
              href={`/meeting-details?id=${encodeURIComponent(meetingId)}${(hit.kind === "attachment" || hit.kind === "image" && isRemoteLibrary() && hit.attachmentId) ? `&section=attachments&attachment=${encodeURIComponent(hit.attachmentId||"")}&chunk=${encodeURIComponent(hit.id)}` : hit.kind === "image" ? `&image=${encodeURIComponent(hit.id)}` : hit.kind === "video" ? "&play=1" : `&t=${encodeURIComponent(hit.id)}`}${hit.time == null ? "" : `&ts=${hit.time}`}`}
            >
              {hit.time == null
                ? (hit.kind === "attachment" ? "Open attachment" : "Open segment")
                : `${Math.floor(hit.time / 60)}:${String(Math.floor(hit.time % 60)).padStart(2, "0")}`}
            </Link>
            {hit.kind === "attachment" && hit.preview && <AttachmentPreview chunkId={hit.id}/>}
            {hit.kind === "image" && (
              <SearchImagePreview meetingId={meetingId} imageId={hit.id} />
            )}
            {hit.kind === "video" && (
              <SearchVideoPreview meetingId={meetingId} frameId={hit.id} />
            )}
            <p className="mt-1 text-xs text-af-text-3">{hit.text.startsWith("OCR (")?"Recognized text":hit.kind==="video"||hit.kind==="image"?"Visual similarity":hit.kind==="attachment"?"Attachment":"Transcript"}</p>
            <p className="mt-1 whitespace-pre-wrap break-words">{hit.text}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}
