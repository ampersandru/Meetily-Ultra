"use client";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useSidebar } from "@/components/Sidebar/SidebarProvider";
type Status = {
  options?: {
    transcribe: boolean;
    speakers: boolean;
    summary: boolean;
    reindex: boolean;
  };
  running: boolean;
  entries: { meetingId: string; stage: string; error: string | null }[];
};
export function BatchProgress() {
  const { meetings } = useSidebar();
  const [status, setStatus] = useState<Status | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  useEffect(() => {
    let active = true;
    const refresh = () =>
      void invoke<Status>("get_meeting_batch_status")
        .then((value) => {
          if (!active) return;
          setStatus(value);
          if (value.running) setDismissed(false);
        })
        .catch(() => {});
    refresh();
    const timer = setInterval(refresh, 1000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);
  if (!status?.entries.length || dismissed) return null;
  const finished = status.entries.filter((row) =>
    ["completed", "failed", "interrupted"].includes(row.stage),
  ).length;
  const current = status.entries.find(
    (row) =>
      !["queued", "completed", "failed", "interrupted"].includes(row.stage),
  );
  const title = (id: string) =>
    meetings.find((m) => m.id === id)?.title || "Meeting";
  return (
    <aside
      aria-label="Batch progress"
      className="fixed bottom-6 right-6 z-50 w-80 rounded-xl border border-af-border bg-af-elevated p-4 text-af-text shadow-xl"
    >
      <div className="flex items-center justify-between gap-2">
        <strong className="text-sm">
          {status.running ? "Batch running" : "Batch finished"} · {finished}/
          {status.entries.length}
        </strong>
        {!status.running && (
          <button
            aria-label="Dismiss batch status"
            onClick={() => setDismissed(true)}
          >
            ×
          </button>
        )}
      </div>
      <p role="status" className="mt-2 text-xs">
        {current
          ? `${title(current.meetingId)} — ${current.stage}`
          : status.running
            ? "Starting next meeting…"
            : `${status.entries.filter((r) => r.stage === "failed").length} failed`}
      </p>
      <button
        className="mt-2 text-xs text-af-accent"
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      >
        {expanded ? "Hide queue" : "Show queue"}
      </button>
      {expanded && (
        <p className="mt-2 text-xs">
          Actions:{" "}
          {Object.entries(status.options || {})
            .filter(([, enabled]) => enabled)
            .map(
              ([key]) =>
                ({
                  transcribe: "Transcribe",
                  speakers: "Identify speakers",
                  summary: "Summary + action items",
                  reindex: "Reindex",
                })[key] || key,
            )
            .join(" → ")}
        </p>
      )}
      {expanded && (
        <ol className="mt-2 max-h-64 space-y-2 overflow-auto text-xs">
          {status.entries.map((row) => (
            <li key={row.meetingId}>
              <span className="font-medium">{title(row.meetingId)}</span> —{" "}
              {row.stage}
              {row.error && <p className="text-red-600">{row.error}</p>}
            </li>
          ))}
        </ol>
      )}
    </aside>
  );
}
