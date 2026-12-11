"use client";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import Link from "next/link";
import { announceChange } from "@/lib/workspace-api";
import { toast } from "sonner";
interface Entry {
  id: number;
  title: string;
  status: string;
  meetingId: string | null;
  error: string | null;
}
export function ImportQueueProgress() {
  const [entries, setEntries] = useState<Entry[]>([]),
    [hidden, setHidden] = useState(false),
    [detail, setDetail] = useState("");
  const last = useRef("");
  useEffect(() => {
    let cancelled = false;
    let active = false;
    const poll = async () => {
      if (active) return;
      active = true;
      try {
        const rows = await invoke<Entry[]>("get_import_queue");
        if (!cancelled) {
          setEntries(rows);
          const key = JSON.stringify(rows.map((r) => [r.id, r.status]));
          if (key !== last.current) {
            if (rows.some((r) => r.status === "completed"))
              announceChange("meetings");
            setHidden(
              last.current === "" &&
                rows.every((r) => r.status === "completed"),
            );
            last.current = key;
          }
        }
      } catch {
      } finally {
        active = false;
      }
    };
    void poll();
    const timer = setInterval(() => void poll(), 1500);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);
  useEffect(() => {
    let gone = false;
    let off: (() => void) | undefined;
    void listen<{ message: string }>("queue-import-progress", (e) =>
      setDetail(e.payload.message),
    ).then((un) => {
      if (gone) un();
      else off = un;
    });
    return () => {
      gone = true;
      off?.();
    };
  }, []);
  const running = entries.some((e) => e.status === "running"),
    queued = entries.filter((e) => e.status === "queued").length;
  if (!entries.length || hidden) return null;
  return (
    <aside
      aria-label="File import queue"
      className="fixed bottom-5 right-5 z-50 w-80 rounded-xl border border-af-border bg-af-panel p-3 shadow-xl"
    >
      <div className="flex justify-between gap-2">
        <strong className="text-sm">
          File imports ·{" "}
          {running ? "Importing" : queued ? "Ready to resume" : "Finished"}
        </strong>
        <button aria-label="Hide import queue" onClick={() => setHidden(true)}>
          ×
        </button>
      </div>
      <p className="mt-1 text-xs text-af-text-3">
        {running
          ? detail
          : `${entries.filter((e) => e.status === "completed").length} completed · ${queued} queued`}
      </p>
      <details className="mt-2 text-xs">
        <summary>Show queue ({entries.length})</summary>
        <ul className="mt-2 max-h-60 space-y-2 overflow-auto">
          {[...entries].reverse().map((e) => (
            <li key={e.id}>
              <div>
                {e.meetingId ? (
                  <Link
                    className="text-af-accent underline"
                    href={`/meeting-details?id=${encodeURIComponent(e.meetingId)}`}
                  >
                    {e.title}
                  </Link>
                ) : (
                  e.title
                )}{" "}
                · {e.status}
              </div>
              {e.error && <p className="text-red-600">{e.error}</p>}
            </li>
          ))}
        </ul>
      </details>
      <div className="mt-2 flex gap-3 text-xs">
        {running || queued ? (
          <button
            className="underline"
            onClick={() =>
              void invoke("cancel_import_queue")
                .then(() =>
                  toast.info("Queue will stop after the current file"),
                )
                .catch((e) => toast.error(String(e)))
            }
          >
            Stop after current file
          </button>
        ) : null}
        {!running && (
          <button
            className="underline"
            onClick={() => {
              if (
                !window.confirm(
                  "Retry unfinished imports? Check your meetings first: an interrupted file may already have been saved.",
                )
              )
                return;
              void invoke("start_import_queue", {
                paths: [],
                options: { diarize: false },
                retry: true,
              }).catch((e) => toast.error(String(e)));
            }}
          >
            Resume / retry unfinished
          </button>
        )}
      </div>
    </aside>
  );
}
